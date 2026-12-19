use super::*;
use crate::processing::{Output, Task};
use image::{codecs::jpeg::JpegEncoder, DynamicImage};
use std::{
    fs::{self, File},
    io::Write,
};
use tempfile::NamedTempFile;

impl Edit {
    fn documents(&self, path: &Path) -> Result<Vec<PdfDocument<'static>>> {
        let mut docs = Vec::new();
        let mut size = 0;
        for src in std::iter::once(path).chain(self.extra.iter().map(PathBuf::as_path)) {
            let doc = open(src, &self.password.0)?;
            size += src.metadata()?.len();
            ensure!(size <= 1024 * 1024 * 1024, "Combined PDFs exceed 1 GiB");
            if !matches!(self.mode.as_str(), "info" | "text" | "embedded" | "raster") {
                ensure!(
                    doc.signatures().is_empty() || self.acknowledge,
                    "Confirm that editing invalidates digital signatures"
                );
            }
            if view::encrypted(&doc) {
                ensure!(
                    self.allow_plain || matches!(self.mode.as_str(), "unlock" | "protect"),
                    "Confirm unprotected output for password-protected inputs"
                );
            }
            docs.push(doc);
        }
        Ok(docs)
    }
    pub(super) fn size(&self) -> (f32, f32) {
        let (w, h) = if self.paper == "letter" {
            (612., 792.)
        } else {
            (595., 842.)
        };
        if self.landscape {
            (h, w)
        } else {
            (w, h)
        }
    }
    fn compose(&self, docs: &[PdfDocument], ctx: &JobContext, out: &Path) -> Result<usize> {
        let mut pages = self.pages.clone();
        if pages.is_empty() {
            for (file, d) in docs.iter().enumerate() {
                for page in ranges(&self.ranges, d.pages().len())?.into_iter().flatten() {
                    ensure!(pages.len() < MAX_PAGES, "Limit output to 10,000 pages");
                    pages.push(Page {
                        file,
                        page,
                        turn: 0,
                    });
                }
            }
        }
        let mut dst = engine()?.create_new_pdf()?;
        let mut i = 0;
        while i < pages.len() {
            ctx.step(5 + (i * 85 / pages.len()) as u8)?;
            let p = &pages[i];
            let src = &docs[p.file];
            if p.page == 0 {
                let (w, h) = self.size();
                dst.pages_mut()
                    .create_page_at_end(PdfPagePaperSize::new_custom(
                        PdfPoints::new(w),
                        PdfPoints::new(h),
                    ))?;
                i += 1;
            } else {
                // Import runs in one operation so adjacent pages share their font and image resources.
                let mut end = i + 1;
                while end < pages.len()
                    && end - i < 128
                    && pages[end].file == p.file
                    && pages[end].page == p.page + (end - i) as i32
                {
                    end += 1;
                }
                ensure!(
                    pages[end - 1].page <= src.pages().len(),
                    "Source page no longer exists"
                );
                dst.pages_mut().copy_page_range_from_document(
                    src,
                    p.page - 1..=pages[end - 1].page - 1,
                    i as i32,
                )?;
                i = end;
            }
        }
        for (i, p) in pages.iter().enumerate().filter(|(_, p)| p.turn != 0) {
            let mut page = dst.pages().get(i as i32)?;
            let rotation = (page.rotation()?.as_degrees() as u16 + p.turn) % 360;
            page.set_rotation(match rotation {
                90 => PdfPageRenderRotation::Degrees90,
                180 => PdfPageRenderRotation::Degrees180,
                270 => PdfPageRenderRotation::Degrees270,
                _ => PdfPageRenderRotation::None,
            });
        }
        dst.save_to_file(out)?;
        Ok(pages.len())
    }
    pub(super) fn single(
        &self,
        path: &Path,
        ctx: &JobContext,
        stage: &mut NamedTempFile,
    ) -> Result<String> {
        self.validate()?;
        let out = stage.path().to_owned();
        let mut note = String::new();
        let count = if self.mode == "images" {
            structure::images(self, path, &out, ctx)?
        } else {
            let docs = self.documents(path)?;
            let doc = &docs[0];
            let count = doc.pages().len() as usize;
            match self.mode.as_str() {
                "info" => {
                    serde_json::to_writer_pretty(stage, &inspect(path, &self.password.0)?)?;
                    return Ok(format!("{count} pages · document information"));
                }
                "text" => {
                    let selected = ranges(&self.ranges, count as i32)?
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>();
                    let mut found = false;
                    for (n, i) in selected.iter().enumerate() {
                        ctx.step(5 + (n * 85 / selected.len()) as u8)?;
                        let text = view::text(&doc.pages().get(i - 1)?)?;
                        found |= !text.trim().is_empty();
                        writeln!(stage, "{text}")?;
                    }
                    ensure!(
                        found,
                        "No searchable text on selected pages. OCR is required."
                    );
                    return Ok(format!("{} pages · UTF-8", selected.len()));
                }
                "merge" | "organize" | "extract" => self.compose(&docs, ctx, &out)?,
                _ => {
                    note = structure::edit(self, path, &out, count, ctx)?;
                    count
                }
            }
        };
        ctx.step(94)?;
        verify(&out, count, &self.new_password.0)?;
        Ok(format!("{count} pages{note}"))
    }
}
fn verify(path: &Path, count: usize, password: &str) -> Result<()> {
    let doc = open(path, password)?;
    ensure!(
        doc.pages().len() as usize == count,
        "Output page count mismatch"
    );
    doc.pages().get(0)?;
    doc.pages().get(count as i32 - 1)?;
    if !password.is_empty() {
        ensure!(
            open(path, "").is_err(),
            "Password protection was not applied"
        );
    }
    Ok(())
}

