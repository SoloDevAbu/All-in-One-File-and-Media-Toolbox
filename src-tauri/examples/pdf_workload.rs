//! Generated inputs only. Exercise the same render, edit and publication paths as the app.
use anyhow::{ensure, Result};
use media_toolbox::{
    pdf::{self, Edit},
    processing::{process, JobContext, Operation, Options, Task},
};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

fn task(src: &Path, edit: Edit) -> Task {
    Task {
        source: src.into(),
        protected: Arc::default(),
        options: Options {
            operation: Operation::Pdf {
                edit: Box::new(edit),
            },
            directory: None,
            suffix: "-bench".into(),
            overwrite: false,
            report: false,
        },
    }
}
fn elapsed(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let case = args.next().unwrap();
    let root = PathBuf::from(args.next().unwrap()).canonicalize()?;
    let source = root.join("source.pdf");
    let ctx = JobContext {
        cancel: &AtomicBool::new(false),
        progress: &|_| {},
    };
    if case == "photos" {
        let mut paths = vec![];
        for i in 0..10 {
            let p = root.join(format!("clip-{i}.png"));
            image::RgbImage::from_fn(2048, 1536, |x, y| {
                image::Rgb([(x * y + i) as u8, ((x ^ y) + i) as u8, (y / 8 + i) as u8])
            })
            .save(&p)?;
            paths.push(p);
        }
        let input = paths.remove(0);
        let album = process(
            &task(
                &input,
                Edit {
                    mode: "images".into(),
                    extra: paths,
                    ..Edit::default()
                },
            ),
            &ctx,
        )?;
        fs::rename(album.path.unwrap(), &source)?;
    } else {
        pdf::fixture(&source, case.parse().unwrap_or(10))?;
    }
    let begin = Instant::now();
    let info = pdf::inspect(&source, "")?;
    let open = elapsed(begin);
    let first = Instant::now();
    let original = pdf::render(&source, "", 1, 1024)?;
    let render = elapsed(first);
    let thumbs = Instant::now();
    for i in 1..=10 {
        pdf::render(&source, "", i, 128)?;
    }
    let thumb = elapsed(thumbs) / 10.;
    let job = task(
        &source,
        Edit {
            mode: "compress".into(),
            lossy: case == "photos",
            downsample: 1280,
            ..Edit::default()
        },
    );
    let start = Instant::now();
    let out = process(&job, &ctx)?;
    let ms = elapsed(start);
    let output = out.path.unwrap();
    ensure!(pdf::inspect(&output, "")?.pages == info.pages);
    if case != "photos" {
        ensure!(original == pdf::render(&output, "", 1, 1024)?);
    }
    fs::remove_file(output)?;
    let loops = if case == "repeat" { 100 } else { 1 };
    let batch = Instant::now();
    for _ in 0..loops {
        pdf::inspect(&source, "")?;
        pdf::render(&source, "", info.pages, 128)?;
        let result = process(
            &task(
                &source,
                Edit {
                    mode: "info".into(),
                    ..Edit::default()
                },
            ),
            &ctx,
        )?;
        fs::remove_file(result.path.unwrap())?;
    }
    let total = elapsed(batch);
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let result = process(
        &job,
        &JobContext {
            cancel: &cancel,
            progress: &|p| {
                if p >= 8 {
                    cancel.store(true, Ordering::Release)
                }
            },
        },
    );
    ensure!(result.is_err() && cancel.load(Ordering::Acquire));
    let cancel_ms = elapsed(start);
    println!(
        "{}",
        json!({"pages":info.pages,"input":out.input_bytes,"output":out.output_bytes,"open_ms":open,"first_ms":render,"thumbnail_ms":thumb,"compress_ms":ms,"pages_per_s":info.pages as f64*1000./ms,"batch":loops,"batch_ms":total,"cancel_ms":cancel_ms})
    );
    Ok(())
}
