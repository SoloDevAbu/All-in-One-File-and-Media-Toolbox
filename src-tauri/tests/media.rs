use media_toolbox::{
    media::{probe, runner, Media},
    processing::{process, JobContext, Operation, Options, Task},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::{tempdir, TempDir};

fn fixture() -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("café 旅行.mp4");
    assert!(runner::command(false)
        .args([
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=160x96:rate=25",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
            "-t",
            "2",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
            "-threads",
            "1"
        ])
        .arg(&path)
        .output()
        .unwrap()
        .status
        .success());
    (dir, path)
}
fn task(src: &Path, edit: Media) -> Task {
    Task {
        source: src.into(),
        options: Options {
            operation: Operation::Media {
                edit: Box::new(edit),
            },
            directory: None,
            overwrite: false,
            report: false,
            suffix: "-out".into(),
        },
        protected: Default::default(),
    }
}
fn render(src: &Path, edit: Media) -> PathBuf {
    let ctx = JobContext {
        cancel: &AtomicBool::new(false),
        progress: &|_| {},
    };
    let path = process(&task(src, edit.clone()), &ctx)
        .unwrap_or_else(|e| panic!("{edit:?} {e:#}"))
        .path
        .unwrap();
    let mut cmd = runner::command(false);
    cmd.arg("-xerror");
    runner::input(&mut cmd, &path, 1);
    cmd.args(["-f", "null", "-"]);
    runner::run(cmd, &ctx, 1., 30).unwrap();
    path
}
fn recipe(f: &str, v: &str, a: &str) -> Media {
    Media {
        format: f.into(),
        video: v.into(),
        audio: a.into(),
        ..Default::default()
    }
}
#[test]
fn containers_decode() {
    let (_dir, p) = fixture();
    for (f, v, a) in [
        ("mp4", "mpeg4", "aac"),
        ("mkv", "vp9", "opus"),
        ("mov", "mpeg4", "aac"),
        ("m4v", "mpeg4", "aac"),
        ("webm", "vp8", "opus"),
        ("avi", "mpeg4", "mp3"),
        ("mpeg", "mpeg2video", "mp2"),
        ("wav", "", "pcm_s16le"),
        ("aiff", "", "pcm_s16be"),
        ("flac", "", "flac"),
        ("mp3", "", "mp3"),
        ("m4a", "", "aac"),
        ("aac", "", "aac"),
        ("ogg", "", "opus"),
        ("opus", "", "opus"),
        ("png", "", "none"),
        ("gif", "", "none"),
    ] {
        render(&p, recipe(f, v, a));
    }
}
#[test]
fn combined_edits_sync_and_copy() {
    let (_dir, p) = fixture();
    let ctx = JobContext {
        cancel: &AtomicBool::new(false),
        progress: &|_| {},
    };
    let edit = Media {
        start: 0.2,
        end: 1.7,
        speed: 1.5,
        width: 72,
        height: 44,
        fps: 20.,
        rotation: 90,
        flip_x: true,
        gain: -3.,
        channels: 1,
        fade_in: 0.1,
        fade_out: 0.1,
        sample_rate: 44100,
        text: "Test".into(),
        ..recipe("mp4", "mpeg4", "aac")
    };
    let out = render(&p, edit);
    let info = probe(&out, &ctx).unwrap();
    assert_eq!((info.width, info.height, info.rate), (72, 44, 44100));
    assert!(
        (info.fps - 20.).abs() < 1. && (info.duration - 1.).abs() < 0.11,
        "{info:?}"
    );
    let mut cmd = runner::command(true);
    cmd.args(["-show_entries", "stream=duration,start_time", "-of", "json"]);
    runner::input(&mut cmd, &out, 1);
    let data: serde_json::Value =
        serde_json::from_slice(&runner::run(cmd, &ctx, 0., 30).unwrap()).unwrap();
    for k in ["start_time", "duration"] {
        let value = |i: usize| {
            data["streams"][i][k]
                .as_str()
                .unwrap()
                .parse::<f64>()
                .unwrap()
        };
        assert!((value(0) - value(1)).abs() < 0.08, "{data}");
    }
    let copy = render(&p, recipe("mkv", "copy", "copy"));
    assert_eq!(probe(&copy, &ctx).unwrap().video, "mpeg4");
    let joined = render(
        &p,
        Media {
            extra: vec![p.clone()],
            ..recipe("mp4", "mpeg4", "aac")
        },
    );
    assert!((probe(&joined, &ctx).unwrap().duration - 4.).abs() < 0.2);
    let sound = render(
        &p,
        Media {
            extra: vec![p.clone()],
            normalize: true,
            ..recipe("wav", "", "pcm_s16le")
        },
    );
    assert!((probe(&sound, &ctx).unwrap().duration - 4.).abs() < 0.2);
    render(
        &p,
        Media {
            parts: 2,
            ..recipe("mp4", "mpeg4", "none")
        },
    );
}
#[test]
fn gif_round_trip_and_alpha() {
    let (dir, p) = fixture();
    let frame = render(&p, recipe("png", "", "none"));
    let img = dir.path().canonicalize().unwrap().join("still.png");
    image::RgbaImage::from_pixel(160, 96, image::Rgba([0, 0, 0, 0]))
        .save(&img)
        .unwrap();
    let gif = render(
        &img,
        Media {
            sequence: true,
            extra: vec![frame.clone()],
            fps: 4.,
            ..recipe("gif", "", "none")
        },
    );
    let ctx = JobContext {
        cancel: &AtomicBool::new(false),
        progress: &|_| {},
    };
    let info = probe(&gif, &ctx).unwrap();
    assert!(info.duration > 0.2, "{info:?}");
    let extracted = render(&gif, recipe("png", "", "none"));
    assert_eq!(
        image::open(extracted)
            .unwrap()
            .into_rgba8()
            .get_pixel(10, 10)[3],
        0
    );
    render(&gif, recipe("mp4", "mpeg4", "none"));
    render(
        &p,
        Media {
            logo: Some(frame),
            ..recipe("mp4", "mpeg4", "none")
        },
    );
}
#[test]
fn rejects_invalid_media_and_cleans_up() {
    let (dir, p) = fixture();
    let ctx = JobContext {
        cancel: &AtomicBool::new(false),
        progress: &|_| {},
    };
    let flag = AtomicBool::new(false);
    let mut cmd = runner::command(false);
    cmd.args([
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=640x360",
        "-f",
        "null",
        "-",
    ]);
    assert!(runner::run(
        cmd,
        &JobContext {
            cancel: &flag,
            progress: &|v| if v >= 3 {
                flag.store(true, Ordering::Release)
            }
        },
        1.,
        5
    )
    .is_err());
    assert!(flag.load(Ordering::Acquire));
    for edit in [
        recipe("mp4", "vp9", "aac"),
        recipe("webm", "vp9", "aac"),
        recipe("mp4", "-i", "none"),
        Media {
            target_mb: 0.00001,
            ..Default::default()
        },
        Media {
            pattern: "../escape".into(),
            ..Default::default()
        },
    ] {
        assert!(process(&task(&p, edit), &ctx).is_err());
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    fs::write(&p, b"bad input").unwrap();
    assert!(process(&task(&p, Media::default()), &ctx).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn playback_target_and_hardware_fallback() {
    use media_toolbox::media::preview;
    let (_dir, p) = fixture();
    let ctx = JobContext {
        cancel: &AtomicBool::new(false),
        progress: &|_| {},
    };
    assert!(preview::still(&p, 0.5, 128, &ctx)
        .unwrap()
        .starts_with("data:image/jpeg"));
    let peaks = preview::wave(&p, 0., 1., 0, &ctx).unwrap();
    assert!(peaks.len() <= 1600 && peaks.iter().any(|n| *n > 0));
    let (clip, _) = preview::clip(
        &p,
        0.,
        p.parent().unwrap(),
        Some(recipe("webm", "vp8", "opus")),
        0,
        &ctx,
    )
    .unwrap();
    assert_eq!(probe(clip.path(), &ctx).unwrap().video, "vp8");
    let mut m = recipe("mp4", "h264", "aac");
    m.target_mb = 0.5;
    let out = render(&p, m);
    let info = probe(&out, &ctx).unwrap();
    assert!(out.metadata().unwrap().len() <= 500000);
    assert!(matches!(info.video.as_str(), "h264" | "mpeg4"));
    if cfg!(target_os = "linux") {
        assert_eq!(info.video, "mpeg4");
    }
    assert!(process(&task(&p, recipe("webm", "copy", "copy")), &ctx).is_err());
}
