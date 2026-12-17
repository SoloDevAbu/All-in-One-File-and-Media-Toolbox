use super::{Codec, Recipe, Source};
use crate::processing::JobContext;
use anyhow::{bail, ensure, Result};
use image::{
    codecs::{
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType, PngEncoder},
        tiff::TiffEncoder,
        webp::WebPEncoder,
    },
    ExtendedColorType, ImageEncoder, ImageFormat, RgbaImage,
};
use std::io::{Cursor, Write};

const MAX_ENCODED: usize = 160 * 1024 * 1024;
#[derive(Default)]
struct Buffer(Cursor<Vec<u8>>);
impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.0.position() as usize + bytes.len() > MAX_ENCODED {
            return Err(std::io::Error::other("Encoded image exceeds 160 MiB"));
        }
        self.0.write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl std::io::Seek for Buffer {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}

fn webp(img: &RgbaImage, quality: u8) -> Result<Vec<u8>> {
    let mut output = std::ptr::null_mut();
    let (w, h) = (img.width() as i32, img.height() as i32);
    // SAFETY: RgbaImage is tightly packed, dimensions are bounded by 16384,
    // and libwebp owns the returned allocation until the matching WebPFree.
    unsafe {
        let n = libwebp_sys::WebPEncodeRGBA(img.as_ptr(), w, h, w * 4, quality.into(), &mut output);
        ensure!(n > 0 && !output.is_null(), "WebP encoding failed");
        let result = std::slice::from_raw_parts(output, n).to_vec();
        libwebp_sys::WebPFree(output.cast());
        Ok(result)
    }
}

pub fn png(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut out = Buffer::default();
    PngEncoder::new(&mut out).write_image(
        img,
        img.width(),
        img.height(),
        ExtendedColorType::Rgba8,
    )?;
    Ok(out.0.into_inner())
}
fn encode(img: &RgbaImage, edit: &Recipe, meta: &Source, q: u8) -> Result<Vec<u8>> {
    let mut out = Buffer::default();
    let (w, h) = img.dimensions();
    let exif = meta.exif.as_ref().filter(|_| edit.keep_exif);
    let icc = meta.icc.as_ref().filter(|_| edit.keep_profile);
    let tags = |encoder: &mut dyn ImageEncoder| -> Result<()> {
        if let Some(profile) = icc {
            encoder.set_icc_profile(profile.clone())?;
        }
        if let Some(data) = exif {
            encoder.set_exif_metadata(data.clone())?;
        }
        Ok(())
    };
    match edit.format {
        Codec::Jpg => {
            let mut encoder = JpegEncoder::new_with_quality(&mut out, q);
            tags(&mut encoder)?;
            encoder.encode_image(img)?;
        }
        Codec::Png => {
            let mut encoder = PngEncoder::new_with_quality(
                &mut out,
                if edit.optimize {
                    CompressionType::Best
                } else {
                    CompressionType::Default
                },
                FilterType::Adaptive,
            );
            tags(&mut encoder)?;
            encoder.write_image(img, w, h, ExtendedColorType::Rgba8)?;
        }
        Codec::Webp if edit.lossless => {
            let mut encoder = WebPEncoder::new_lossless(&mut out);
            tags(&mut encoder)?;
            encoder.write_image(img, w, h, ExtendedColorType::Rgba8)?;
        }
        Codec::Webp => return webp(img, q),
        Codec::Tiff => {
            let mut encoder = TiffEncoder::new(&mut out);
            tags(&mut encoder)?;
            encoder.write_image(img, w, h, ExtendedColorType::Rgba8)?;
        }
        Codec::Avif => {
            use gamut_avif::AvifEncoder;
            use gamut_core::{Dimensions, EncodeImage, ImageRef, Rgba8};
            let mut encoder = if edit.lossless {
                AvifEncoder::new()
            } else {
                AvifEncoder::lossy(q)
            };
            if let Some(data) = exif {
                encoder = encoder.with_exif(data)
            }
            if let Some(profile) = icc {
                encoder = encoder.with_icc_profile(profile)
            }
            let input = ImageRef::<Rgba8>::new(
                img,
                Dimensions {
                    width: w,
                    height: h,
                },
            )?;
            return Ok(encoder
                .with_speed(gamut_avif::Speed::Fastest)
                .with_threads(std::num::NonZeroUsize::new(1))
                .encode_to_vec(input)?);
        }
        Codec::Bmp | Codec::Ico => {
            let codec = if edit.format == Codec::Bmp {
                ImageFormat::Bmp
            } else {
                ImageFormat::Ico
            };
            image::write_buffer_with_format(&mut out, img, w, h, ExtendedColorType::Rgba8, codec)?;
        }
    }
    Ok(out.0.into_inner())
}

