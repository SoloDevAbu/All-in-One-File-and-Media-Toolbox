use super::{bounds, Mode, Recipe, Resize};
use anyhow::{ensure, Context, Result};
use fast_image_resize::{
    images::TypedImage, pixels::U8x4, FilterType, ResizeAlg, ResizeOptions, Resizer,
};
use image::{imageops, Rgba, RgbaImage};
use resvg::tiny_skia::{FilterQuality, IntSize, Pixmap, PixmapPaint, Transform};

pub fn resample(pixels: &mut RgbaImage, w: u32, h: u32, fill: bool) -> Result<RgbaImage> {
    bounds(w, h)?;
    // Match the library's own premultiplied scratch view. This shares the
    // same SIMD kernels across all three views without copying input pixels.
    // The resizer borrows the source read-only.
    let source = TypedImage::<U8x4>::from_buffer(pixels.width(), pixels.height(), pixels.as_mut())?;
    let mut result = RgbaImage::new(w, h);
    let mut output = TypedImage::<U8x4>::from_buffer(w, h, result.as_mut())?;
    let mut options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    if fill {
        options = options.fit_into_destination(None)
    }
    Resizer::new().resize_typed(&source, &mut output, &options)?;
    Ok(result)
}

fn dimensions(opts: &Resize, w: u32, h: u32) -> Result<(u32, u32)> {
    let (x, y) = (f64::from(w), f64::from(h));
    let (mw, mh) = (f64::from(opts.width), f64::from(opts.height));
    let (sx, sy) = match opts.mode {
        Mode::Percent => (opts.percent / 100., opts.percent / 100.),
        Mode::Fit => {
            let scale = (mw / x).min(mh / y);
            (scale, scale)
        }
        Mode::Exact => (mw / x, mh / y),
        Mode::Fill if opts.no_upscale => {
            let clamp = (x / mw).min(y / mh).min(1.);
            (mw * clamp / x, mh * clamp / y)
        }
        Mode::Fill => (mw / x, mh / y),
    };
    let dim = |v: f64, s: f64| {
        (v * if opts.no_upscale { s.min(1.) } else { s })
            .round()
            .max(1.) as u32
    };
    let size = (dim(x, sx), dim(y, sy));
    bounds(size.0, size.1)?;
    Ok(size)
}

fn rotated(w: u32, h: u32, angle: f32) -> (u32, u32) {
    match angle.rem_euclid(360.) {
        0. | 180. => (w, h),
        90. | 270. => (h, w),
        _ => {
            let (sin, cos) = angle.to_radians().sin_cos();
            let span = |x: u32, y: u32| (x as f32 * cos.abs() + y as f32 * sin.abs()).ceil() as u32;
            (span(w, h), span(h, w))
        }
    }
}
fn rotate(mut img: RgbaImage, angle: f32) -> Result<RgbaImage> {
    let (w, h) = img.dimensions();
    let (ow, oh) = rotated(w, h, angle);
    bounds(ow, oh)?;
    Ok(match angle.rem_euclid(360.) {
        0. => img,
        90. => imageops::rotate90(&img),
        180. => {
            imageops::rotate180_in_place(&mut img);
            img
        }
        270. => imageops::rotate270(&img),
        _ => {
            for pixel in img.pixels_mut() {
                let alpha = u16::from(pixel[3]);
                for channel in &mut pixel.0[..3] {
                    *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8
                }
            }
            let source = Pixmap::from_vec(
                img.into_raw(),
                IntSize::from_wh(w, h).context("Empty image")?,
            )
            .context("Invalid pixels")?;
            let mut canvas = Pixmap::new(ow, oh).context("Invalid canvas")?;
            let transform = Transform::from_translate(-(w as f32) / 2., -(h as f32) / 2.)
                .post_rotate(angle)
                .post_translate(ow as f32 / 2., oh as f32 / 2.);
            let paint = PixmapPaint {
                quality: FilterQuality::Bicubic,
                ..Default::default()
            };
            canvas.draw_pixmap(0, 0, source.as_ref(), &paint, transform, None);
            RgbaImage::from_raw(ow, oh, canvas.take_demultiplied()).context("Invalid rotation")?
        }
    })
}

