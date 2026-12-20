use super::*;
use image::DynamicImage;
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
pub fn inspect(path: &Path, password: &str) -> Result<Info> {
    let doc = open(path, password)?;
    let (width, height) = doc.size(0)?;
    let mut scanned = doc.text(0)?.trim().is_empty();
    for i in 1..doc.count().min(3) {
        if !scanned {
            break;
        }
        scanned = doc.text(i)?.trim().is_empty();
    }
    Ok(Info {
        pages: doc.count(),
        signed: doc.signed()?,
        encrypted: doc.encrypted(),
        scanned,
        width,
        height,
        metadata: doc.metadata()?,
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
    for i in from..=(from + 31).min(doc.count()) {
        if doc.text(i - 1)?.to_lowercase().contains(&term) {
            hits.push(i)
        }
    }
    Ok(hits)
}
pub(super) fn bitmap(doc: &Reader, index: i32, width: i32, height: i32) -> Result<DynamicImage> {
    ensure!(
        width > 0
            && height > 0
            && width <= 16384
            && height <= 16384
            && (width as i64 * height as i64) <= 36_000_000,
        "Page is too large. Reduce the DPI."
    );
    doc.bitmap(index, width, height)
}
pub fn render(path: &Path, password: &str, number: i32, edge: i32) -> Result<Vec<u8>> {
    ensure!(
        (64..=2048).contains(&edge) && number >= 1,
        "Invalid preview"
    );
    let doc = open(path, password)?;
    let (w, h) = doc.size(number - 1)?;
    let ratio = edge as f32 / w.max(h);
    let img = bitmap(
        &doc,
        number - 1,
        (w * ratio).round() as i32,
        (h * ratio).round() as i32,
    )?;
    let mut buf = Vec::new();
    toolbox_jpeg::rgb(&mut buf, &img.to_rgb8(), 86)?;
    Ok(buf)
}