pub fn compress(
    img: &RgbaImage,
    edit: &Recipe,
    meta: &Source,
    input: u64,
    ctx: &JobContext,
) -> Result<(Vec<u8>, u8)> {
    ctx.step(60)?;
    let bytes = encode(img, edit, meta, edit.quality)?;
    let target = edit.target_kb.map(|value| value * 1024);
    if !edit.lossy() {
        ensure!(
            target.is_none_or(|t| bytes.len() as u64 <= t),
            "Cannot reach the requested size losslessly. Try a lossy format or reduce dimensions."
        );
        return Ok((bytes, edit.quality));
    }
    let automatic = target.is_none() && edit.optimize;
    let budget = target.unwrap_or(if automatic { input } else { u64::MAX });
    if bytes.len() as u64 <= budget {
        return Ok((bytes, edit.quality));
    }
    // At most seven further trials, reusing the transformed frame.
    let mut best = None;
    let mut lo = if automatic {
        edit.quality.saturating_sub(12).max(1)
    } else {
        1
    };
    let mut hi = edit.quality - 1;
    let mut progress = 64;
    let mut smallest = bytes.len();
    let mut fallback = automatic.then_some((bytes, edit.quality));
    while lo <= hi {
        ctx.step(progress)?;
        progress += 4;
        let mid = lo + (hi - lo) / 2;
        let candidate = encode(img, edit, meta, mid)?;
        smallest = smallest.min(candidate.len());
        if candidate.len() as u64 <= budget {
            best = Some((candidate, mid));
            fallback = None;
            lo = mid + 1;
        } else {
            if fallback
                .as_ref()
                .is_some_and(|(value, _)| candidate.len() < value.len())
            {
                fallback = Some((candidate, mid))
            }
            hi = mid - 1;
        }
    }
    if let Some(value) = best.or(fallback) {
        return Ok(value);
    }
    bail!("Target size cannot be reached. Smallest trial was {} KiB. Reduce dimensions or increase the target.",smallest.div_ceil(1024))
}
pub fn preview_encoded(img: &RgbaImage, edit: &Recipe) -> Result<Vec<u8>> {
    if !edit.lossy() {
        return png(img);
    }
    if edit.format == Codec::Avif {
        // Even the fastest AV1 preset is expensive during slider movement.
        let small;
        let longest = img.width().max(img.height());
        let img = if longest > 224 {
            small = super::geometry::resample(
                img,
                (img.width() * 224 / longest).max(1),
                (img.height() * 224 / longest).max(1),
                false,
            )?;
            &small
        } else {
            img
        };
        let data = encode(img, edit, &Source::default(), edit.quality)?;
        let frame = heifer::decode_rgba8(
            &data,
            &heifer::Options::new()
                .with_max_threads(1)
                .with_max_pixels(2_000_000),
        )?;
        let pixels = RgbaImage::from_raw(frame.width, frame.height, frame.data)
            .ok_or_else(|| anyhow::anyhow!("Invalid AVIF preview"))?;
        return png(&pixels);
    }
    encode(img, edit, &Source::default(), edit.quality)
}
