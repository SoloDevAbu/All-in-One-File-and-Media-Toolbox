use super::bounds;
use crate::files::{validate, IMAGE_BYTES};
use anyhow::{bail, ensure, Context, Result};
use image::{metadata::Orientation, DynamicImage, ImageDecoder, ImageFormat, Limits, RgbaImage};
use resvg::{tiny_skia, usvg};
use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    path::Path,
};

#[derive(Default)]
pub struct Source {
    pub pixels: DynamicImage,
    pub exif: Option<Vec<u8>>,
    pub icc: Option<Vec<u8>>,
}
pub fn svg_hint(path: &Path, header: &[u8]) -> bool {
    let prefix = String::from_utf8_lossy(header);
    let prefix = prefix.trim_start_matches('\u{feff}').trim_start();
    prefix.starts_with("<svg")
        || (path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("svg"))
            && prefix.starts_with('<'))
}
pub fn avif_hint(header: &[u8]) -> bool {
    matches!(header.get(4..12), Some(b"ftypavif" | b"ftypavis"))
}
fn svg(file: File) -> Result<Source> {
    let mut text = String::new();
    file.take(2_097_153).read_to_string(&mut text)?;
    ensure!(text.len() <= 2_097_152, "SVG exceeds 2 MiB");
    let doc = usvg::roxmltree::Document::parse(&text)?;
    ensure!(
        doc.root_element().tag_name().name() == "svg",
        "Invalid SVG root"
    );
    for (i, node) in doc.descendants().enumerate() {
        ensure!(i < 20_000, "Too many SVG nodes");
        ensure!(
            !matches!(
                node.tag_name().name(),
                "animate"
                    | "animateMotion"
                    | "animateTransform"
                    | "set"
                    | "script"
                    | "image"
                    | "foreignObject"
                    | "text"
                    | "filter"
                    | "use"
                    | "pattern"
                    | "style"
            ),
            "Flatten SVG text, styles, references, animation and filters before importing"
        );
        ensure!(
            !node
                .attributes()
                .any(|a| a.name() == "href" || a.value().contains("animation:")),
            "External SVG references or animation are unsupported"
        );
    }
    let tree =
        usvg::Tree::from_xmltree(&doc, &usvg::Options::default(), &usvg::Resolvers::default())?;
    let size = tree.size().to_int_size();
    let (w, h) = (size.width(), size.height());
    bounds(w, h)?;
    let mut canvas = tiny_skia::Pixmap::new(w, h).context("Invalid SVG canvas")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut canvas.as_mut(),
    );
    Ok(Source {
        pixels: DynamicImage::ImageRgba8(
            RgbaImage::from_raw(w, h, canvas.take_demultiplied()).context("Invalid raster")?,
        ),
        exif: None,
        icc: None,
    })
}
// MPF APP2 can follow several large metadata blocks. Inspect JPEG markers up
// to the first scan without allocating buffers proportional to their lengths.
fn check_single_jpeg(reader: &mut BufReader<File>) -> Result<()> {
    reader.seek_relative(2)?;
    let mut byte = [0];
    loop {
        reader.read_exact(&mut byte)?;
        ensure!(byte[0] == 0xff, "Malformed JPEG header");
        while byte[0] == 0xff {
            reader.read_exact(&mut byte)?;
        }
        match byte[0] {
            0xda | 0xd9 => break,
            0x01 | 0xd0..=0xd7 => continue,
            marker => {
                let mut size = [0; 2];
                reader.read_exact(&mut size)?;
                let mut len = i64::from(u16::from_be_bytes(size)) - 2;
                ensure!(len >= 0, "Invalid JPEG segment");
                if marker == 0xe2 && len >= 4 {
                    let mut prefix = [0; 4];
                    reader.read_exact(&mut prefix)?;
                    ensure!(&prefix != b"MPF\0", "Multi-picture JPEG is unsupported");
                    len -= 4;
                }
                reader.seek_relative(len)?;
            }
        }
    }
    reader.rewind()?;
    Ok(())
}

