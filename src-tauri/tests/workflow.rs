use media_toolbox::{
    processing::{process, JobContext, Task},
    queue::Queue,
    workflow::{review, Plan, Ticket},
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, mpsc},
    time::{Duration, Instant},
};

fn plan(steps: Value) -> Plan {
    serde_json::from_value(
        json!({"version":1,"pattern":"{name}-{n}","folders":true,"stop":false,"steps":steps}),
    )
    .unwrap()
}
fn build(root: &Path, paths: &[PathBuf], steps: Value) -> anyhow::Result<Vec<Task>> {
    Ticket::tasks(
        plan(steps),
        paths.iter().map(|p| (p.clone(), PathBuf::new())).collect(),
        Some(root.into()),
        root,
        "",
        None,
    )
}
fn run(t: &Task) -> PathBuf {
    process(
        t,
        &JobContext {
            progress: &|_| {},
            cancel: &AtomicBool::new(false),
        },
    )
    .unwrap()
    .path
    .unwrap()
}
fn root() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().canonicalize().unwrap();
    (t, p)
}
#[test]
fn grouped_roundtrip_fanout_and_filter() {
    let (_dir, p) = root();
    let a = p.join("flower.png");
    let b = p.join("second.png");
    let c = p.join("note.txt");
    image::RgbaImage::new(32, 16).save(&a).unwrap();
    fs::copy(&a, &b).unwrap();
    fs::write(&c, "original").unwrap();
    let zip=build(&p,&[a.clone(),b,c],json!([{"kind":"rename","pattern":"photo-{n}"},{"kind":"archive","format":"zip","level":4}])).unwrap();
    assert_eq!(zip.len(), 1);
    let path = run(&zip[0]);
    let images=build(&p,&[path],json!([{"kind":"extract","limit":64},{"kind":"filter","extensions":"png jpg"},{"kind":"image","edit":{"format":"webp","resize":{"width":16,"height":16,"mode":"fit","percent":100,"noUpscale":true}}},{"kind":"metadata","action":"clear"}])).unwrap();
    let out = run(&images[0]);
    let files: Vec<_> = walkdir::WalkDir::new(out)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .collect();
    assert_eq!(files.len(), 2);
    for f in files {
        assert_eq!(f.path().extension().unwrap(), "webp");
        assert_eq!(image::image_dimensions(f.path()).unwrap(), (16, 8));
    }
    assert_eq!(image::image_dimensions(a).unwrap(), (32, 16));
    assert!(fs::read_dir(&p)
        .unwrap()
        .flatten()
        .all(|e| !e.file_name().to_string_lossy().starts_with(".toolbox-")));
}
#[test]
fn reject_unsafe_or_incompatible_and_recheck_inputs() {
    let (_dir, p) = root();
    let input = p.join("readme.txt");
    fs::write(&input, "original").unwrap();
    let paths = std::slice::from_ref(&input);
    for steps in [
        json!([{"kind":"rename","pattern":"../out"}]),
        json!([{"kind":"image","edit":{}}]),
        json!([{"kind":"media","edit":{"extra":["/private"]},"merge":false,"watermark":false}]),
        json!([{"kind":"checksum","algorithm":"MD5"},{"kind":"pdf","mode":"merge","quality":80,"dpi":100,"ranges":"","lossy":false}]),
    ] {
        assert!(build(&p, paths, steps).is_err());
    }
    for invalid in [
        json!({"kind":"shell","cmd":"test"}),
        json!({"kind":"info","password":"x"}),
    ] {
        assert!(serde_json::from_value::<Plan>(
            json!({"version":1,"steps":[invalid],"pattern":"abc","folders":false,"stop":false})
        )
        .is_err())
    }
    let tasks = build(&p, paths, json!([{"kind":"rename","pattern":"copy"}])).unwrap();
    fs::write(&input, "other").unwrap();
    let ctx = JobContext {
        progress: &|_| {},
        cancel: &AtomicBool::new(false),
    };
    assert!(process(&tasks[0], &ctx).is_err());
    fs::remove_file(&input).unwrap();
    assert!(process(&tasks[0], &ctx).is_err());
}
#[test]
fn boundary_pause_reorder_cancel_and_retry_without_overwrite() {
    let (_dir, p) = root();
    let list: Vec<_> = (0..4)
        .map(|i| {
            let f = p.join(format!("doc{i}.txt"));
            fs::write(&f, "abc").unwrap();
            f
        })
        .collect();
    let steps = json!([{"kind":"checksum","algorithm":"SHA-256"}]);
    let (tx, rx) = mpsc::channel();
    let q = Queue::new(move |j| {
        if matches!(j.status, "Completed" | "Cancelled" | "Failed") {
            tx.send((j.id, j.status)).unwrap()
        }
    });
    q.pause(true);
    q.enqueue(build(&p, &list, steps.clone()).unwrap()).unwrap();
    q.reorder(4, 1).unwrap();
    q.cancel(2);
    assert_eq!(rx.recv().unwrap(), (2, "Cancelled"));
    assert!(rx.try_recv().is_err());
    fs::write(p.join("doc3-4.txt"), "keep").unwrap();
    q.pause(false);
    for id in [4, 1, 3] {
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(20)).unwrap(),
            (id, "Completed")
        )
    }
    assert_eq!(fs::read_to_string(p.join("doc3-4.txt")).unwrap(), "keep");
    q.enqueue(build(&p, &list[1..2], steps.clone()).unwrap())
        .unwrap();
    assert_eq!(rx.recv().unwrap(), (5, "Completed"));
    q.pause(true);
    q.enqueue(build(&p, &list, steps).unwrap()).unwrap();
    q.cancel_all();
    for _ in 0..4 {
        assert_eq!(rx.recv().unwrap().1, "Cancelled")
    }
}
#[test]
fn interrupted_only_reoffers_pending_and_requires_identity() {
    let env = "TOOLBOX_TEST_CRASH_DIR";
    if let Some(dir) = std::env::var_os(env) {
        let p = PathBuf::from(dir);
        let tasks = build(
            &p,
            &[p.join("a.txt"), p.join("b.txt")],
            json!([{"kind":"rename","pattern":"doc-{n}"}]),
        )
        .unwrap();
        assert!(review(&p).unwrap().is_empty());
        run(&tasks[0]);
        // Exit inside an actual staged operation, without Rust destructors.
        let _ = process(
            &tasks[1],
            &JobContext {
                cancel: &AtomicBool::new(false),
                progress: &|n| {
                    if n > 5 {
                        std::process::exit(17)
                    }
                },
            },
        );
        panic!("Crash point was missed")
    }
    let (_dir, p) = root();
    let config = p.clone();
    let b = p.join("b.txt");
    for path in [p.join("a.txt"), b.clone()] {
        fs::write(path, "test").unwrap()
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .env(env, &p)
        .args([
            "--exact",
            "interrupted_only_reoffers_pending_and_requires_identity",
        ])
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(17));
    let saved = p.join("doc-1-1.txt");
    let r = review(&config).unwrap().pop().unwrap();
    assert_eq!(r.paths, vec![b.clone()]);
    assert_eq!(r.skipped, 1);
    let resume = || {
        Ticket::tasks(
            r.plan.clone(),
            vec![(b.clone(), PathBuf::new())],
            Some(p.clone()),
            &config,
            "",
            Some(&r.id),
        )
    };
    fs::rename(&b, p.join("original")).unwrap();
    fs::write(&b, "test").unwrap();
    assert!(resume().is_err());
    fs::remove_file(&b).unwrap();
    fs::rename(p.join("original"), &b).unwrap();
    let remaining = resume().unwrap();
    assert_eq!(run(&remaining[0]).file_name().unwrap(), "doc-2-2.txt");
    assert!(saved.exists());
    assert!(!p.join(format!(".toolbox-{}-2", r.id)).exists());
}
#[test]
fn cancellation_removes_staged_outputs_and_disk_guard_rejects_insufficient_space() {
    let (_dir, p) = root();
    let f = p.join("large.bin");
    fs::write(&f, vec![1; 1024 * 1024]).unwrap();
    let t = build(
        &p,
        std::slice::from_ref(&f),
        json!([{"kind":"rename","pattern":"safe"}]),
    )
    .unwrap();
    let flag = AtomicBool::new(false);
    assert!(process(
        &t[0],
        &JobContext {
            cancel: &flag,
            progress: &|n| if n > 10 {
                flag.store(true, std::sync::atomic::Ordering::Release)
            }
        }
    )
    .is_err());
    assert!(fs::read_dir(&p)
        .unwrap()
        .flatten()
        .all(|e| e.file_name() == "large.bin" || e.file_name() == "pending-v1"));
    assert!(media_toolbox::media::runner::check_space(1024, 2048).is_err());
}
#[test]
#[ignore = "Full tier real-file workload"]
fn batch_scale() {
    for n in [100, 1000, 10000] {
        let (_dir, p) = root();
        let paths: Vec<_> = (0..n)
            .map(|i| {
                let path = p.join(format!("{i}.txt"));
                fs::write(&path, b"deterministic batch").unwrap();
                path
            })
            .collect();
        let started = Instant::now();
        let tasks=build(&p,&paths,json!([{"kind":"checksum","algorithm":"SHA-256"},{"kind":"rename","pattern":"digest-{n}"}])).unwrap();
        let (tx, rx) = mpsc::channel();
        let q = Queue::new(move |j| {
            if !matches!(j.status, "Queued" | "Running") {
                tx.send(j.status).unwrap()
            }
        });
        q.configure(3).unwrap();
        q.enqueue(tasks).unwrap();
        for _ in 0..n {
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(60)).unwrap(),
                "Completed"
            )
        }
        println!("BATCH {n} jobs in {:.3}s", started.elapsed().as_secs_f64());
    }
}

#[test]
fn panel_cancellation_leaves_main_jobs_intact() {
    let (_dir, p) = root();
    let inputs = [p.join("panel.txt"), p.join("main.txt")];
    let (tx, rx) = mpsc::channel();
    let q = Queue::new(move |j| {
        if matches!(j.status, "Completed" | "Cancelled" | "Failed") {
            tx.send((j.batch, j.status)).unwrap()
        }
    });
    q.pause(true);
    for (i, path) in inputs.iter().enumerate() {
        fs::write(path, "data").unwrap();
        let tasks = build(
            &p,
            std::slice::from_ref(path),
            json!([{"kind":"checksum","algorithm":"SHA-256"}]),
        )
        .unwrap();
        q.enqueue_batch(tasks, Some(i as u64 + 1)).unwrap();
    }
    q.cancel_batch(Some(1));
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)).unwrap(),
        (1, "Cancelled")
    );
    assert!(rx.try_recv().is_err());
    q.pause(false);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)).unwrap(),
        (2, "Completed")
    );
}
