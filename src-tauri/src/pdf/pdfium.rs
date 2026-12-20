use super::*;
use image::DynamicImage;
use pdfium_render::prelude::*;
use std::{collections::BTreeMap, sync::OnceLock};

fn engine() -> Result<&'static Pdfium> {
    static ENGINE: OnceLock<Result<Pdfium, String>> = OnceLock::new();
    ENGINE
        .get_or_init(|| {
            let path = crate::media::runner::runtime().join(Pdfium::pdfium_platform_library_name());
            Pdfium::bind_to_library(path)
                .map(Pdfium::new)
                .map_err(|e| format!("Bundled PDFium unavailable: {e:?}"))
        })
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))
}

pub(super) struct Reader(PdfDocument<'static>);
impl Reader {
    pub fn load(path: &Path, password: &str) -> Result<Self> {
        engine()?
            .load_pdf_from_file(path, (!password.is_empty()).then_some(password))
            .map(Self)
            .map_err(|_| anyhow::anyhow!("Cannot open PDF. Check its password and file integrity."))
    }
    pub fn count(&self) -> i32 {
        self.0.pages().len()
    }
    pub fn size(&self, index: i32) -> Result<(f32, f32)> {
        let p = self.0.pages().get(index)?;
        Ok((p.width().value, p.height().value))
    }
    pub fn signed(&self) -> Result<bool> {
        Ok(!self.0.signatures().is_empty())
    }
    pub fn encrypted(&self) -> bool {
        !matches!(
            self.0.permissions().security_handler_revision(),
            Ok(PdfSecurityHandlerRevision::Unprotected)
        )
    }
    pub fn metadata(&self) -> Result<BTreeMap<String, String>> {
        Ok(self
            .0
            .metadata()
            .iter()
            .map(|t| {
                (
                    format!("{:?}", t.tag_type()),
                    t.value().chars().take(4096).collect(),
                )
            })
            .collect())
    }
    pub fn text(&self, index: i32) -> Result<String> {
        let page = self.0.pages().get(index)?;
        let t = page.text()?;
        ensure!(t.len() <= 1_000_000, "Excessive page text");
        Ok(t.inside_rect(page.boundaries().bounding()?.bounds))
    }
    pub fn bitmap(&self, index: i32, width: i32, height: i32) -> Result<DynamicImage> {
        let config = PdfRenderConfig::new()
            .set_target_size(width, height)
            .render_form_data(false);
        Ok(self
            .0
            .pages()
            .get(index)?
            .render_with_config(&config)?
            .as_image()?)
    }
    pub fn images(
        &self,
        index: i32,
        mut save: impl FnMut(DynamicImage) -> Result<()>,
    ) -> Result<()> {
        let p = self.0.pages().get(index)?;
        for obj in p.objects().iter() {
            if let Some(image) = obj.as_image_object() {
                let (w, h) = (image.width()?, image.height()?);
                ensure!(
                    w > 0 && h > 0 && w <= 16384 && h <= 16384 && w as i64 * h as i64 <= 36_000_000,
                    "Embedded image exceeds limits"
                );
                save(image.get_raw_image()?)?;
            }
        }

        Ok(())
    }
}
pub(super) fn assemble(
    docs: &[Reader],
    pages: &[Page],
    size: (f32, f32),
    ctx: &JobContext,
    out: &Path,
) -> Result<()> {
    let mut dst = engine()?.create_new_pdf()?;
    let mut i = 0;
    while i < pages.len() {
        ctx.step(5 + (i * 85 / pages.len()) as u8)?;
        let p = &pages[i];
        let src = &docs[p.file].0;
        if p.page == 0 {
            let (w, h) = size;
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

    Ok(())
}