pub fn read_image(path: &Path, metadata: bool) -> Result<Source> {
    validate(path, false)?;
    let file = File::open(path)?;
    ensure!(
        file.metadata()?.len() <= IMAGE_BYTES,
        "Image exceeds 64 MiB"
    );
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut header = [0; 12];
    reader
        .read_exact(&mut header)
        .context("Truncated image header")?;
    reader.rewind()?;
    if svg_hint(path, &header) {
        return svg(reader.into_inner());
    }
    if avif_hint(&header) {
        let mut bytes = Vec::new();
        reader.take(IMAGE_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() as u64 <= IMAGE_BYTES, "AVIF exceeds 64 MiB");
        let info = heifer::read_info(&bytes)?;
        ensure!(
            !info.has_sequence && &header[8..] != b"avis",
            "Animated AVIF is unsupported"
        );
        bounds(info.width, info.height)?;
        ensure!(
            heifer::HeifFile::parse(&bytes)?.top_level_image_ids().len() == 1,
            "Multi-image AVIF is unsupported"
        );
        let opts = heifer::Options::new()
            .with_max_threads(1)
            .with_max_pixels(36_000_000)
            .with_max_memory_bytes(320 * 1024 * 1024);
        let image = heifer::decode_rgba8(&bytes, &opts)?;
        let data = if metadata {
            heifer::read_metadata(&bytes)?
        } else {
            Default::default()
        };
        let pixels = RgbaImage::from_raw(image.width, image.height, image.data)
            .context("Invalid AVIF data")?;
        return Ok(Source {
            pixels: DynamicImage::ImageRgba8(pixels),
            exif: data.exif,
            icc: data.icc_profile,
        });
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(320 * 1024 * 1024);
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    use image::codecs::{bmp, ico, jpeg, png, tiff as image_tiff, webp};
    let mut decoder: Box<dyn ImageDecoder> =
        match image::guess_format(&header).context("Unrecognized image header")? {
            ImageFormat::Png => {
                let d = png::PngDecoder::with_limits(reader, limits.clone())?;
                ensure!(!d.is_apng()?, "Animated PNG is unsupported");
                Box::new(d)
            }
            ImageFormat::WebP => {
                let d = webp::WebPDecoder::new(reader)?;
                ensure!(!d.has_animation(), "Animated WebP is unsupported");
                Box::new(d)
            }
            ImageFormat::Jpeg => {
                check_single_jpeg(&mut reader)?;
                Box::new(jpeg::JpegDecoder::new(reader)?)
            }
            ImageFormat::Bmp => Box::new(bmp::BmpDecoder::new(reader)?),
            ImageFormat::Ico => {
                ensure!(
                    header[4..6] == [1, 0],
                    "Multi-resolution ICO is unsupported"
                );
                Box::new(ico::IcoDecoder::new(reader)?)
            }
            ImageFormat::Tiff => {
                ensure!(
                    !tiff::decoder::Decoder::new(&mut reader)?.more_images(),
                    "Multi-page TIFF is unsupported"
                );
                reader.rewind()?;
                Box::new(image_tiff::TiffDecoder::new(reader)?)
            }
            _ => bail!(
                "Unsupported image. Select a static JPG, PNG, WebP, AVIF, BMP, TIFF, ICO or SVG"
            ),
        };
    decoder.set_limits(limits)?;
    let (w, h) = decoder.dimensions();
    bounds(w, h)?;
    let orientation = decoder.orientation()?;
    let mut exif = if metadata {
        decoder.exif_metadata()?
    } else {
        None
    };
    if let Some(data) = &mut exif {
        let _ = Orientation::remove_from_exif_chunk(data);
    }
    let icc = if metadata {
        decoder.icc_profile()?
    } else {
        None
    };
    let mut pixels = DynamicImage::from_decoder(decoder)?;
    pixels.apply_orientation(orientation);
    Ok(Source { pixels, exif, icc })
}
