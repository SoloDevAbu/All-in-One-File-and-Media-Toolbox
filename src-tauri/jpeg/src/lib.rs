//! Compile image-rs's generic JPEG kernels for throughput even when the
//! desktop shell is optimized for size. Borrow both pixel layouts directly.
use image::{codecs::jpeg::JpegEncoder, ImageEncoder, ImageResult, RgbImage, RgbaImage};
use std::io::Write;

pub fn rgb(writer: &mut dyn Write, pixels: &RgbImage, quality: u8) -> ImageResult<()> {
    JpegEncoder::new_with_quality(writer, quality).encode_image(pixels)
}

pub fn rgba(
    writer: &mut dyn Write,
    pixels: &RgbaImage,
    quality: u8,
    exif: Option<Vec<u8>>,
    profile: Option<Vec<u8>>,
) -> ImageResult<()> {
    let mut encoder = JpegEncoder::new_with_quality(writer, quality);
    if let Some(data) = exif {
        encoder
            .set_exif_metadata(data)
            .map_err(image::ImageError::Unsupported)?;
    }
    if let Some(data) = profile {
        encoder
            .set_icc_profile(data)
            .map_err(image::ImageError::Unsupported)?;
    }
    encoder.encode_image(pixels)
}
