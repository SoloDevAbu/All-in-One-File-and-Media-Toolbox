#![cfg_attr(
    all(not(debug_assertions), not(feature = "native-smoke")),
    windows_subsystem = "windows"
)]
use media_toolbox::{
    files::{self, MAX_BATCH},
    imaging::{PreviewCache, Recipe},
    processing::{JobContext, Operation, Options, Task},
    queue::Queue,
};
use rfd::AsyncFileDialog;
mod assets;
mod automation;
mod desktop;
mod discovery;
mod file_views;
mod notices;
mod pdf_bridge;
mod updates;
mod upgrades;
mod vision_bridge;
use discovery::{Discovery, Selection};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};
use updates::Updates;

struct Workspace {
    vision_proxy: Mutex<media_toolbox::vision::Proxy>,
    vision_cancel: Mutex<Arc<AtomicBool>>,
    clips: Mutex<HashMap<PathBuf, tempfile::NamedTempFile>>,
    proxy: Mutex<PreviewCache>,
    media_clip: Mutex<Option<tempfile::NamedTempFile>>,
    media_dir: Mutex<Option<tempfile::TempDir>>,
    preview_cancel: Mutex<Arc<AtomicBool>>,
    document_cancel: Mutex<Arc<AtomicBool>>,
    inputs: Mutex<HashMap<PathBuf, PathBuf>>,
    discovery: Mutex<Discovery>,
    updates: Arc<Mutex<Updates>>,
    directory: Mutex<Option<PathBuf>>,
    config: PathBuf,
    queue: Arc<Queue>,
    #[cfg(feature = "native-smoke")]
    fixture: tempfile::TempDir,
}

