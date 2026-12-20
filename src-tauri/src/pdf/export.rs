use super::*;
use crate::processing::{Output, Task};
use image::DynamicImage;
use std::{
    fs::{self, File},
    io::Write,
};
use tempfile::NamedTempFile;

impl Edit {
    fn documents(&self, path: &Path) -> Result<Vec<Reader>> {
        let mut docs = Vec::new();
        let mut size = 0;
        for src in std::iter::once(path).chain(self.extra.iter().map(PathBuf::as_path)) {
            let doc = open(src, &self.password.0)?;
            size += src.metadata()?.len();
            ensure!(size <= 1024 * 1024 * 1024, "Combined PDFs exceed 1 GiB");
            if !matches!(self.mode.as_str(), "info" | "text" | "embedded" | "raster") {
                ensure!(
                    !doc.signed()? || self.acknowledge,
                    "Confirm that editing invalidates digital signatures"
                );
            }
            if doc.encrypted() {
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
    fn compose(
        &self,
        _input: &Path,
        docs: &[Reader],
        ctx: &JobContext,
        out: &Path,
    ) -> Result<usize> {
        let mut pages = self.pages.clone();
        if pages.is_empty() {
            for (file, d) in docs.iter().enumerate() {
                for page in ranges(&self.ranges, d.count())?.into_iter().flatten() {
                    ensure!(pages.len() < MAX_PAGES, "Limit output to 10,000 pages");
                    pages.push(Page {
                        file,
                        page,
                        turn: 0,
                    });
                }
            }
        }
        #[cfg(target_os = "macos")]
        assemble::write(_input, self, None, &pages, ctx, out)?;
        #[cfg(not(target_os = "macos"))]
        backend::assemble(docs, &pages, self.size(), ctx, out)?;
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
            let count = doc.count() as usize;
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
                        let text = doc.text(i - 1)?;
                        found |= !text.trim().is_empty();
                        writeln!(stage, "{text}")?;
                    }
                    ensure!(
                        found,
                        "No searchable text on selected pages. OCR is required."
                    );
                    return Ok(format!("{} pages · UTF-8", selected.len()));
                }
                "merge" | "organize" | "extract" => self.compose(path, &docs, ctx, &out)?,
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
    ensure!(doc.count() as usize == count, "Output page count mismatch");
    doc.size(0)?;
    doc.size(count as i32 - 1)?;
    if !password.is_empty() {
        ensure!(
            open(path, "").is_err(),
            "Password protection was not applied"
        );
    }
    Ok(())
}

// Reserve a new directory exclusively and remove only this job's own files on failure.
pub(crate) struct Batch {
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
    pub(crate) fn new(task: &Task) -> Result<Self> {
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
    pub(crate) fn add(&mut self, ext: &str, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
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
                "jpg" => toolbox_jpeg::rgb(&mut file, &img.to_rgb8(), edit.quality)?,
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
    let groups = ranges(&edit.ranges, doc.count())?;
    #[cfg(target_os = "macos")]
    let objects = matches!(edit.mode.as_str(), "embedded" | "split")
        .then(|| embedded::Source::load(&task.source, &edit.password.0))
        .transpose()?;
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
                let pages: Vec<_> = g
                    .iter()
                    .map(|&page| Page {
                        file: 0,
                        page,
                        turn: 0,
                    })
                    .collect();
                #[cfg(target_os = "macos")]
                assemble::write(
                    &task.source,
                    edit,
                    objects.as_ref(),
                    &pages,
                    &JobContext {
                        cancel: ctx.cancel,
                        progress: &|_| {},
                    },
                    path,
                )?;
                #[cfg(not(target_os = "macos"))]
                backend::assemble(
                    &docs,
                    &pages,
                    edit.size(),
                    &JobContext {
                        cancel: ctx.cancel,
                        progress: &|_| {},
                    },
                    path,
                )?;
                verify(path, g.len(), "")
            })?,
            "raster" => {
                let (w, h) = doc.size(start)?;
                let ratio = edit.dpi as f32 / 72.;
                let img = view::bitmap(
                    doc,
                    start,
                    (w * ratio).round() as i32,
                    (h * ratio).round() as i32,
                )?;
                batch.image(edit, img)?;
            }
            #[cfg(target_os = "macos")]
            "embedded" => {
                objects
                    .as_ref()
                    .context("Missing PDF source")?
                    .extract(start, |data, w, h| {
                        ctx.step(3 + (i * 92 / groups.len()) as u8)?;
                        batch.image(edit, backend::image(data, w, h)?)
                    })?
            }
            #[cfg(not(target_os = "macos"))]
            "embedded" => doc.images(start, |img| {
                ctx.step(3 + (i * 92 / groups.len()) as u8)?;
                batch.image(edit, img)
            })?,
            _ => bail!("Unsupported export"),
        }
    }
    batch.finish(task, ctx)
}
impl Batch {
    pub(crate) fn finish(mut self, task: &Task, ctx: &JobContext) -> Result<Output> {
        ctx.step(99)?;
        ensure!(
            !self.files.is_empty(),
            "No supported embedded images on selected pages"
        );
        let input_bytes = task.source.metadata()?.len();
        self.done = true;
        Ok(Output {
            value: format!("{} files", self.files.len()),
            path: Some(self.dir.clone()),
            input_bytes,
            output_bytes: self.bytes,
        })
    }
}
