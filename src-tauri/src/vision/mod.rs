//! Stateless public adapter. No worker or model bytes at application startup.
mod cutout;
pub use cutout::Proxy;
pub mod models;
mod ocr;
mod session;
use crate::processing::{JobContext, Processor};
use anyhow::{ensure, Context, Result};
use image::{imageops, DynamicImage};
use serde::{Deserialize, Serialize};
use session::Worker;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::NamedTempFile;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    restore: bool,
    radius: f32,
    points: Vec<[f32; 2]>,
}
#[derive(Default, Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edit {
    pub model: String,
    pub format: String,
    // Notifications and history only need model and format.
    #[serde(skip_serializing)]
    pub flags: u8,
    #[serde(skip_serializing)]
    pub pages: String,
    #[serde(skip_serializing)]
    pub region: Option<[f32; 4]>,
    #[serde(skip_serializing)]
    pub text: Option<String>,
    #[serde(skip_serializing)]
    pub background: String,
    #[serde(skip_serializing)]
    pub backdrop: Option<PathBuf>,
    #[serde(skip_serializing)]
    pub color: [u8; 3],
    #[serde(skip_serializing)]
    pub smooth: u8,
    #[serde(skip_serializing)]
    pub feather: u8,
    #[serde(skip_serializing)]
    pub shift: i16,
    #[serde(skip_serializing)]
    pub blur: u8,
    #[serde(skip_serializing)]
    pub strokes: Vec<Stroke>,
    #[serde(skip)]
    pub dir: PathBuf,
    #[serde(skip)]
    pub batch: Arc<session::Batch>,
}
fn decode(path: &Path) -> Result<DynamicImage> {
    Ok(crate::imaging::read_image(path, false)?.pixels)
}
fn white(img: DynamicImage) -> image::RgbImage {
    if !img.color().has_alpha() {
        return img.into_rgb8();
    }
    let rgba = img.into_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y);
        let blend = |v: u8| 255 - ((255 - v as u16) * p[3] as u16 / 255) as u8;
        image::Rgb([blend(p[0]), blend(p[1]), blend(p[2])])
    })
}
fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
}
impl Edit {
    pub fn validate(&self) -> Result<()> {
        let pack = models::pack(&self.model)?;
        ensure!(
            self.extension().is_some() && self.flags <= 15 && self.pages.len() <= 4096,
            "Unsupported output or page selection"
        );
        if pack.language.is_some() {
            ensure!(
                !matches!(self.format.as_str(), "png" | "webp")
                    && self.strokes.is_empty()
                    && self.backdrop.is_none(),
                "Choose a document output"
            );
            if let Some([x, y, w, h]) = self.region {
                ensure!(
                    x >= 0. && y >= 0. && w > 0. && h > 0. && x + w <= 1.00001 && y + h <= 1.00001,
                    "Select a region inside the page"
                );
            }
            if let Some(t) = &self.text {
                ensure!(
                    t.len() <= 262144 && self.format != "pdf",
                    "Searchable PDF requires original word positions"
                );
            }
        } else {
            ensure!(
                matches!(self.format.as_str(), "png" | "webp")
                    && self.text.is_none()
                    && self.region.is_none(),
                "Choose PNG or WebP"
            );
            ensure!(
                matches!(
                    self.background.as_str(),
                    "transparent" | "solid" | "blur" | "image"
                ) && (self.background == "image") == self.backdrop.is_some(),
                "Select a valid background"
            );
            ensure!(
                self.smooth <= 100
                    && self.feather <= 25
                    && self.shift.unsigned_abs() <= 120
                    && self.blur <= 32,
                "Invalid mask controls"
            );
            ensure!(
                self.strokes.len() <= 200
                    && self.strokes.iter().map(|s| s.points.len()).sum::<usize>() <= 10000
                    && self
                        .strokes
                        .iter()
                        .all(|s| (0.001..=0.2).contains(&s.radius)
                            && s.points.iter().flatten().all(|v| (0.0..=1.0).contains(v))),
                "Invalid or excessive brush marks"
            );
        }
        Ok(())
    }
    pub fn preview(
        &self,
        proxy: &mut Proxy,
        path: &Path,
        ctx: &JobContext,
    ) -> Result<(serde_json::Value, Option<Vec<u8>>)> {
        self.validate()?;
        self.batch.reserve(&self.model, ctx, |slot| {
            if models::pack(&self.model)?.language.is_some() {
                let pages = ocr::run(self, path, ctx, slot, None)?;
                Ok((serde_json::json!({"pages":pages}), None))
            } else {
                let img = cutout::render(self, path, slot, ctx, Some(proxy))?;
                Ok((serde_json::json!({}), Some(crate::imaging::png(&img)?)))
            }
        })
    }
}
impl Processor for Edit {
    fn extension(&self) -> Option<&'static str> {
        ["png", "webp", "pdf", "docx", "json", "txt", "md"]
            .into_iter()
            .find(|&s| s == self.format)
    }
    fn run(
        &self,
        path: &Path,
        ctx: &JobContext,
        stage: Option<&mut NamedTempFile>,
    ) -> Result<String> {
        self.validate()?;
        let stage = stage.context("Missing staged output")?;
        self.batch.reserve(&self.model, ctx, |slot| {
            if models::pack(&self.model)?.language.is_some() {
                let pages = ocr::run(self, path, ctx, slot, Some(stage))?;
                let chars: usize = pages.iter().map(|p| p.text.chars().count()).sum();
                Ok(format!(
                    "{chars} characters • {}",
                    self.format.to_uppercase()
                ))
            } else {
                let img = cutout::render(self, path, slot, ctx, None)?;
                let (w, h) = img.dimensions();
                // Reuse the PNG writer. Generic format dispatch instantiates every
                // enabled encoder for each new writer type, including unused codecs.
                if self.format == "png" {
                    crate::files::write_png(&DynamicImage::ImageRgba8(img), stage)?;
                } else {
                    use image::{ExtendedColorType, ImageEncoder};
                    image::codecs::webp::WebPEncoder::new_lossless(
                        stage as &mut dyn std::io::Write,
                    )
                    .write_image(&img, w, h, ExtendedColorType::Rgba8)?;
                }
                Ok(format!(
                    "{w} × {h} • lossless {}",
                    self.format.to_uppercase()
                ))
            }
        })
    }
}

pub fn self_check() -> Result<()> {
    let ctx = JobContext {
        cancel: &false.into(),
        progress: &|_| {},
    };
    for model in ["fast", "compact"] {
        let edit = Edit {
            model: model.into(),
            ..Default::default()
        };
        edit.batch.reserve(model, &ctx, |slot| {
            let rgb = image::RgbImage::from_fn(320, 320, |x, y| {
                image::Rgb(if (60..260).contains(&x) && (60..260).contains(&y) {
                    [0, 50, 180]
                } else {
                    [255; 3]
                })
            });
            let output = session::infer(&edit, slot, rgb, &ctx)?;
            ensure!(
                !output.is_empty() && (model == "fast" || output.len() == 102400),
                "Bundled inference failed"
            );
            Ok(())
        })?;
    }
    Ok(())
}
