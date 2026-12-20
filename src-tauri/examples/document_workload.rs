//! Exercise the actual adapter, private process, validation and publication.
use anyhow::{ensure, Result};
use media_toolbox::{
    documents::{self, Edit, Window},
    processing::{process, JobContext, Operation, Options, Task},
};
use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let case = args.next().unwrap();
    let root = PathBuf::from(args.next().unwrap()).canonicalize()?;
    let file = fs::read_dir(&root)?.next().unwrap()?.path();
    let (format, loops) = match case.as_str() {
        "100" | "1000" => ("docx", case.parse::<usize>()?),
        "repeat" => ("docx", 40),
        "cancel" => ("xlsx", 1),
        "layout" | "sheet-layout" => ("pdf", 1),
        _ if case.starts_with("rows") => ("tsv", 1),
        _ => ("txt", 1),
    };
    let cancel = AtomicBool::new(false);
    let ctx = JobContext {
        cancel: &cancel,
        progress: &|_| {},
    };
    let edit = Edit {
        format: format.into(),
        ..Default::default()
    };
    let start = Instant::now();
    let data = documents::view(Some(&file), edit.clone(), Window::default(), &ctx)?;
    let preview_ms = start.elapsed().as_secs_f64() * 1000.;
    ensure!(
        !data["preview"]["rows"].as_array().unwrap().is_empty(),
        "Empty preview"
    );
    let job = Task {
        source: file.clone(),
        protected: Arc::default(),
        options: Options {
            operation: Operation::Document {
                edit: Box::new(edit),
            },
            suffix: "-out".into(),
            report: false,
            overwrite: false,
            directory: None,
        },
    };
    let mut bytes = 0;
    let start = Instant::now();
    if case == "cancel" {
        std::thread::scope(|scope| -> Result<()> {
            scope.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(25));
                cancel.store(true, Ordering::Release);
            });
            ensure!(
                process(&job, &ctx)
                    .unwrap_err()
                    .to_string()
                    .contains("Cancelled"),
                "Failed to stop worker"
            );
            Ok(())
        })?;
    } else {
        for _ in 0..loops {
            let result = process(&job, &ctx)?;
            let path = result.path.unwrap();
            bytes += result.output_bytes;
            match format {
                "txt" => {
                    let text = fs::read_to_string(&path)?;
                    let n = case
                        .trim_start_matches(char::is_alphabetic)
                        .parse::<usize>()?;
                    ensure!(
                        text.matches("Marker ").count() == n && text.contains("বাংলা"),
                        "Text fidelity failure"
                    );
                }
                "tsv" => {
                    let n = case[4..].parse::<usize>()?;
                    ensure!(
                        BufReader::new(fs::File::open(&path)?).lines().count() == n,
                        "Lost rows"
                    );
                }
                "docx" => ensure!(result.output_bytes > 400, "Empty output"),
                _ => ensure!(result.output_bytes > 0, "Empty PDF"),
            }
            fs::remove_file(path)?;
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    ensure!(fs::read_dir(&root)?.count() == 1, "Temporary files remain");
    println!(
        "{}",
        json!({"seconds":seconds,"documents":loops,"preview_ms":preview_ms,"input_bytes":file.metadata()?.len(),"output_bytes":bytes,"documents_per_sec":loops as f64/seconds})
    );
    Ok(())
}
