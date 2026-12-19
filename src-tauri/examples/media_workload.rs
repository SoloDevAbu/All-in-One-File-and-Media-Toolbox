//! Generated release workloads. The parent samples this process and its children.
use anyhow::{ensure, Result};
use media_toolbox::{
    media::{preview, probe, runner, Media},
    processing::{process, JobContext, Operation, Options, Task},
};
use std::{
    env, fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

fn main() -> Result<()> {
    let args: Vec<_> = env::args().collect();
    let kind = args[1].as_str();
    let dir = PathBuf::from(&args[2]).canonicalize()?;
    let cancelled = AtomicBool::new(false);
    let ctx = JobContext {
        cancel: &cancelled,
        progress: &|_| {},
    };
    let mut path = dir.join("source.mp4");
    let (dim, fps, seconds) = match kind {
        "1080p" => ("1920x1080", 24, 1.),
        "4k" => ("3840x2160", 24, 0.5),
        "8k" => ("7680x4320", 24, 0.25),
        "long" => ("128x72", 1, 1800.),
        "100" | "1000" => ("128x72", 10, 0.2),
        "cancel" => ("1280x720", 30, 4.),
        _ => ("1280x720", 24, 1.),
    };
    let mut edit = Media {
        video: "mpeg4".into(),
        ..Default::default()
    };
    let count = kind.parse::<usize>().unwrap_or(1);
    let mut duration = seconds;
    if kind.starts_with("seek") {
        path = dir.join("source.wav");
        duration = 1.;
        edit = Media {
            format: "flac".into(),
            audio: "flac".into(),
            start: probe(&path, &ctx)?.duration - 1.,
            ..Default::default()
        };
    } else {
        let mut cmd = runner::command(false);
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            &format!("testsrc2=size={dim}:rate={fps}"),
            "-f",
            "lavfi",
            "-i",
            "sine=sample_rate=48000",
            "-t",
            &seconds.to_string(),
            "-threads",
            "2",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
        ])
        .arg(&path);
        runner::run(cmd, &ctx, seconds, 300)?;
    }
    let mut label = String::new();
    match kind {
        "hardware" => edit.video = "h264".into(),
        "long" => {
            edit.video = "copy".into();
            edit.audio = "copy".into();
        }
        "gif" => {
            edit.format = "gif".into();
            edit.audio = "none".into();
            edit.width = 480;
            edit.fps = 12.;
        }
        "cancel" => {
            edit.video = "vp9".into();
            edit.format = "webm".into();
            edit.audio = "opus".into();
        }
        "100" | "1000" => {
            edit.format = "mp3".into();
            edit.audio = "mp3".into();
        }
        _ => {}
    }
    let mut total = 0;
    let inputs = (0..count)
        .map(|i| dir.join(format!("clip-{i}.mp4")))
        .collect::<Vec<_>>();
    if count > 1 {
        for file in &inputs {
            fs::copy(&path, file)?;
        }
    }
    let before = fs::read_dir(&dir)?.count();
    let start = Instant::now();
    if kind == "timeline" {
        let now = Instant::now();
        let peaks = preview::wave(&path, 0., seconds, 0, &ctx)?;
        ensure!(!peaks.is_empty() && peaks.len() <= 1600);
        let wave_ms = now.elapsed().as_secs_f64() * 1000.;
        for i in 0..12 {
            preview::still(&path, i as f64 / 12., 128, &ctx)?;
        }
        let ms = start.elapsed().as_secs_f64() * 1000.;
        println!(
            "{}",
            serde_json::json!({"ms":ms,"wave_ms":wave_ms,"thumbnail_ms":(ms-wave_ms)/12.})
        );
        return Ok(());
    }
    for input in inputs {
        let task = Task {
            source: if count > 1 { input } else { path.clone() },
            options: Options {
                operation: Operation::Media {
                    edit: Box::new(edit.clone()),
                },
                directory: None,
                overwrite: false,
                report: false,
                suffix: "-bench".into(),
            },
            protected: Default::default(),
        };
        let result = process(
            &task,
            &JobContext {
                cancel: &cancelled,
                progress: &|p| {
                    if kind == "cancel" && p >= 3 {
                        cancelled.store(true, Ordering::Release)
                    }
                },
            },
        );
        if kind == "cancel" {
            ensure!(cancelled.load(Ordering::Acquire) && result.is_err());
            ensure!(fs::read_dir(&dir)?.count() == before, "Orphaned stage");
            break;
        }
        let out = result?;
        total += out.output_bytes;
        label = out.value;
        let output = out.path.unwrap();
        if count == 1 {
            let meta = probe(&output, &ctx)?;
            ensure!(meta.duration > 0.);
            if edit.movie() {
                ensure!(format!("{}x{}", meta.width, meta.height) == dim);
            }
        }
        fs::remove_file(output)?;
    }
    let elapsed = start.elapsed().as_secs_f64();
    println!(
        "{}",
        serde_json::json!({"ms":elapsed*1000.,"files_s":count as f64/elapsed,"encoded_bytes":total,"media_seconds_s":if kind=="cancel"{0.}else{duration*count as f64/elapsed},"encoder":label})
    );
    Ok(())
}
