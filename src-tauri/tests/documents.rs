use media_toolbox::{
    documents::{self, Edit, Window},
    pdf,
    processing::{process, JobContext, Operation, Options, Task},
};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
fn task(path: &Path, format: &str) -> Task {
    Task {
        source: path.to_owned(),
        protected: Arc::new(vec![path.to_owned()]),
        options: Options {
            operation: Operation::Document {
                edit: Box::new(Edit {
                    format: format.into(),
                    ..Default::default()
                }),
            },
            suffix: "-export".into(),
            report: false,
            overwrite: false,
            directory: None,
        },
    }
}
fn context() -> JobContext<'static> {
    static CANCEL: AtomicBool = AtomicBool::new(false);
    JobContext {
        cancel: &CANCEL,
        progress: &|_| {},
    }
}
#[test]
fn editable_roundtrip_and_publication() {
    documents::self_check().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("Bengali.txt");
    fs::write(&path, "বাংলা & हिंदी\nSecond paragraph").unwrap();
    let job = task(&path, "docx");
    let first = process(&job, &context()).unwrap().path.unwrap();
    let second = process(&job, &context()).unwrap().path.unwrap();
    assert_ne!(first, second);
    let result = process(&task(&first, "txt"), &context()).unwrap();
    assert_eq!(
        fs::read_to_string(result.path.unwrap()).unwrap().trim(),
        fs::read_to_string(path).unwrap()
    );
}
#[test]
fn searchable_pdf_page_selection() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("brief.pdf");
    pdf::fixture(&path, 3).unwrap();
    let mut job = task(&path, "docx");
    if let Operation::Document { edit } = &mut job.options.operation {
        edit.ranges = "2".into();
    }
    let result = process(&job, &context()).unwrap();
    let preview = documents::view(
        result.path.as_deref(),
        Edit::default(),
        Window::default(),
        &context(),
    )
    .unwrap();
    let text = preview["preview"]["rows"].to_string();
    assert!(text.contains("Form") && text.contains("color"), "{text}");
}
#[test]
fn streaming_preview_and_abort() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("sales.csv");
    fs::write(
        &path,
        format!("Name,City\n{}", "Rose,Dhaka\n".repeat(100000)),
    )
    .unwrap();
    let preview = documents::view(
        Some(&path),
        Edit::default(),
        Window {
            query: "dhaka".into(),
            ..Default::default()
        },
        &context(),
    )
    .unwrap();
    assert_eq!(preview["preview"]["rows"].as_array().unwrap().len(), 80);
    assert_eq!(preview["preview"]["more"], true);
    let cancel = AtomicBool::new(false);
    let job = task(&path, "xlsx");
    let ctx = JobContext {
        cancel: &cancel,
        progress: &|p| {
            if p == 10 {
                cancel.store(true, Ordering::Release)
            }
        },
    };
    assert!(process(&job, &ctx)
        .unwrap_err()
        .to_string()
        .contains("Cancelled"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    let mut bad = job;
    bad.options.overwrite = true;
    assert!(process(&bad, &context()).is_err());
}
#[test]
fn rejects_unreadable_and_unknown() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["broken.docx", "bad.xlsx", "payload.exe", "broken.odt"] {
        let path = dir.path().canonicalize().unwrap().join(name);
        fs::write(&path, b"not an Office document").unwrap();
        assert!(
            documents::view(Some(&path), Edit::default(), Window::default(), &context()).is_err()
        );
    }
}
#[test]
fn installed_layout_component() {
    if !documents::view(None, Edit::default(), Window::default(), &context()).unwrap()["office"]
        .as_bool()
        .unwrap()
    {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join("Slides.odp");
    fs::copy(
        concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-slides.odp"),
        &file,
    )
    .unwrap();
    for format in ["jpg", "png"] {
        let result = process(&task(&file, format), &context()).unwrap();
        let dest = result.path.unwrap();
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 4);
        assert!(
            image::open(dest.join(format!("00001.{format}")))
                .unwrap()
                .width()
                > 200
        );
    }
}
