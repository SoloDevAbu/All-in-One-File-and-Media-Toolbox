use super::*;
use image::{codecs::jpeg::JpegEncoder, DynamicImage};
use std::collections::BTreeMap;
#[derive(Serialize)]
pub struct Info {
    pub pages: i32,
    pub signed: bool,
    pub encrypted: bool,
    pub scanned: bool,
    pub metadata: BTreeMap<String, String>,
    pub width: f32,
    pub height: f32,
}
pub(super) fn text(page: &PdfPage) -> Result<String> {
    let t = page.text()?;
    ensure!(t.len() <= 1_000_000, "Excessive page text");
    // Text coordinates are unrotated, unlike page_size().
    Ok(t.inside_rect(page.boundaries().bounding()?.bounds))
}
pub fn inspect(path: &Path, password: &str) -> Result<Info> {
    let doc = open(path, password)?;
    let page = doc.pages().get(0)?;
    let mut scanned = text(&page)?.trim().is_empty();
    for i in 1..doc.pages().len().min(3) {
        if !scanned {
            break;
        }
        scanned = text(&doc.pages().get(i)?)?.trim().is_empty();
    }
    Ok(Info {
        pages: doc.pages().len(),
        signed: !doc.signatures().is_empty(),
        encrypted: encrypted(&doc),
        scanned,
        width: page.width().value,
        height: page.height().value,
        metadata: doc
            .metadata()
            .iter()
            .map(|t| {
                (
                    format!("{:?}", t.tag_type()),
                    t.value().chars().take(4096).collect(),
                )
            })
            .collect(),
    })
}
pub fn search(path: &Path, password: &str, query: &str, from: i32) -> Result<Vec<i32>> {
    ensure!(
        !query.trim().is_empty() && query.len() <= 256 && (1..=10000).contains(&from),
        "Enter search text"
    );
    let doc = open(path, password)?;
    let term = query.to_lowercase();
    let mut hits = Vec::new();
    for i in from..=(from + 31).min(doc.pages().len()) {
        if text(&doc.pages().get(i - 1)?)?
            .to_lowercase()
            .contains(&term)
        {
            hits.push(i)
        }
    }
    Ok(hits)
}
pub(super) fn bitmap(page: &PdfPage, width: i32, height: i32) -> Result<DynamicImage> {
    ensure!(
        width > 0
            && height > 0
            && width <= 16384
            && height <= 16384
            && (width as i64 * height as i64) <= 36_000_000,
        "Page is too large. Reduce the DPI."
    );
    let config = PdfRenderConfig::new()
        .set_target_size(width, height)
        .render_form_data(false);
    Ok(page.render_with_config(&config)?.as_image()?)
}
pub fn render(path: &Path, password: &str, number: i32, edge: i32) -> Result<Vec<u8>> {
    ensure!(
        (64..=2048).contains(&edge) && number >= 1,
        "Invalid preview"
    );
    let doc = open(path, password)?;
    let p = doc.pages().get(number - 1)?;
    let ratio = edge as f32 / p.width().value.max(p.height().value);
    let img = bitmap(
        &p,
        (p.width().value * ratio).round() as i32,
        (p.height().value * ratio).round() as i32,
    )?;
    let mut buf = Vec::new();
    JpegEncoder::new_with_quality(&mut buf, 86).encode_image(&img.to_rgb8())?;
    Ok(buf)
}

pub(super) fn encrypted(doc: &PdfDocument) -> bool {
    !matches!(
        doc.permissions().security_handler_revision(),
        Ok(PdfSecurityHandlerRevision::Unprotected)
    )
}