// Reserve a new directory exclusively and remove only this job's own files on failure.
struct Batch {
    dir: PathBuf,
    files: Vec<PathBuf>,
    bytes: u64,
    done: bool,
}
impl Drop for Batch {
    fn drop(&mut self) {
        if !self.done {
            for f in &self.files {
                let _ = fs::remove_file(f);
            }
            let _ = fs::remove_dir(&self.dir);
        }
    }
}
impl Batch {
    fn new(task: &Task) -> Result<Self> {
        let parent = task
            .options
            .directory
            .as_deref()
            .unwrap_or(task.source.parent().context("Invalid input")?);
        let stem = task
            .source
            .file_stem()
            .and_then(|s| s.to_str())
            .context("Invalid file name")?;
        for i in 0..10000 {
            let suffix = if i == 0 {
                String::new()
            } else {
                format!(" ({i})")
            };
            let dir = parent.join(format!("{stem}{}{suffix}", task.options.suffix));
            match fs::create_dir(&dir) {
                Ok(()) => {
                    return Ok(Self {
                        dir,
                        files: vec![],
                        bytes: 0,
                        done: false,
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        bail!("Output name unavailable")
    }
    fn add(&mut self, ext: &str, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
        ensure!(self.files.len() < MAX_PAGES, "Too many output files");
        validate(&self.dir, true)?;
        let f = NamedTempFile::new_in(&self.dir)?;
        write(f.path())?;
        let len = f.as_file().metadata()?.len();
        ensure!(
            len > 0 && self.bytes + len <= 4 * 1024 * 1024 * 1024,
            "Empty output or 4 GiB export limit exceeded"
        );
        f.as_file().sync_all()?;
        let path = self.dir.join(format!("{:05}.{ext}", self.files.len() + 1));
        f.persist_noclobber(&path)?;
        self.files.push(path);
        self.bytes += len;
        Ok(())
    }
    fn image(&mut self, edit: &Edit, img: DynamicImage) -> Result<()> {
        self.add(&edit.format, |path| {
            let mut file = File::create(path)?;
            match edit.format.as_str() {
                "jpg" => JpegEncoder::new_with_quality(file, edit.quality)
                    .encode_image(&img.to_rgb8())?,
                "webp" => file.write_all(&crate::imaging::webp(&img.to_rgba8(), edit.quality)?)?,
                _ => file.write_all(&crate::imaging::png(&img.to_rgba8())?)?,
            }
            Ok(())
        })
    }
}
pub fn multiple(task: &Task, edit: &Edit, ctx: &JobContext) -> Result<Output> {
    let docs = edit.documents(&task.source)?;
    let doc = &docs[0];
    let groups = ranges(&edit.ranges, doc.pages().len())?;
    let mut batch = Batch::new(task)?;
    let groups = if edit.mode == "split" && !edit.individual {
        groups
    } else {
        groups.into_iter().flatten().map(|n| vec![n]).collect()
    };
    for (i, g) in groups.iter().enumerate() {
        ctx.step(3 + (i * 92 / groups.len()) as u8)?;
        let start = g[0] - 1;
        match edit.mode.as_str() {
            "split" => batch.add("pdf", |path| {
                let mut dst = engine()?.create_new_pdf()?;
                dst.pages_mut().copy_page_range_from_document(
                    doc,
                    start..=start + g.len() as i32 - 1,
                    0,
                )?;
                dst.save_to_file(path)?;
                drop(dst);
                verify(path, g.len(), "")
            })?,
            "raster" => {
                let p = doc.pages().get(start)?;
                let ratio = edit.dpi as f32 / 72.;
                let img = view::bitmap(
                    &p,
                    (p.width().value * ratio).round() as i32,
                    (p.height().value * ratio).round() as i32,
                )?;
                batch.image(edit, img)?;
            }
            "embedded" => {
                let p = doc.pages().get(start)?;
                for obj in p.objects().iter() {
                    if let Some(image) = obj.as_image_object() {
                        ctx.step(3 + (i * 92 / groups.len()) as u8)?;
                        let (w, h) = (image.width()?, image.height()?);
                        ensure!(
                            w > 0
                                && h > 0
                                && w <= 16384
                                && h <= 16384
                                && w as i64 * h as i64 <= 36_000_000,
                            "Embedded image exceeds limits"
                        );
                        batch.image(edit, image.get_raw_image()?)?;
                    }
                }
            }
            _ => bail!("Unsupported export"),
        }
    }
    ctx.step(99)?;
    ensure!(
        !batch.files.is_empty(),
        "No supported embedded images on selected pages"
    );
    let input_bytes = task.source.metadata()?.len();
    batch.done = true;
    Ok(Output {
        value: format!("{} files", batch.files.len()),
        path: Some(batch.dir.clone()),
        input_bytes,
        output_bytes: batch.bytes,
    })
}
