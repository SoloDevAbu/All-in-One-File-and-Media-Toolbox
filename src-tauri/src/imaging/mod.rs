//! A single normalized frame travels through all edits and target-size trials.
mod avif;
mod decode;
mod encode;
pub(crate) use encode::{png, webp};
mod geometry;
use crate::processing::{JobContext, Processor};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
pub use decode::{avif_hint, read_image, svg_hint, Source};
pub(crate) use geometry::resample;
use image::{GenericImageView, RgbaImage};
use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    Jpg,
    Png,
    Webp,
    Avif,
    Bmp,
    Tiff,
    Ico,
}
impl Codec {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Ico => "ico",
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Fit,
    Fill,
    Exact,
    Percent,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Resize {
    pub width: u32,
    pub height: u32,
    pub mode: Mode,
    pub percent: f64,
    pub no_upscale: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Recipe {
    pub format: Codec,
    pub quality: u8,
    pub lossless: bool,
    pub optimize: bool,
    pub target_kb: Option<u64>,
    pub background: Option<[u8; 3]>,
    pub keep_exif: bool,
    pub keep_profile: bool,
    pub resize: Option<Resize>,
    pub crop: Option<Crop>,
    pub angle: f32,
    pub flip_x: bool,
    pub flip_y: bool,
    pub pattern: String,
    pub keep_folders: bool,
    #[serde(skip)]
    pub relative: PathBuf,
    #[serde(skip)]
    pub index: usize,
}
impl Default for Recipe {
    fn default() -> Self {
        Self {
            format: Codec::Png,
            quality: 85,
            lossless: false,
            optimize: false,
            target_kb: None,
            background: None,
            keep_exif: false,
            keep_profile: false,
            resize: None,
            crop: None,
            angle: 0.,
            flip_x: false,
            flip_y: false,
            pattern: "{name}{suffix}".into(),
            keep_folders: false,
            relative: PathBuf::new(),
            index: 1,
        }
    }
}
pub fn bounds(w: u32, h: u32) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && w <= 16384 && h <= 16384 && (w as u64 * h as u64) <= 36_000_000,
        "Dimensions must be positive, at most 16,384 per side and 36 megapixels"
    );
    Ok(())
}
impl Recipe {
    fn lossy(&self) -> bool {
        self.format == Codec::Jpg
            || (matches!(self.format, Codec::Webp | Codec::Avif) && !self.lossless)
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=100).contains(&self.quality) && self.angle.is_finite() && self.angle.abs() <= 360.,
            "Invalid quality or angle"
        );
        ensure!(
            self.target_kb.is_none_or(|n| (1..=163840).contains(&n)),
            "Target must be 1–163840 KiB"
        );
        ensure!(self.format != Codec::Jpg || !self.lossless, "JPEG is lossy");
        ensure!(
            !self.keep_exif
                || matches!(self.format, Codec::Jpg | Codec::Png | Codec::Avif)
                || self.format == Codec::Webp && self.lossless,
            "This encoder cannot retain EXIF"
        );
        ensure!(
            !self.keep_profile
                || matches!(
                    self.format,
                    Codec::Jpg | Codec::Png | Codec::Tiff | Codec::Avif
                )
                || self.format == Codec::Webp && self.lossless,
            "This encoder cannot retain ICC"
        );
        if let Some(r) = &self.resize {
            ensure!(
                (1..=16384).contains(&r.width)
                    && (1..=16384).contains(&r.height)
                    && (0.1..=1000.).contains(&r.percent),
                "Invalid dimensions or percentage"
            );
        }
        ensure!(
            !self.pattern.trim().is_empty() && self.pattern.len() <= 96,
            "Use a filename pattern of 1–96 bytes"
        );
        let plain = self
            .pattern
            .replace("{name}", "")
            .replace("{suffix}", "")
            .replace("{format}", "")
            .replace("{n}", "");
        ensure!(
            plain
                .chars()
                .all(|c| c.is_alphanumeric() || " -_".contains(c)),
            "Use letters, numbers, spaces, - or _ and the listed filename tokens"
        );
        Ok(())
    }
    pub fn stem(&self, name: &str, suffix: &str) -> Result<String> {
        let base = self
            .pattern
            .replace("{suffix}", suffix)
            .replace("{format}", self.format.extension())
            .replace("{n}", &format!("{:04}", self.index))
            .replace("{name}", name);
        ensure!(
            !base.trim().is_empty() && base.len() <= 220 && !base.contains(['/', '\\', ':']),
            "Invalid output name. Shorten the filename pattern"
        );
        Ok(base)
    }
    fn check_size(&self, w: u32, h: u32) -> Result<()> {
        bounds(w, h)?;
        ensure!(
            self.format != Codec::Ico || (w <= 256 && h <= 256),
            "ICO requires dimensions up to 256 × 256. Enable Resize."
        );
        ensure!(
            self.format != Codec::Webp || (w < 16384 && h < 16384),
            "WebP supports up to 16,383 px per side"
        );
        ensure!(
            self.format != Codec::Avif || u64::from(w) * u64::from(h) <= 12_000_000,
            "Resize to 12 MP or less for AVIF export"
        );
        Ok(())
    }
    fn transparency(&self, img: &RgbaImage) -> Result<()> {
        ensure!(
            self.format != Codec::Jpg || img.pixels().all(|p| p[3] == 255),
            "JPEG cannot store transparency. Choose a background."
        );
        Ok(())
    }
    pub fn render(&self, path: &Path, ctx: &JobContext) -> Result<(Vec<u8>, String)> {
        self.validate()?;
        ctx.step(5)?;
        let mut source = read_image(path, self.keep_profile || self.keep_exif)?;
        ctx.step(30)?;
        let pixels = std::mem::take(&mut source.pixels).into_rgba8();
        let dimensions = pixels.dimensions();
        let (frame, (w, h)) = geometry::transform(pixels, dimensions, self, false)?;
        self.transparency(&frame)?;
        let (data, q) = encode::compress(&frame, self, &source, path.metadata()?.len(), ctx)?;
        ctx.step(94)?;
        let quality = if self.lossy() {
            format!(" · Q{q}")
        } else {
            String::new()
        };
        Ok((
            data,
            format!(
                "{w} × {h} px · {}{quality}",
                self.format.extension().to_uppercase()
            ),
        ))
    }
}
impl Processor for Recipe {
    fn extension(&self) -> Option<&'static str> {
        Some(self.format.extension())
    }
    fn run(
        &self,
        path: &Path,
        ctx: &JobContext,
        stage: Option<&mut tempfile::NamedTempFile>,
    ) -> Result<String> {
        let (encoded, summary) = self.render(path, ctx)?;
        stage
            .context("Missing image staging file")?
            .write_all(&encoded)?;
        Ok(summary)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub before: String,
    pub after: String,
    pub original: (u32, u32),
    pub result: (u32, u32),
}
struct Proxy {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
    pixels: RgbaImage,
    original: (u32, u32),
    url: String,
}
#[derive(Default)]
pub struct PreviewCache(Option<Proxy>);
fn uri(bytes: &[u8]) -> String {
    let mime = if bytes.starts_with(b"RIFF") {
        "webp"
    } else if bytes.starts_with(&[255, 216]) {
        "jpeg"
    } else {
        "png"
    };
    format!("data:image/{mime};base64,{}", STANDARD.encode(bytes))
}
impl PreviewCache {
    pub fn preview(&mut self, path: &Path, edit: &Recipe, ctx: &JobContext) -> Result<Preview> {
        ctx.step(1)?;
        edit.validate()?;
        crate::files::validate(path, false)?;
        let meta = path.metadata()?;
        let modified = meta.modified().ok();
        if self
            .0
            .as_ref()
            .is_none_or(|p| p.path != path || p.modified != modified || p.len != meta.len())
        {
            self.0 = None;
            let decoded = crate::files::decode(path)?;
            ctx.step(30)?;
            let original = decoded.dimensions();
            let size = geometry::proxy_size(original.0, original.1);
            let pixels = if size == original {
                decoded.into_rgba8()
            } else {
                decoded.thumbnail(size.0, size.1).into_rgba8()
            };
            let url = uri(&encode::png(&pixels)?);
            self.0 = Some(Proxy {
                path: path.into(),
                modified,
                len: meta.len(),
                pixels,
                original,
                url,
            });
        }
        ctx.step(45)?;
        let proxy = self.0.as_ref().context("Preview unavailable")?;
        let (mut pixels, result) =
            geometry::transform(proxy.pixels.clone(), proxy.original, edit, true)?;
        ctx.step(60)?;
        let after = uri(&encode::preview_encoded(&mut pixels, edit)?);
        ctx.step(99)?;
        Ok(Preview {
            before: proxy.url.clone(),
            after,
            original: proxy.original,
            result,
        })
    }
}