#[tauri::command]
async fn document_view(
    app: AppHandle,
    path: Option<PathBuf>,
    edit: media_toolbox::documents::Edit,
    window: media_toolbox::documents::Window,
) -> Result<serde_json::Value, String> {
    let state = app.state::<Workspace>();
    if path
        .as_ref()
        .is_some_and(|p| !state.inputs.lock().unwrap().contains_key(p))
    {
        return Err("Select a document first".into());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    std::mem::replace(&mut *state.document_cancel.lock().unwrap(), cancel.clone())
        .store(true, Ordering::Release);
    tauri::async_runtime::spawn_blocking(move || {
        media_toolbox::documents::view(
            path.as_deref(),
            edit,
            window,
            &JobContext {
                cancel: &cancel,
                progress: &|_| {},
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}
#[tauri::command]
async fn choose_inputs(
    app: AppHandle,
    folder: bool,
    recursive: Option<bool>,
) -> Result<bool, String> {
    if folder {
        let Some(dir) = AsyncFileDialog::new().pick_folder().await else {
            return Ok(false);
        };
        let path = dir.path().to_owned();
        tauri::async_runtime::spawn_blocking(move || {
            app.state::<Workspace>()
                .discovery
                .lock()
                .unwrap()
                .folder(path, recursive.unwrap_or(false))
        })
        .await
        .map_err(|e| e.to_string())??;
    } else {
        #[cfg(not(feature = "native-smoke"))]
        let files = AsyncFileDialog::new()
            .pick_files()
            .await
            .unwrap_or_default()
            .iter()
            .map(|f| f.path().to_owned())
            .collect::<Vec<_>>();
        #[cfg(feature = "native-smoke")]
        let files = if let Some(root) = std::env::var_os("TOOLBOX_BENCH") {
            app.state::<Workspace>()
                .discovery
                .lock()
                .unwrap()
                .folder(root.into(), false)?;
            return Ok(true);
        } else {
            vec![app.state::<Workspace>().fixture.path().join("sample.png")]
        };
        if files.is_empty() {
            return Ok(false);
        }
        app.state::<Workspace>()
            .discovery
            .lock()
            .unwrap()
            .files(files)?;
    }
    Ok(true)
}

#[tauri::command]
async fn read_inputs(app: AppHandle) -> Result<Selection, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Workspace>();
        let result = state.discovery.lock().unwrap().read(&state.inputs);
        result
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn release_inputs(app: AppHandle, path: Option<PathBuf>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Workspace>();
        let mut clips = state.clips.lock().unwrap();
        if let Some(p) = path.as_ref() {
            clips.remove(p);
        } else {
            clips.clear();
        }
        let mut discovery = state.discovery.lock().unwrap();
        let mut inputs = state.inputs.lock().unwrap();
        if let Some(path) = path {
            inputs.remove(&path);
        } else {
            *discovery = Discovery::default();
            *inputs = HashMap::new();
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn read_jobs(state: State<Workspace>) -> updates::Page {
    state.updates.lock().unwrap().drain()
}

static PREVIEW: Mutex<()> = Mutex::new(());

#[tauri::command]
async fn stop_preview(app: AppHandle, clear: bool) {
    let state = app.state::<Workspace>();
    state
        .preview_cancel
        .lock()
        .unwrap()
        .store(true, Ordering::Release);
    if clear {
        state.media_clip.lock().unwrap().take();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            *app.state::<Workspace>()
                .proxy
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = PreviewCache::default();
        })
        .await;
    }
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum View {
    Metadata,
    Still {
        at: f64,
        size: u32,
    },
    Wave {
        at: f64,
        length: f64,
        track: usize,
    },
    Clip {
        at: f64,
        track: usize,
        edit: Option<Box<media_toolbox::media::Media>>,
    },
}

#[tauri::command]
async fn media_view(
    app: AppHandle,
    path: PathBuf,
    request: View,
) -> Result<serde_json::Value, String> {
    use media_toolbox::media::{self, preview};
    use serde_json::json;
    let state = app.state::<Workspace>();
    {
        let inputs = state.inputs.lock().unwrap();
        if !inputs.contains_key(&path) {
            return Err("Select the media file first".into());
        }
        if let View::Clip {
            edit: Some(edit), ..
        } = &request
        {
            if edit.sources().any(|p| !inputs.contains_key(p)) {
                return Err("Select the watermark first".into());
            }
        }
    }
    let cancel = state.preview_cancel.lock().unwrap().clone();
    let token = if cancel.load(Ordering::Acquire) {
        let mut lock = state.preview_cancel.lock().unwrap();
        if lock.load(Ordering::Acquire) {
            *lock = Arc::new(AtomicBool::new(false));
        }
        lock.clone()
    } else {
        cancel
    };
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<_> {
        let _guard = PREVIEW.lock().unwrap_or_else(|p| p.into_inner());
        let ctx = JobContext {
            cancel: &token,
            progress: &|_| {},
        };
        let state = app.state::<Workspace>();
        Ok(match request {
            View::Metadata => json!(media::probe(&path, &ctx)?),
            View::Wave { at, length, track } => {
                json!(preview::wave(&path, at, length, track, &ctx)?)
            }
            View::Still { at, size } => json!(preview::still(&path, at, size, &ctx)?),
            View::Clip { at, track, edit } => {
                // A user who only inspects or edits files needs no preview directory
                // or asset grant. The preview mutex serializes first use.
                let directory = {
                    let mut slot = state.media_dir.lock().unwrap();
                    if slot.is_none() {
                        let dir = tempfile::Builder::new()
                            .prefix("toolbox-preview-")
                            .tempdir()?;
                        app.asset_protocol_scope()
                            .allow_directory(dir.path().canonicalize()?, false)?;
                        *slot = Some(dir);
                    }
                    slot.as_ref().unwrap().path().canonicalize()?
                };
                let (file, label) =
                    preview::clip(&path, at, &directory, edit.map(|b| *b), track, &ctx)?;
                anyhow::ensure!(!token.load(Ordering::Acquire), "Cancelled");
                let data = json!({"path":file.path(),"label":label});
                *state.media_clip.lock().unwrap() = Some(file);
                data
            }
        })
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn image_preview(
    app: AppHandle,
    path: PathBuf,
    edit: Recipe,
    measure: bool,
) -> Result<serde_json::Value, String> {
    let state = app.state::<Workspace>();
    if !state.inputs.lock().unwrap().contains_key(&path) {
        return Err("Select this image first".into());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut current = state.preview_cancel.lock().unwrap();
        current.store(true, Ordering::Release);
        *current = cancel.clone();
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
        let ctx = JobContext {
            cancel: &cancel,
            progress: &|_| {},
        };
        if measure {
            edit.render(&path, &ctx)
                .map(|(bytes, summary)| serde_json::json!({"bytes":bytes.len(),"summary":summary}))
        } else {
            let state = app.state::<Workspace>();
            let mut cache = state.proxy.lock().unwrap_or_else(|e| e.into_inner());
            cache
                .preview(&path, &edit, &ctx)
                .map(|view| serde_json::json!(view))
        }
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn preview(app: AppHandle, path: PathBuf) -> Result<String, String> {
    if !app
        .state::<Workspace>()
        .inputs
        .lock()
        .unwrap()
        .contains_key(&path)
    {
        return Err("Select this file first".into());
    }
    // Serialize preview decodes independently of the processing pool.

    tauri::async_runtime::spawn_blocking(move || {
        let _guard = PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
        files::thumbnail(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn output_directory(state: State<Workspace>) -> Option<PathBuf> {
    state.directory.lock().unwrap().clone()
}

#[tauri::command]
async fn choose_output(
    state: State<'_, Workspace>,
    reset: bool,
) -> Result<Option<PathBuf>, String> {
    let dir = if reset {
        None
    } else {
        let Some(dir) = AsyncFileDialog::new().pick_folder().await else {
            return Ok(output_directory(state));
        };
        Some(files::selected(dir.path(), true).map_err(|e| e.to_string())?)
    };
    let mut current = state.directory.lock().unwrap();
    fs::create_dir_all(state.config.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(state.config.parent().unwrap())
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut temp, &dir).map_err(|e| e.to_string())?;
    temp.persist(&state.config).map_err(|e| e.to_string())?;
    *current = dir.clone();
    Ok(dir)
}

// WebView2 can trim its own caches when idle. Leave older runtimes alone.
#[tauri::command]
fn memory_hint(window: tauri::WebviewWindow, idle: bool) {
    #[cfg(windows)]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows_core::Interface;
        // SAFETY: with_webview runs on the owning UI thread. The controller and
        // checked COM interface stay inside the callback and outlive both calls.
        let _ = window.with_webview(move |view| unsafe {
            if let Ok(webview) = view
                .controller()
                .CoreWebView2()
                .and_then(|v| v.cast::<ICoreWebView2_19>())
            {
                let level = if idle {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                };
                let _ = webview.SetMemoryUsageTargetLevel(level);
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (window, idle);
}

#[tauri::command]
fn configure(state: State<Workspace>, limit: usize) -> Result<Option<PathBuf>, String> {
    state.queue.configure(limit).map_err(|e| e.to_string())?;
    Ok(output_directory(state))
}
#[tauri::command]
fn cancel(state: State<Workspace>, id: u64) {
    state.queue.cancel(id)
}

#[tauri::command]
async fn submit(
    state: State<'_, Workspace>,
    mut paths: Vec<PathBuf>,
    mut options: Options,
    retry_id: Option<u64>,
    batch: Option<u64>,
) -> Result<(), String> {
    if paths.is_empty() || paths.len() > MAX_BATCH {
        return Err("Choose between 1 and 16,384 files".into());
    }
    if options.directory.is_some() && options.directory != *state.directory.lock().unwrap() {
        return Err("Select the output folder again".into());
    }
    if paths.len() > 1 && options.overwrite {
        return Err("Batch jobs always preserve existing files".into());
    }
    if options.directory.is_none() && {
        let clips = state.clips.lock().unwrap();
        paths.iter().any(|p| clips.contains_key(p))
    } {
        return Err("Choose an output folder for clipboard images".into());
    }
    if let Operation::Vision { edit } = &mut options.operation {
        state.allow_vision(edit, &paths)?;
    }
    options.validate().map_err(|e| e.to_string())?;
    let inputs = state.inputs.lock().unwrap();
    if let Operation::Pdf { edit } = &options.operation {
        if edit.sources().any(|p| !inputs.contains_key(p))
            || (paths.len() > 1 && (!edit.extra.is_empty() || !edit.pages.is_empty()))
        {
            return Err("Reselect the PDF sources and watermark".into());
        }
    }
    if let Operation::Media { edit } = &options.operation {
        if edit.sources().any(|p| !inputs.contains_key(p))
            || (!edit.extra.is_empty() && paths.len() != 1)
        {
            return Err("Reselect all merge inputs and watermarks".into());
        }
    }
    let updates = state.updates.lock().unwrap();
    let retry = paths.len() == 1
        && !options.overwrite
        && retry_id.is_some_and(|id| updates.can_retry(id, &paths[0]));
    if !retry && paths.iter().any(|p| !inputs.contains_key(p)) {
        return Err("Reselect the input files".into());
    }
    if updates.len() > MAX_BATCH {
        return Err("Wait for the queue to catch up before submitting more files".into());
    }
    let placement = retry_id
        .filter(|_| retry)
        .and_then(|id| updates.placement(id));
    drop(updates);
    // Only a single overwrite may retain the full protected selection.
    if options.overwrite && state.queue.busy() {
        return Err("Wait for the current jobs before submitting an overwrite".into());
    }
    let protected: Arc<Vec<PathBuf>> = if options.overwrite {
        Arc::new(inputs.keys().cloned().collect())
    } else {
        Arc::default()
    };
    if let Operation::Archive { edit } = &mut options.operation {
        if edit.action == "create" {
            for p in &paths {
                edit.members.push((
                    p.clone(),
                    inputs.get(p).ok_or("Reselect archive inputs")?.clone(),
                ));
            }
            paths.truncate(1);
        } else if paths.len() != 1 {
            return Err("Open one archive at a time".into());
        }
    }
    let tasks = paths
        .into_iter()
        .enumerate()
        .map(|(i, source)| {
            let mut options = options.clone();
            if let Operation::Image { edit } = &mut options.operation {
                (edit.relative, edit.index) = placement
                    .clone()
                    .unwrap_or_else(|| (inputs.get(&source).cloned().unwrap_or_default(), i + 1));
            }
            if let Operation::Media { edit } = &mut options.operation {
                edit.index = placement.as_ref().map_or(i + 1, |(_, n)| *n);
            }
            Task {
                source,
                options,
                protected: protected.clone(),
            }
        })
        .collect();
    state
        .queue
        .enqueue_batch(tasks, batch)
        .map_err(|e| e.to_string())
}

#[cfg(feature = "native-smoke")]
#[tauri::command]
fn measure(sample: serde_json::Value) {
    println!("PERF {sample}");
}

#[cfg(feature = "native-smoke")]
#[tauri::command]
fn finish_smoke(app: tauri::AppHandle, passed: bool) {
    if passed {
        println!("Native interaction passed");
    }
    app.exit(if passed { 0 } else { 1 });
}

#[cfg(feature = "native-smoke")]
#[tauri::command]
async fn pdf_fixture(app: AppHandle, vision: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
        let state = app.state::<Workspace>();
        let path = state.fixture.path().canonicalize()?.join("Field notes.pdf");
        media_toolbox::pdf::fixture(&path, 100)?;
        let path = match vision.as_deref() {
            Some("ocr") => {
                let scan = path.with_extension("jpg");
                fs::write(&scan, media_toolbox::pdf::render(&path, "", 1, 1000)?)?;
                scan
            }
            Some("cutout") => {
                let svg = path.with_extension("svg");
                fs::write(&svg, include_bytes!("../../tests/fixtures/product.svg"))?;
                let plant = path.with_file_name("Ceramic vase.png");
                files::write_png(&files::decode(&svg)?, &mut fs::File::create(&plant)?)?;
                plant
            }
            _ => path,
        };
        state
            .discovery
            .lock()
            .unwrap()
            .files(vec![path])
            .map_err(anyhow::Error::msg)?;
        app.emit("selection", Option::<String>::None)?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[cfg(feature = "native-smoke")]
#[tauri::command]
async fn document_fixture(app: AppHandle, kind: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
        let state = app.state::<Workspace>();
        let root = state.fixture.path().canonicalize()?;
        let path = match kind.as_str() {
            "slides" => {
                let file = root.join("Field notes.odp");
                fs::write(&file, include_bytes!("../target/test-slides.odp"))?;
                file
            }
            "sheet" => {
                let file = root.join("Studio inventory.csv");
                let mut text = String::from("Collection,Material,Units,Location\n");
                for i in 1..=120 {
                    let (name, material, city) = [
                        ("Field notes", "Cotton rag", "Lisbon"),
                        ("Coastline", "Linen", "Oslo"),
                        ("Still life", "Graphite", "Kyoto"),
                        ("After rain", "Watercolor", "Dhaka"),
                        ("Meadow", "Acrylic", "Seoul"),
                    ][i % 5];
                    text.push_str(&format!("{name},{material},{},{city}\n", 20 + i * 3));
                }
                fs::write(&file, text)?;
                file
            }
            _ => {
                let file = root.join("Field notes.txt");
                fs::write(&file, "Field notes   /   Design series\nForm and color\nA visual study in repetition\n\nGeometry in the landscape\nA few simple shapes suggest a mountain range. Each layer changes how we read the distance between peaks.\n\nMaterial study\nLayers of translucent ink soften the horizon. We used a rough cotton paper to keep the foreground sharp.")?;
                file
            }
        };
        state
            .discovery
            .lock()
            .unwrap()
            .files(vec![path])
            .map_err(anyhow::Error::msg)?;
        app.emit("selection", Option::<String>::None)?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[cfg(feature = "native-smoke")]
#[tauri::command]
async fn media_fixture(app: AppHandle, kind: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
        use media_toolbox::media::{runner, Media};
        let state = app.state::<Workspace>();
        let root = state.fixture.path().canonicalize()?;
        let ctx = JobContext {
            cancel: &AtomicBool::new(false),
            progress: &|_| {},
        };
        let source = root.join("Golden hour.mp4");
        if !source.exists() {
            let mut cmd = runner::command(false);
            if std::env::var_os("TOOLBOX_CAPTURE").is_some() {
                cmd.args([
                    "-loop",
                    "1",
                    "-framerate",
                    "24",
                    "-f",
                    "image2",
                    "-pattern_type",
                    "none",
                    "-i",
                ])
                .arg(root.join("sample.png"));
            } else {
                cmd.args(["-f", "lavfi", "-i", "testsrc2=size=320x180:rate=24"]);
            }
            cmd.args([
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000",
                "-af",
                "volume=0.6+0.35*sin(6*t):eval=frame",
                "-t",
                "3",
                "-c:v",
                "mpeg4",
                "-threads",
                "2",
                "-c:a",
                "aac",
            ]);
            if std::env::var_os("TOOLBOX_CAPTURE").is_some() {
                cmd.args(["-vf", "scale=768:512,crop=720:404:24:48"]);
            }
            cmd.arg(&source);
            runner::run(cmd, &ctx, 3., 30)?;
        }
        let path = match kind.as_str() {
            "audio" => {
                let p = root.join("Evening theme.wav");
                Media {
                    format: "wav".into(),
                    audio: "pcm_s16le".into(),
                    ..Default::default()
                }
                .export(&source, &p, &ctx)?;
                p
            }
            "gif" => {
                let p = root.join("Golden hour.gif");
                Media {
                    format: "gif".into(),
                    audio: "none".into(),
                    width: 360,
                    fps: 12.,
                    ..Default::default()
                }
                .export(&source, &p, &ctx)?;
                p
            }
            _ => source,
        };
        state
            .discovery
            .lock()
            .unwrap()
            .files(vec![path])
            .map_err(anyhow::Error::msg)?;
        app.emit("selection", Option::<String>::None)?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

fn main() {
    #[cfg(feature = "native-smoke")]
    let launched = std::time::Instant::now();
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--verify-bundled-media"))
    {
        if let Err(e) = media_toolbox::media::self_check()
            .and_then(|_| media_toolbox::vision::self_check())
            .and_then(|_| media_toolbox::pdf::self_check())
            .and_then(|_| media_toolbox::documents::self_check())
        {
            eprintln!("Bundled media verification failed {e:#}");
            std::process::exit(1);
        }
        return;
    }
    let builder = upgrades::install(desktop::install(tauri::Builder::default()))
        .manage(pdf_bridge::Views::default())
        .manage(file_views::Views::default())
        .register_uri_scheme_protocol("pdfview", |context, request| {
            let data = context
                .app_handle()
                .state::<pdf_bridge::Views>()
                .take(request.uri().path().trim_start_matches('/'));
            tauri::http::Response::builder()
                .status(if data.is_empty() { 404 } else { 200 })
                .header(
                    "Content-Type",
                    if data.starts_with(b"\x89PNG") {
                        "image/png"
                    } else {
                        "image/jpeg"
                    },
                )
                .header("Cache-Control", "no-store")
                .body(data)
                .unwrap()
        })
        .setup(move |app| {
            #[cfg(feature = "native-smoke")]
            let setup = launched.elapsed();
            let config = app.path().app_config_dir()?.join("destination.json");
            let directory = fs::read(&config)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .flatten();
            #[cfg(feature = "native-smoke")]
            let directory = directory.filter(|_| std::env::var_os("TOOLBOX_DESKTOP").is_none());
            #[cfg(feature = "native-smoke")]
            let fixture = {
                let folder = tempfile::tempdir()?;
                if std::env::var_os("TOOLBOX_DESKTOP").is_some() {
                    let img = image::RgbImage::from_fn(2048, 1536, |x, y| {
                        image::Rgb([x as u8, y as u8, (x * y) as u8])
                    });
                    files::write_png(
                        &img.into(),
                        &mut fs::File::create(folder.path().join("sample.png"))?,
                    )?;
                } else if std::env::var_os("TOOLBOX_CAPTURE").is_some() {
                    let svg = folder.path().join("afterglow.svg");
                    fs::write(&svg, include_bytes!("../../tests/fixtures/afterglow.svg"))?;
                    files::write_png(
                        &files::decode(&svg.canonicalize()?)?,
                        &mut fs::File::create(folder.path().join("sample.png"))?,
                    )?;
                } else {
                    files::write_png(
                        &image::RgbImage::new(12, 12).into(),
                        &mut fs::File::create(folder.path().join("sample.png"))?,
                    )?;
                }
                folder
            };
            let handle = app.handle().clone();
            let updates = Arc::new(Mutex::new(Updates::default()));
            let buffer = updates.clone();
            let queue = Queue::new(move |job| {
                if job.status == "Failed" {
                    let operation = match job.options.operation {
                        Operation::Workflow { .. } => "workflow",
                        Operation::Rename { .. } => "rename",
                        Operation::Vision { .. } => "vision",
                        Operation::Metadata { .. } => "metadata",
                        Operation::Archive { .. } => "archive",
                        Operation::Media { .. } => "media",
                        Operation::Pdf { .. } => "pdf",
                        Operation::Document { .. } => "document",
                        Operation::Info => "info",
                        Operation::Image { .. } => "image",
                        Operation::Convert { .. } => "convert",
                        Operation::Checksum { .. } => "checksum",
                    };
                    let event = serde_json::json!({
                        "job": job.id, "operation": operation, "status": job.status
                    });
                    eprintln!("{event}");
                }
                let wake = buffer.lock().unwrap().push(job);
                if wake {
                    let _ = handle.emit_to("main", "jobs-ready", ());
                }
            });
            app.manage(Workspace {
                vision_cancel: Mutex::default(),
                vision_proxy: Mutex::default(),
                clips: Mutex::default(),
                media_dir: Mutex::default(),
                media_clip: Mutex::default(),
                updates,
                discovery: Mutex::default(),
                inputs: Mutex::default(),
                preview_cancel: Mutex::default(),
                document_cancel: Mutex::default(),
                proxy: Mutex::default(),
                directory: Mutex::new(directory),
                config,
                queue,
                #[cfg(feature = "native-smoke")]
                fixture,
            });
            #[cfg(feature = "native-smoke")]
            if std::env::var_os("TOOLBOX_BENCH").is_some() {
                println!(
                    "PERF {}",
                    serde_json::json!({
                        "main_to_setup_ms": setup.as_secs_f64() * 1000.,
                        "setup_ms": (launched.elapsed() - setup).as_secs_f64() * 1000.,
                    })
                );
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if desktop::event(window, event) {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                window
                    .state::<Workspace>()
                    .document_cancel
                    .lock()
                    .unwrap()
                    .store(true, Ordering::Release);
                if window.state::<Workspace>().queue.busy() {
                    api.prevent_close();
                    let _ = window.emit("busy", ());
                }
            }
            if let WindowEvent::DragDrop(drag) = event {
                if !matches!(drag, DragDropEvent::Over { .. }) {
                    let _ = window.emit("dragging", matches!(drag, DragDropEvent::Enter { .. }));
                }
                if let DragDropEvent::Drop { paths, .. } = drag {
                    let result = window
                        .state::<Workspace>()
                        .discovery
                        .try_lock()
                        .map_err(|_| "Finish the current selection first".to_string())
                        .and_then(|mut discovery| discovery.dropped(paths.clone()));
                    let _ = window.emit("selection", result.err());
                }
            }
        });
    #[cfg(feature = "native-smoke")]
    let builder = builder
        .invoke_handler(desktop::scoped(tauri::generate_handler![
            desktop::desktop,
            desktop::panel,
            notices::license_files,
            notices::license_text,
            vision_bridge::vision,
            vision_bridge::vision_paste,
            file_views::rename_preview,
            file_views::rename_page,
            file_views::rename_commit,
            file_views::rename_history,
            file_views::metadata_view,
            file_views::archive_index,
            file_views::archive_page,
            file_views::stop_file_view,
            document_view,
            pdf_bridge::pdf_clear,
            pdf_bridge::pdf_abort,
            pdf_bridge::pdf_view,
            memory_hint,
            choose_inputs,
            read_inputs,
            release_inputs,
            automation::automation,
            upgrades::upgrade,
            read_jobs,
            preview,
            stop_preview,
            image_preview,
            media_view,
            choose_output,
            submit,
            cancel,
            configure,
            measure,
            media_fixture,
            document_fixture,
            pdf_fixture,
            finish_smoke
        ]))
        .on_page_load(move |window, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                if let Ok(mode) = std::env::var("TOOLBOX_DESKTOP") {
                    if window.label() == "panel" {
                        window.eval(include_str!("../../tests/panel.js")).unwrap();
                    } else {
                        if mode == "bench" {
                            window.eval("window.measureDesktop=true").unwrap();
                        }
                        window.eval(include_str!("../../tests/desktop.js")).unwrap();
                    }
                    return;
                }
                if window.label() != "main" {
                    return;
                }
                if std::env::var_os("TOOLBOX_BENCH").is_some() {
                    println!(
                        "PERF {}",
                        serde_json::json!({
                            "main_to_load_ms": launched.elapsed().as_secs_f64() * 1000.,
                        })
                    );
                    window
                        .eval(include_str!("../../tests/performance.js"))
                        .unwrap();
                } else {
                    if std::env::var_os("TOOLBOX_CAPTURE").is_some() {
                        window.eval("window.captureTools = true").unwrap();
                    }
                    if std::env::var_os("TOOLBOX_RECOVERY").is_some() {
                        window.eval("window.measureRecovery = true").unwrap();
                    }
                    window.eval(include_str!("../../tests/native.js")).unwrap();
                }
            }
        });
    #[cfg(not(feature = "native-smoke"))]
    let builder = builder.invoke_handler(desktop::scoped(tauri::generate_handler![
        desktop::desktop,
        desktop::panel,
        notices::license_files,
        notices::license_text,
        vision_bridge::vision,
        vision_bridge::vision_paste,
        file_views::rename_preview,
        file_views::rename_page,
        file_views::rename_commit,
        file_views::rename_history,
        file_views::metadata_view,
        file_views::archive_index,
        file_views::archive_page,
        file_views::stop_file_view,
        document_view,
        pdf_bridge::pdf_clear,
        pdf_bridge::pdf_abort,
        pdf_bridge::pdf_view,
        memory_hint,
        choose_inputs,
        read_inputs,
        release_inputs,
        automation::automation,
        upgrades::upgrade,
        read_jobs,
        preview,
        stop_preview,
        image_preview,
        media_view,
        choose_output,
        submit,
        cancel,
        configure
    ]));
    let mut context = tauri::generate_context!();
    assets::install(&mut context);
    let login = std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--login"));
    if login {
        context.config_mut().app.windows[0].visible = false;
    }
    let application = builder.build(context).expect("Tauri failed");
    if login {
        // Recover a visible surface if the WebView profile was cleared after login was enabled.
        let app = application.handle().clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(8));
            #[cfg(any(windows, target_os = "macos"))]
            if app.tray_by_id("toolbox").is_some() {
                return;
            }
            if app.get_webview_window("panel").is_none()
                && app
                    .get_webview_window("main")
                    .is_some_and(|w| !w.is_visible().unwrap_or(true))
            {
                desktop::show_main(&app)
            }
        });
    }
    application.run(|app, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = &event {
            if desktop::running(app) {
                api.prevent_exit();
                desktop::show_main(app);
                let _ = app.emit_to("main", "busy", ());
            }
        }
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } = event
        {
            desktop::show_main(app)
        }
    });
}
