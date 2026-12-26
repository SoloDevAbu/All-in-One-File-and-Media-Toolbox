use super::*;
use crate::pdf::ocr::{Layer, Pages, Word};
use serde::Serialize;
use std::io::Write;

#[derive(Serialize)]
pub struct Page {
    pub page: i32,
    pub text: String,
    pub confidence: Option<u32>,
    pub rotation: i32,
    pub embedded: bool,
}
fn recognize(
    edit: &Edit,
    img: DynamicImage,
    page: i32,
    slot: &mut Option<Worker>,
    ctx: &JobContext,
) -> Result<(Page, Vec<Word>)> {
    let [x, y, width, height] = edit.region.unwrap_or([0., 0., 1., 1.]);
    let (w, h) = (img.width() as f32, img.height() as f32);
    let mut frame = if edit.region.is_some() {
        img.crop_imm(
            (x * w) as u32,
            (y * h) as u32,
            (width * w) as u32,
            (height * h) as u32,
        )
    } else {
        img
    };
    ensure!(
        frame.width() >= 8 && frame.height() >= 8,
        "Choose a larger region"
    );
    let edge = frame.width().max(frame.height());
    if !(1200..=2800).contains(&edge) {
        let target = if edge > 2800 {
            2800
        } else {
            (edge * 2).min(1200)
        };
        let scale = |side: u32| ((side * target + edge / 2) / edge).max(1);
        let (w, h) = (scale(frame.width()), scale(frame.height()));
        frame = DynamicImage::ImageRgba8(crate::imaging::resample(
            &mut frame.into_rgba8(),
            w,
            h,
            false,
        )?);
    }
    let (w, h) = (frame.width() as f32, frame.height() as f32);
    let bytes = session::infer(edit, slot, white(frame), ctx)?;
    let mut lines = std::str::from_utf8(&bytes)?.lines();
    let (turns, angle) = lines
        .next()
        .and_then(|s| s.split_once(' '))
        .context("Missing OCR geometry")?;
    let turns: i32 = turns.parse()?;
    let (sin, cos) = angle.parse::<f32>()?.sin_cos();
    let (rw, rh) = if turns % 2 == 0 { (w, h) } else { (h, w) };
    let point = |a: f32, b: f32| {
        let (dx, dy) = (a - rw / 2., b - rh / 2.);
        let (u, v) = (
            0.5 + (dx * cos + dy * sin) / rw,
            0.5 + (dy * cos - dx * sin) / rh,
        );
        let (u, v) = match turns {
            1 => (v, 1. - u),
            2 => (1. - u, 1. - v),
            3 => (1. - v, u),
            _ => (u, v),
        };
        [x + u * width, y + v * height]
    };
    let mut text = String::new();
    let mut words = vec![];
    let mut total = 0;
    for line in lines {
        let cols: Vec<_> = line.splitn(7, ' ').collect();
        ensure!(cols.len() == 7, "Invalid recognition response");
        let (l, t, r, b) = (
            cols[0].parse()?,
            cols[1].parse()?,
            cols[2].parse()?,
            cols[3].parse()?,
        );
        total += cols[4].parse::<u32>()?.min(100);
        if !text.is_empty() {
            text.push(if cols[5] == "1" { '\n' } else { ' ' });
        }
        text.push_str(cols[6]);
        words.push(Word {
            value: cols[6].into(),
            corners: [point(l, b), point(r, b), point(l, t)],
        });
    }
    let confidence = Some(total.checked_div(words.len() as u32).unwrap_or(0));
    Ok((
        Page {
            page,
            text,
            confidence,
            rotation: turns * 90,
            embedded: false,
        },
        words,
    ))
}

pub fn run(
    edit: &Edit,
    path: &Path,
    ctx: &JobContext,
    slot: &mut Option<Worker>,
    mut stage: Option<&mut NamedTempFile>,
) -> Result<Vec<Page>> {
    let preview = stage.is_none();
    let doc = if is_pdf(path) {
        Some(Pages::new(path)?)
    } else {
        None
    };
    let selected = if let Some(d) = &doc {
        d.selected(&edit.pages)?
    } else {
        vec![1]
    };
    let mut layer = if !preview && edit.format == "pdf" {
        Some(Layer::open(path, doc.as_ref(), ctx)?)
    } else {
        None
    };
    let mut pages = Vec::new();
    let mut bytes = 0;
    for (n, &page) in selected.iter().enumerate() {
        ctx.step(4 + (85 * n / selected.len()) as u8)?;
        let existing = doc
            .as_ref()
            .map(|d| d.text(page))
            .transpose()?
            .unwrap_or_default();
        let result = if !preview && edit.text.is_some() {
            Page {
                page,
                text: edit.text.clone().unwrap(),
                confidence: None,
                rotation: 0,
                embedded: false,
            }
        } else if !existing.trim().is_empty() && (edit.region.is_none() || layer.is_some()) {
            Page {
                page,
                text: existing,
                confidence: None,
                rotation: 0,
                embedded: true,
            }
        } else {
            let img = if let Some(d) = &doc {
                d.raster(page)?
            } else {
                decode(path)?
            };
            let (p, words) = recognize(edit, img, page, slot, ctx)?;
            if let Some(l) = layer.as_mut() {
                l.add(page, words)?;
            }
            p
        };
        bytes += result.text.len();
        ensure!(
            bytes <= if preview { 262144 } else { 16 * 1024 * 1024 },
            "Select fewer pages or export directly"
        );
        pages.push(result);
        if edit.text.is_some() {
            break;
        }
    }
    if let Some(out) = stage.take() {
        ctx.step(90)?;
        if let Some(l) = layer {
            l.save(out)?;
        } else if edit.format == "json" {
            serde_json::to_writer_pretty(out, &pages)?;
        } else {
            let mut text = String::new();
            for p in &pages {
                if edit.format == "md" && edit.text.is_none() {
                    text += &format!("## Page {}\n\n", p.page);
                }
                text += &p.text;
                text += "\n\n";
            }
            if edit.format == "docx" {
                let dir = tempfile::tempdir()?;
                let src = dir.path().canonicalize()?.join("recognized.txt");
                std::fs::write(&src, text)?;
                crate::documents::Edit {
                    format: "docx".into(),
                    ..Default::default()
                }
                .run(&src, ctx, Some(out))?;
            } else {
                out.write_all(text.as_bytes())?;
            }
        }
    }
    Ok(pages)
}
