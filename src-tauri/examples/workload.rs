//! Release-only fixture driver. All data is confined to a fresh temporary directory.
use media_toolbox::{
    processing::{process, Algorithm, Format, JobContext, Operation, Options, Task},
    queue::Queue,
};
use std::{
    fs::{self, File},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

fn main() -> anyhow::Result<()> {
    let scenario = std::env::args().nth(1).unwrap();
    let n: u64 = std::env::args().nth(2).unwrap().parse()?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sample.png");
    let mut operation = Operation::Checksum {
        algorithm: Algorithm::Sha256,
    };
    match scenario.as_str() {
        "image" => {
            image::RgbImage::new(n as u32, (n * 9 / 16) as u32).save(&path)?;
            operation = Operation::Convert {
                format: Format::Jpg,
            };
        }
        "queue" => fs::write(&path, [42; 4096])?,
        "stream" | "cancel" => File::create(&path)?.set_len(n)?,
        _ => panic!("unknown workload"),
    }
    let task = Task {
        source: path.canonicalize()?,
        options: Options {
            operation,
            directory: None,
            overwrite: false,
            report: scenario == "cancel",
            suffix: String::new(),
        },
        protected: Arc::default(),
    };
    let cancel = AtomicBool::new(false);
    let context = JobContext {
        cancel: &cancel,
        progress: &|p| {
            if scenario == "cancel" && p >= 5 {
                cancel.store(true, Ordering::Release);
            }
        },
    };
    let mut queued = Vec::new();
    if scenario == "queue" {
        for i in 0..n {
            let mut input = task.clone();
            let name = dir.path().join(format!("{i}.bin"));
            fs::write(&name, [42; 4096])?;
            input.source = name.canonicalize()?;
            queued.push(input);
        }
    }
    let (send, receive) = mpsc::channel();
    let queue = Queue::new(move |job| {
        if job.status == "Completed" || job.status == "Failed" {
            send.send(job.status).unwrap();
        }
    });
    queue.configure(4)?;
    for cycle in 0..if scenario == "queue" { 5 } else { 1 } {
        let start = Instant::now();
        match scenario.as_str() {
            "queue" => {
                queue.enqueue(queued.clone())?;
                for _ in 0..n {
                    assert_eq!(receive.recv_timeout(Duration::from_secs(90))?, "Completed");
                }
            }
            "cancel" => {
                assert!(process(&task, &context).is_err() && cancel.load(Ordering::Acquire));
                assert_eq!(fs::read_dir(dir.path())?.count(), 1);
            }
            "image" => {
                let result = process(&task, &context)?;
                assert_eq!(image::image_dimensions(result.path.unwrap())?.0, n as u32);
            }
            "stream" => {
                // Independent hashlib SHA-256 vectors for the zero-filled fixtures.
                let expected = match n {
                    134_217_728 => {
                        "254bcc3fc4f27172636df4bf32de9f107f620d559b20d760197e452b97453917"
                    }
                    1_073_741_824 => {
                        "49bc20df15e412a64472421e13fe86ff1c5165e18b2afccf160d4dc19fe68a14"
                    }
                    10_737_418_241 => {
                        "49df21db7bd70fabc46377317f03569115fa235eef0f0138a8b2c7d8b53ee628"
                    }
                    _ => unreachable!("unknown streaming fixture"),
                };
                assert_eq!(process(&task, &context)?.value, expected);
            }
            _ => unreachable!(),
        }
        println!(
            "{}",
            serde_json::json!({"cycle":cycle,"ms":start.elapsed().as_secs_f64()*1000.0})
        );
        if scenario == "queue" {
            std::thread::sleep(Duration::from_millis(150));
        }
    }
    Ok(())
}
