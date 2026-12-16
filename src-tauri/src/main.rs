#![cfg_attr(
    all(not(debug_assertions), not(feature = "native-smoke")),
    windows_subsystem = "windows"
)]
use media_toolbox::{
    files::{self, MAX_BATCH},
    processing::{Options, Task},
    queue::Queue,
};
use rfd::AsyncFileDialog;
mod discovery;
mod updates;
use discovery::{Discovery, Selection};
use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};
use updates::Updates;

struct Workspace {
    inputs: Mutex<HashSet<PathBuf>>,
    discovery: Mutex<Discovery>,
    updates: Arc<Mutex<Updates>>,
    directory: Mutex<Option<PathBuf>>,
    config: PathBuf,
    queue: Arc<Queue>,
    #[cfg(feature = "native-smoke")]
    fixture: tempfile::TempDir,
}

#[tauri::command]
async fn choose_inputs(app: AppHandle, folder: bool) -> Result<bool, String> {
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
                .folder(path)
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
                .folder(root.into())?;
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
        let mut discovery = state.discovery.lock().unwrap();
        let mut inputs = state.inputs.lock().unwrap();
        if let Some(path) = path {
            inputs.remove(&path);
        } else {
            *discovery = Discovery::default();
            *inputs = HashSet::new();
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn read_jobs(state: State<Workspace>) -> updates::Page {
    state.updates.lock().unwrap().drain()
}

#[tauri::command]
async fn preview(app: AppHandle, path: PathBuf) -> Result<String, String> {
    if !app
        .state::<Workspace>()
        .inputs
        .lock()
        .unwrap()
        .contains(&path)
    {
        return Err("Select this file first".into());
    }
    // Serialize preview decodes independently of the processing pool.
    static PREVIEW: Mutex<()> = Mutex::new(());
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
        files::thumbnail(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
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
    let mut temp = tempfile::NamedTempFile::new_in(state.config.parent().unwrap())
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut temp, &dir).map_err(|e| e.to_string())?;
    temp.persist(&state.config).map_err(|e| e.to_string())?;
    *current = dir.clone();
    Ok(dir)
}

#[tauri::command]
fn configure(state: State<Workspace>, limit: usize) -> Result<(), String> {
    state.queue.configure(limit).map_err(|e| e.to_string())
}
#[tauri::command]
fn cancel(state: State<Workspace>, id: u64) {
    state.queue.cancel(id)
}

#[tauri::command]
async fn submit(
    state: State<'_, Workspace>,
    paths: Vec<PathBuf>,
    options: Options,
    retry_id: Option<u64>,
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
    options.validate().map_err(|e| e.to_string())?;
    let inputs = state.inputs.lock().unwrap();
    let updates = state.updates.lock().unwrap();
    let retry = paths.len() == 1
        && !options.overwrite
        && retry_id.is_some_and(|id| updates.can_retry(id, &paths[0]));
    if !retry && paths.iter().any(|p| !inputs.contains(p)) {
        return Err("Reselect the input files".into());
    }
    if updates.len() > MAX_BATCH {
        return Err("Wait for the queue to catch up before submitting more files".into());
    }
    drop(updates);
    // Only a single overwrite may retain the full protected selection.
    if options.overwrite && state.queue.busy() {
        return Err("Wait for the current jobs before submitting an overwrite".into());
    }
    let protected: Arc<Vec<PathBuf>> = if options.overwrite {
        Arc::new(inputs.iter().cloned().collect())
    } else {
        Arc::default()
    };
    let tasks = paths
        .into_iter()
        .map(|source| Task {
            source,
            options: options.clone(),
            protected: protected.clone(),
        })
        .collect();
    state.queue.enqueue(tasks).map_err(|e| e.to_string())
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

fn main() {
    let builder = tauri::Builder::default()
        .setup(|app| {
            let config = app.path().app_config_dir()?.join("destination.json");
            fs::create_dir_all(config.parent().unwrap())?;
            let directory = fs::read(&config)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .flatten();
            #[cfg(feature = "native-smoke")]
            let fixture = {
                let folder = tempfile::tempdir()?;
                image::RgbImage::new(12, 12).save(folder.path().join("sample.png"))?;
                folder
            };
            let handle = app.handle().clone();
            let updates = Arc::new(Mutex::new(Updates::default()));
            let buffer = updates.clone();
            let queue = Queue::new(move |job| {
                if job.status == "Failed" {
                    let event = serde_json::json!({
                        "job": job.id, "operation":job.options.operation, "status":job.status
                    });
                    eprintln!("{event}");
                }
                let wake = buffer.lock().unwrap().push(job);
                if wake {
                    let _ = handle.emit("jobs-ready", ());
                }
            });
            app.manage(Workspace {
                updates,
                discovery: Mutex::default(),
                inputs: Mutex::default(),
                directory: Mutex::new(directory),
                config,
                queue,
                #[cfg(feature = "native-smoke")]
                fixture,
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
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
                        .and_then(|mut discovery| discovery.files(paths.clone()));
                    let _ = window.emit("selection", result.err());
                }
            }
        });
    #[cfg(feature = "native-smoke")]
    let builder = builder
        .invoke_handler(tauri::generate_handler![
            choose_inputs,
            read_inputs,
            release_inputs,
            read_jobs,
            preview,
            choose_output,
            output_directory,
            submit,
            cancel,
            configure,
            measure,
            finish_smoke
        ])
        .on_page_load(|window, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                if std::env::var_os("TOOLBOX_BENCH").is_some() {
                    window
                        .eval(include_str!("../../tests/performance.js"))
                        .unwrap();
                } else {
                    window.eval(include_str!("../../tests/native.js")).unwrap();
                }
            }
        });
    #[cfg(not(feature = "native-smoke"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        choose_inputs,
        read_inputs,
        release_inputs,
        read_jobs,
        preview,
        choose_output,
        output_directory,
        submit,
        cancel,
        configure
    ]);
    builder
        .run(tauri::generate_context!())
        .expect("Tauri failed");
}
