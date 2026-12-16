use image::{ImageFormat, RgbaImage};
use media_toolbox::{
    files,
    processing::{process, Algorithm, Format, JobContext, Operation, Options, Output, Task},
    queue::Queue,
};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

fn task(path: &Path, operation: Operation) -> Task {
    Task {
        source: path.canonicalize().unwrap(),
        options: Options {
            operation,
            directory: None,
            suffix: String::new(),
            overwrite: false,
            report: false,
        },
        protected: Arc::new(vec![]),
    }
}
fn run(task: &Task) -> anyhow::Result<Output> {
    process(
        task,
        &JobContext {
            cancel: &AtomicBool::new(false),
            progress: &|_| {},
        },
    )
}

#[test]
fn known_digests_and_report() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("test.txt");
    fs::write(&path, b"abc").unwrap();
    for (algorithm, expected) in [
        (Algorithm::Md5, "900150983cd24fb0d6963f7d28e17f72"),
        (Algorithm::Sha1, "a9993e364706816aba3e25717850c26c9cd0d89d"),
        (
            Algorithm::Sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
    ] {
        let mut task = task(&path, Operation::Checksum { algorithm });
        task.options.report = true;
        let output = run(&task).unwrap();
        assert_eq!(output.value, expected);
        assert_eq!(
            fs::read_to_string(output.path.unwrap()).unwrap().trim(),
            expected
        );
    }
}
#[test]
fn info_and_previews_use_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("image.txt");
    RgbaImage::new(4, 3)
        .save_with_format(&path, ImageFormat::Png)
        .unwrap();
    let mut t = task(&path, Operation::Info);
    t.options.report = true;
    let out = run(&t).unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.path.unwrap()).unwrap()).unwrap();
    assert_eq!(json["format"], "PNG");
    assert_eq!(json["dimensions"], serde_json::json!([4, 3]));
    assert!(files::thumbnail(&t.source)
        .unwrap()
        .starts_with("data:image/png;base64,"));
}

#[test]
fn formats_round_trip_and_original_survives() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("photo.png");
    RgbaImage::new(5, 8).save(&path).unwrap();
    let original = fs::read(&path).unwrap();
    let mut current = path.clone();
    for (format, expected) in [
        (Format::Png, ImageFormat::Png),
        (Format::Webp, ImageFormat::WebP),
        (Format::Jpg, ImageFormat::Jpeg),
        (Format::Png, ImageFormat::Png),
    ] {
        let mut t = task(&current, Operation::Convert { format });
        t.options.overwrite = true;
        t.protected = Arc::new(vec![path.canonicalize().unwrap()]);
        current = run(&t).unwrap().path.unwrap();
        assert_eq!(
            image::guess_format(&fs::read(&current).unwrap()).unwrap(),
            expected
        );
        assert_eq!(image::image_dimensions(&current).unwrap(), (5, 8));
        if expected == ImageFormat::Jpeg {
            assert!(image::open(&current).unwrap().to_rgb8().get_pixel(0, 0)[0] > 250)
        }
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}

#[test]
fn invalid_files_and_cancellation_leave_no_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.png");
    fs::write(&path, b"\x89PNG\r\n\x1a\ninvalid").unwrap();
    let mut t = task(
        &path,
        Operation::Convert {
            format: Format::Jpg,
        },
    );
    assert!(run(&t).is_err());
    fs::write(&path, b"plain text").unwrap();
    assert!(run(&t).is_err());
    fs::File::create(&path)
        .unwrap()
        .set_len(65 * 1024 * 1024)
        .unwrap();
    assert!(run(&t).is_err());
    RgbaImage::new(10, 10).save(&path).unwrap();
    let cancel = AtomicBool::new(false);
    let result = process(
        &t,
        &JobContext {
            cancel: &cancel,
            progress: &|n| {
                if n == 55 {
                    cancel.store(true, Ordering::Release)
                }
            },
        },
    );
    assert!(result.is_err());
    t.options.suffix = "../outside".into();
    assert!(run(&t).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn simultaneous_writers_reserve_distinct_names() {
    let dir = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let path = dir.path().join("abc");
    fs::write(&path, b"content").unwrap();
    let mut t = task(&path, Operation::Info);
    t.options.report = true;
    t.options.directory = Some(dest.path().canonicalize().unwrap());
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| run(&t).unwrap());
        }
    });
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 8);
    t.options.overwrite = true;
    run(&t).unwrap();
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 8);
}

#[test]
fn queue_limits_progress_cancel_and_retry() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("input");
    fs::write(&file, vec![1; 1024 * 1024]).unwrap();
    let task = task(
        &file,
        Operation::Checksum {
            algorithm: Algorithm::Sha256,
        },
    );
    let (tx, rx) = mpsc::channel();
    let gate = Arc::new(std::sync::Barrier::new(2));
    let barrier = gate.clone();
    let queue = Queue::new(move |job| {
        tx.send(job.clone()).unwrap();
        if job.id == 1 && job.progress == 1 {
            barrier.wait();
        }
    });
    assert!(queue.configure(0).is_err());
    queue.configure(1).unwrap();
    queue.enqueue(vec![task.clone(), task.clone()]).unwrap();
    while rx.recv_timeout(Duration::from_secs(10)).unwrap().progress != 1 {}
    queue.cancel(2);
    queue.cancel(1);
    gate.wait();
    queue.enqueue(vec![task]).unwrap();
    let mut cancelled = vec![];
    let mut progress = 0;
    loop {
        let job = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        if job.status == "Cancelled" {
            cancelled.push(job.id)
        }
        if job.id == 3 {
            assert!(job.progress >= progress);
            progress = job.progress;
            if job.status == "Completed" {
                break;
            }
        }
    }
    cancelled.sort();
    assert_eq!(cancelled, [1, 2]);
    assert_eq!(progress, 100);
}
