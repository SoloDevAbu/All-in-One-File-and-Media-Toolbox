//! One short-lived worker at a time, including preview requests. Only the
//! desktop reads PDFs, authorizes inputs and publishes final output.
#[path = "../../document-worker/src/protocol.rs"]
mod protocol;
use crate::{
    files::validate,
    pdf,
    processing::{JobContext, Output, Processor, Task},
};
use anyhow::{ensure, Context, Result};
pub use protocol::{Edit, Window};
use protocol::{Preview, Request};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use tempfile::{NamedTempFile, TempDir};

fn office() -> Option<PathBuf> {
    #[cfg(windows)]
    let bin = PathBuf::from(r"C:\Program Files\LibreOffice\program\soffice.com");
    #[cfg(target_os = "macos")]
    let bin = PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice");
    #[cfg(target_os = "linux")]
    let bin = std::env::var_os("TOOLBOX_OFFICE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/bin/soffice"));
    (bin.is_absolute() && bin.is_file()).then_some(bin)
}
fn kind(path: &Path) -> String {
    match path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
        .to_lowercase()
        .as_str()
    {
        "htm" => "html".into(),
        "markdown" => "md".into(),
        ext => ext.into(),
    }
}
#[cfg(windows)]
mod job {
    use super::*;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::JobObjects::*,
    };
    pub struct Group(HANDLE);
    impl Drop for Group {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    pub fn attach(child: &Child) -> Result<Group> {
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            ensure!(!handle.is_null(), "Cannot create worker job");
            let group = Group(handle);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
            limits.JobMemoryLimit = 1536 * 1024 * 1024;
            ensure!(
                SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of_val(&limits) as u32
                ) != 0
                    && AssignProcessToJobObject(handle, child.as_raw_handle()) != 0,
                "Cannot isolate document worker"
            );
            Ok(group)
        }
    }
}
fn monitor(child: &mut Child, dir: &Path, ctx: &JobContext, preview: bool) -> Result<()> {
    #[cfg(windows)]
    let _job = job::attach(child)?;
    let start = Instant::now();
    let mut check = start;
    let timeout = Duration::from_secs(if preview { 90 } else { 300 });
    loop {
        ensure!(
            !ctx.cancel.load(std::sync::atomic::Ordering::Acquire),
            "Cancelled"
        );
        if let Some(status) = child.try_wait()? {
            ensure!(
                status.success(),
                "Document worker stopped unexpectedly. Check document size and integrity."
            );
            return Ok(());
        }
        ensure!(start.elapsed() < timeout, "Document conversion timed out");
        if check.elapsed() >= Duration::from_millis(350) {
            let mut total = 0;
            for file in walkdir::WalkDir::new(dir).into_iter().flatten() {
                total += file.metadata().map_or(0, |m| m.len());
                ensure!(
                    total <= 1024 * 1024 * 1024,
                    "Document scratch space exceeded 1 GiB"
                );
            }
            check = Instant::now();
        }
        thread::sleep(Duration::from_millis(if start.elapsed().as_millis() < 80 {
            4
        } else {
            35
        }));
    }
}
fn worker(dir: &Path, req: Request, ctx: &JobContext) -> Result<Preview> {
    fs::write(dir.join("request.json"), serde_json::to_vec(&req)?)?;
    let bin = crate::media::runner::runtime()
        .join(format!("toolbox-documents{}", std::env::consts::EXE_SUFFIX));
    let mut cmd = Command::new(bin);
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .spawn()
        .context("Missing or invalid bundled document worker")?;
    if let Err(error) = monitor(&mut child, dir, ctx, req.window.is_some()) {
        #[cfg(unix)]
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let mut answer: Value =
        serde_json::from_reader(fs::File::open(dir.join("response.json"))?.take(4 * 1024 * 1024))?;
    if let Some(error) = answer["error"].as_str() {
        anyhow::bail!("{error}")
    }
    Ok(serde_json::from_value(answer["preview"].take())?)
}
pub(crate) fn verify_package(path: &Path, kind: &str, ctx: &JobContext) -> Result<()> {
    let dir = tempfile::tempdir()?;
    worker(
        dir.path(),
        Request {
            source: path.to_owned(),
            kind: kind.into(),
            edit: Edit::default(),
            office: None,
            window: None,
            verify_package: true,
        },
        ctx,
    )?;
    Ok(())
}
fn run(
    path: &Path,
    mut edit: Edit,
    window: Option<Window>,
    ctx: &JobContext,
    dir: &Path,
) -> Result<Preview> {
    static SLOT: Mutex<()> = Mutex::new(());
    edit.validate()?;
    let _guard = loop {
        ctx.step(2)?;
        if let Ok(guard) = SLOT.try_lock() {
            break guard;
        }
        thread::sleep(Duration::from_millis(40));
    };
    validate(path, false)?;
    ensure!(
        path.metadata()?.len() <= 256 * 1024 * 1024,
        "Document exceeds 256 MiB"
    );
    let kind = kind(path);
    let mut source = path.to_owned();
    let mut pages = None;
    if kind == "pdf" {
        let (data, count) = pdf::editable_text(path, &edit.ranges, ctx)?;
        if data.trim().is_empty() {
            ensure!(window.is_some(), "No searchable text. Scans require OCR.");
            return Ok(Preview {
                pages: Some(count),
                scanned: true,
                ..Default::default()
            });
        }
        pages = Some(count);
        source = dir.join("selection.txt");
        fs::write(&source, data)?;
        edit.encoding = "utf-8".into();
    }
    ctx.step(if pages.is_some() { 44 } else { 10 })?;
    let mut info = worker(
        dir,
        Request {
            verify_package: false,
            source,
            edit,
            window,
            kind,
            office: office(),
        },
        ctx,
    )?;
    info.pages = pages.or(info.pages);
    ctx.step(80)?;
    Ok(info)
}
pub fn view(path: Option<&Path>, edit: Edit, window: Window, ctx: &JobContext) -> Result<Value> {
    let office = office().is_some();
    let Some(path) = path else {
        return Ok(json!({"office":office}));
    };
    let formats = protocol::formats(&kind(path), office);
    let dir = tempfile::tempdir()?;
    let preview = run(path, edit, Some(window), ctx, &dir.path().canonicalize()?)?;
    Ok(json!({"office":office,"formats":formats,"preview":preview}))
}
fn outputs(path: &Path, edit: &Edit, ctx: &JobContext) -> Result<(TempDir, Vec<PathBuf>)> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    run(path, edit.clone(), None, ctx, &root)?;
    let out = root.join("out");
    validate(&out, true)?;
    let mut files = Vec::new();
    for entry in fs::read_dir(out)? {
        let file = entry?.path();
        validate(&file, false)?;
        let ext = kind(&file);
        ensure!(
            file.metadata()?.len() > 0
                && match edit.format.as_str() {
                    "tables" => ext == "csv",
                    "images" => matches!(
                        ext.as_str(),
                        "jpeg" | "jpg" | "png" | "gif" | "tif" | "tiff" | "bmp" | "webp"
                    ),
                    "png" | "jpg" => ext == "pdf",
                    other => ext == other,
                },
            "Unexpected conversion output"
        );
        if ext == "pdf" {
            pdf::inspect(&file, "")?;
        }
        files.push(file);
    }
    files.sort();
    ensure!(!files.is_empty(), "Nothing to export");
    Ok((dir, files))
}
impl Edit {
    pub fn multiple(&self) -> bool {
        matches!(self.format.as_str(), "png" | "jpg" | "images") || self.sheets.len() != 1
    }
}
impl Processor for Edit {
    fn extension(&self) -> Option<&'static str> {
        if self.format == "tables" {
            return Some("csv");
        }
        [
            "txt", "md", "json", "docx", "html", "xlsx", "ods", "csv", "tsv", "pdf",
        ]
        .into_iter()
        .find(|&s| s == self.format)
    }
    fn run(
        &self,
        path: &Path,
        ctx: &JobContext,
        stage: Option<&mut NamedTempFile>,
    ) -> Result<String> {
        let (_dir, files) = outputs(path, self, ctx)?;
        ensure!(files.len() == 1, "Choose one worksheet");
        std::io::copy(
            &mut fs::File::open(&files[0])?,
            stage.context("Missing document output")?,
        )?;
        Ok(format!(
            "{} exported",
            self.extension().unwrap_or_default().to_uppercase()
        ))
    }
}
pub fn multiple(task: &Task, edit: &Edit, ctx: &JobContext) -> Result<Output> {
    let (dir, files) = outputs(&task.source, edit, ctx)?;
    if matches!(edit.format.as_str(), "png" | "jpg") {
        let mut raster = task.clone();
        if raster.options.directory.is_none() {
            raster.options.directory = task.source.parent().map(Path::to_path_buf);
        }
        raster.source = dir
            .path()
            .canonicalize()?
            .join("out")
            .join(task.source.file_name().context("Invalid input")?)
            .with_extension("pdf");
        if files[0] != raster.source {
            fs::rename(&files[0], &raster.source)?;
        }
        let mut result = pdf::multiple(
            &raster,
            &pdf::Edit {
                mode: "raster".into(),
                dpi: edit.dpi,
                format: edit.format.clone(),
                ..Default::default()
            },
            &JobContext {
                cancel: ctx.cancel,
                progress: &|p| (ctx.progress)(80 + p / 5),
            },
        )?;
        result.input_bytes = task.source.metadata()?.len();
        return Ok(result);
    }
    let mut batch = pdf::Batch::new(task)?;
    for (i, path) in files.iter().enumerate() {
        ctx.step(80 + (18 * i / files.len()) as u8)?;
        batch.add(&kind(path), |out| {
            fs::copy(path, out)?;
            Ok(())
        })?;
    }
    batch.finish(task, ctx)
}
pub fn self_check() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().canonicalize()?.join("test.txt");
    fs::write(&input, "Document check বাংলা")?;
    let ctx = JobContext {
        cancel: &false.into(),
        progress: &|_| {},
    };
    let (_temp, files) = outputs(
        &input,
        &Edit {
            format: "docx".into(),
            ..Default::default()
        },
        &ctx,
    )?;
    let result = view(Some(&files[0]), Edit::default(), Window::default(), &ctx)?;
    ensure!(
        result["preview"]["words"] == 3,
        "Invalid bundled document runtime"
    );
    Ok(())
}