// Map the crop to a proxy but calculate output dimensions in original pixel space.
pub fn transform(
    mut img: RgbaImage,
    original: (u32, u32),
    edit: &Recipe,
    preview: bool,
) -> Result<(RgbaImage, (u32, u32))> {
    let (mut w, mut h) = original;
    if let Some(c) = &edit.crop {
        ensure!(
            c.width > 0
                && c.height > 0
                && c.x.saturating_add(c.width) <= w
                && c.y.saturating_add(c.height) <= h,
            "Crop lies outside the image"
        );
        let px = |v: u32, a: u32, b: u32| ((v as u64 * a as u64 + b as u64 / 2) / b as u64) as u32;
        let x = px(c.x, img.width(), w).min(img.width() - 1);
        let y = px(c.y, img.height(), h).min(img.height() - 1);
        let cw = px(c.width, img.width(), w).clamp(1, img.width() - x);
        let ch = px(c.height, img.height(), h).clamp(1, img.height() - y);
        img = imageops::crop_imm(&img, x, y, cw, ch).to_image();
        (w, h) = (c.width, c.height);
    }
    if edit.flip_x {
        imageops::flip_horizontal_in_place(&mut img)
    }
    if edit.flip_y {
        imageops::flip_vertical_in_place(&mut img)
    }
    (w, h) = rotated(w, h, edit.angle);
    bounds(w, h)?;
    img = rotate(img, edit.angle)?;
    if let Some(r) = &edit.resize {
        (w, h) = dimensions(r, w, h)?;
        let (pw, ph) = if preview { proxy_size(w, h) } else { (w, h) };
        if img.dimensions() != (pw, ph) {
            img = resample(&mut img, pw, ph, matches!(r.mode, Mode::Fill))?;
        }
    }
    edit.check_size(w, h)?;
    if let Some(bg) = edit.background {
        let mut flat =
            RgbaImage::from_pixel(img.width(), img.height(), Rgba([bg[0], bg[1], bg[2], 255]));
        imageops::overlay(&mut flat, &img, 0, 0);
        // Floating-point blending can round the opaque destination alpha to 254.
        for pixel in flat.pixels_mut() {
            pixel[3] = 255;
        }
        img = flat;
    }
    Ok((img, (w, h)))
}
pub fn proxy_size(w: u32, h: u32) -> (u32, u32) {
    let scale = (896. / w.max(h) as f64).min(1.);
    (
        ((w as f64 * scale).round() as u32).max(1),
        ((h as f64 * scale).round() as u32).max(1),
    )
}

#[test]
fn typed_batch_resize_preserves_source_and_original_lanczos_pixels() {
    use fast_image_resize::{
        images::{Image, ImageRef},
        PixelType,
    };
    let original = RgbaImage::from_fn(83, 49, |x, y| {
        Rgba([x as u8, y as u8, (x * y) as u8, (x + 7 * y) as u8])
    });
    let mut pixels = original.clone();
    let source = ImageRef::new(83, 49, &original, PixelType::U8x4).unwrap();
    for (w, h, fill) in [
        (51, 36, false),
        (93, 61, true),
        (83, 11, false),
        (29, 49, true),
    ] {
        let mut expected = Image::new(w, h, PixelType::U8x4);
        let mut options =
            ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
        if fill {
            options = options.fit_into_destination(None);
        }
        Resizer::new()
            .resize(&source, &mut expected, &options)
            .unwrap();
        assert_eq!(
            resample(&mut pixels, w, h, fill).unwrap().into_raw(),
            expected.into_vec()
        );
        assert_eq!(pixels, original);
    }
}
