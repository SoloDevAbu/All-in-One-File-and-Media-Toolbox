#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use media_toolbox::{
    files::{self, Info, MAX_BATCH},
    processing::{Options, Task},
    queue::Queue,
};
use rfd::AsyncFileDialog;
use serde::Serialize;
use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};

struct Workspace {
    inputs: Mutex<HashSet<PathBuf>>,
    directory: Mutex<Option<PathBuf>>,
    config: PathBuf,
    queue: Arc<Queue>,
    #[cfg(feature = "native-smoke")]
    fixture: tempfile::TempDir,
}

#[derive(Clone, Serialize)]
struct Selection {
    files: Vec<Info>,
    errors: Vec<String>,
}

fn admit(state: &Workspace, paths: Vec<PathBuf>) -> Selection {
    let mut selection = Selection {
        files: vec![],
        errors: vec![],
    };
    if paths.len() > MAX_BATCH {
        selection
            .errors
            .push("Select at most 100 files at once".into());
        return selection;
    }
    for path in paths {
        match files::selected(&path, false).and_then(|path| files::inspect(&path)) {
            Ok(info) => {
                state.inputs.lock().unwrap().insert(info.path.clone());
                selection.files.push(info);
            }
            Err(err) => selection.errors.push(format!(
                "{}: {}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                err
            )),
        }
    }
    selection
}

#[tauri::command]
async fn choose_inputs(app: AppHandle, folder: bool) -> Result<Selection, String> {
    let paths = if folder {
        let Some(dir) = AsyncFileDialog::new().pick_folder().await else {
            return Ok(admit(&app.state(), vec![]));
        };
        let mut files = vec![];
        for item in fs::read_dir(dir.path()).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            if item.file_type().map_err(|e| e.to_string())?.is_file() {
                files.push(item.path());
            }
            if files.len() > MAX_BATCH {
                return Err("Folder exceeds 100 files. Select a smaller batch.".into());
            }
        }
        if files.is_empty() {
            return Err("No regular files in this folder".into());
        }
        files
    } else {
        #[cfg(not(feature = "native-smoke"))]
        let files = AsyncFileDialog::new()
            .pick_files()
            .await
            .unwrap_or_default()
            .iter()
            .map(|f| f.path().to_owned())
            .collect();
        #[cfg(feature = "native-smoke")]
        let files = vec![app.state::<Workspace>().fixture.path().join("sample.png")];
        files
    };
    tauri::async_runtime::spawn_blocking(move || admit(&app.state(), paths))
        .await
        .map_err(|e| e.to_string())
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
) -> Result<(), String> {
    if paths.is_empty() || paths.len() > MAX_BATCH {
        return Err("Choose between 1 and 100 files".into());
    }
    if options.directory.is_some() && options.directory != *state.directory.lock().unwrap() {
        return Err("Select the output folder again".into());
    }
    if paths.len() > 1 && options.overwrite {
        return Err("Batch jobs always preserve existing files".into());
    }
    options.validate().map_err(|e| e.to_string())?;
    let inputs = state.inputs.lock().unwrap();
    if paths.iter().any(|p| !inputs.contains(p)) {
        return Err("Reselect the input files".into());
    }
    let protected: Arc<Vec<PathBuf>> = Arc::new(inputs.iter().cloned().collect());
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
            let queue = Queue::new(move |job| {
                if job.status != "Running" {
                    let event = serde_json::json!({
                        "job":job.id,
                        "operation":job.options.operation,
                        "status":job.status
                    });
                    eprintln!("{event}");
                }
                let _ = handle.emit("job", job);
            });
            app.manage(Workspace {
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
                    let app = window.app_handle().clone();
                    let paths = paths.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = app.emit("selection", admit(&app.state(), paths));
                    });
                }
            }
        });
    #[cfg(feature = "native-smoke")]
    let builder = builder
        .invoke_handler(tauri::generate_handler![
            choose_inputs,
            preview,
            choose_output,
            output_directory,
            submit,
            cancel,
            configure,
            finish_smoke
        ])
        .on_page_load(|window, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                window.eval(include_str!("../../tests/native.js")).unwrap();
            }
        });
    #[cfg(not(feature = "native-smoke"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        choose_inputs,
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
