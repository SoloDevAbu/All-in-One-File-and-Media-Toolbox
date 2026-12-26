use super::*;
use crate::imaging::resample;
use image::{GrayImage, Pixel, Rgba, RgbaImage};

fn brush(mask: &mut GrayImage, stroke: &Stroke, ctx: &JobContext, budget: &mut u64) -> Result<()> {
    let (w, h) = mask.dimensions();
    let r = (stroke.radius * w.min(h) as f32).max(1.);
    let value = if stroke.restore { 255 } else { 0 };
    let mut last = None;
    for &[u, v] in &stroke.points {
        let (x, y) = (u * w as f32, v * h as f32);
        let (a, b) = last.unwrap_or((x, y));
        let n = ((x - a).hypot(y - b) / (r * 0.6)).ceil().max(1.) as u32;
        *budget = budget
            .checked_sub(n as u64 * (r.ceil() as u64).pow(2))
            .context("Too many brush marks. Simplify strokes.")?;
        for i in 1..=n {
            if ctx.cancel.load(std::sync::atomic::Ordering::Acquire) {
                anyhow::bail!("Cancelled")
            }
            let cx = a + (x - a) * i as f32 / n as f32;
            let cy = b + (y - b) * i as f32 / n as f32;
            for row in (cy - r).ceil() as u32..=((cy + r) as u32).min(h - 1) {
                let span = (r * r - (row as f32 - cy).powi(2)).max(0.).sqrt();
                let left = ((cx - span).ceil() as u32).min(w);
                let right = ((cx + span) as u32 + 1).min(w);
                let base = (row * w) as usize;
                mask.as_mut()[base + left as usize..base + right as usize].fill(value);
            }
        }
        last = Some((x, y));
    }
    Ok(())
}

// One reduced frame and a 100 KiB mask. Exports always read the original.
#[derive(Default)]
pub struct Proxy(Option<(PathBuf, std::time::SystemTime, String, RgbaImage, Vec<u8>)>);
pub fn render(
    edit: &Edit,
    path: &Path,
    slot: &mut Option<Worker>,
    ctx: &JobContext,
    preview: Option<&mut Proxy>,
) -> Result<RgbaImage> {
    let modified = path.metadata()?.modified()?;
    let (img, bytes) = if let Some((_, _, _, img, bytes)) = preview
        .as_ref()
        .and_then(|p| p.0.as_ref())
        .filter(|(file, time, model, _, _)| {
            file == path && *time == modified && *model == edit.model
        }) {
        (img.clone(), bytes.clone())
    } else {
        let mut img = decode(path)?.into_rgba8();
        ctx.step(10)?;
        let small = white(DynamicImage::ImageRgba8(resample(
            &mut img, 320, 320, false,
        )?));
        let bytes = session::infer(edit, slot, small, ctx)?;
        if let Some(proxy) = preview {
            img = DynamicImage::ImageRgba8(img)
                .thumbnail(1200, 1200)
                .into_rgba8();
            proxy.0 = Some((
                path.to_owned(),
                modified,
                edit.model.clone(),
                img.clone(),
                bytes.clone(),
            ));
        }
        (img, bytes)
    };
    ctx.step(45)?;
    let mut dst = img;
    let (w, h) = dst.dimensions();
    let mut mask = GrayImage::from_raw(320, 320, bytes).context("Invalid model output")?;
    for v in mask.as_mut() {
        *v = (((*v as f32 - 128.) * (1. + f32::from(edit.smooth) / 25.)) + 128. + edit.shift as f32)
            .clamp(0., 255.) as u8;
    }
    if edit.smooth > 0 {
        mask = imageops::blur(&mask, edit.smooth as f32 / 75.);
    }
    let mut mask = imageops::resize(&mask, w, h, imageops::FilterType::CatmullRom);
    let mut budget = 250_000_000;
    for stroke in &edit.strokes {
        brush(&mut mask, stroke, ctx, &mut budget)?;
    }
    if edit.feather > 0 {
        mask = imageops::fast_blur(
            &mask,
            (edit.feather as f32 * w.min(h) as f32 / 1000.).max(0.6),
        );
    }
    ctx.step(65)?;
    let back = match edit.background.as_str() {
        "blur" => {
            let proxy = imageops::thumbnail(&dst, w.min(640), h.min(640));
            Some(resample(
                &mut imageops::fast_blur(&proxy, edit.blur.max(1) as f32),
                w,
                h,
                false,
            )?)
        }
        "image" => Some(resample(
            &mut decode(
                edit.backdrop
                    .as_ref()
                    .context("Select a background image")?,
            )?
            .into_rgba8(),
            w,
            h,
            true,
        )?),
        _ => None,
    };
    let [r, g, b] = edit.color;
    for (y, row) in dst.rows_mut().enumerate() {
        if y % 128 == 0 {
            ctx.step(70 + (y * 18 / h as usize) as u8)?;
        }
        for (x, p) in row.enumerate() {
            p[3] = ((u16::from(p[3]) * u16::from(mask.as_raw()[y * w as usize + x]) + 127) / 255)
                as u8;
            if edit.background != "transparent" {
                let mut bg = back
                    .as_ref()
                    .map_or(Rgba([r, g, b, 255]), |im| *im.get_pixel(x as u32, y as u32));
                bg.blend(p);
                *p = bg;
            }
        }
    }
    Ok(dst)
}
