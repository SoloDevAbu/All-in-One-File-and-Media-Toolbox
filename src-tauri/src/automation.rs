use super::{AppHandle, Manager, PathBuf, Workspace};
use anyhow::{ensure, Result};
use media_toolbox::{files, workflow};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    Start {
        batch: u64,
        plan: workflow::Plan,
        paths: Vec<PathBuf>,
        directory: Option<PathBuf>,
        mark: String,
        resume: Option<String>,
    },
    Pause {
        paused: bool,
    },
    Reorder {
        id: u64,
        before: u64,
    },
    Export {
        name: String,
        plan: workflow::Plan,
    },
    CancelAll,
    Review,
    Discard {
        id: String,
    },
    Reveal {
        path: PathBuf,
        select: bool,
    },
}

#[tauri::command]
pub async fn automation(app: AppHandle, request: Request) -> Result<Value, String> {
    if let Request::Export { name, plan } = request {
        plan.validate_portable().map_err(|e| e.to_string())?;
        if name.len() > 96 || serde_json::to_vec(&plan).map_err(|e| e.to_string())?.len() > 16384 {
            return Err("Invalid preset size".into());
        }
        let Some(file) = rfd::AsyncFileDialog::new()
            .set_file_name("toolbox-preset.json")
            .add_filter("JSON", &["json"])
            .save_file()
            .await
        else {
            return Ok(Value::Null);
        };
        return tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
            let path = file.path();
            files::local_path(path)?;
            ensure!(
                path.extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("json")),
                "Use a .json filename"
            );
            let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            serde_json::to_writer(&mut tmp, &serde_json::json!({"name":name,"plan":plan}))?;
            tmp.as_file().sync_all()?;
            tmp.persist_noclobber(path)?;
            Ok(Value::Null)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string());
    }
    tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        let state = app.state::<Workspace>();
        let config = state.config.parent().unwrap();
        match request {
            Request::Export { .. } => unreachable!(),
            Request::Review => return Ok(serde_json::to_value(workflow::review(config)?)?),
            Request::Discard { id } => workflow::discard(config, &id)?,
            Request::Pause { paused } => state.queue.pause(paused),
            Request::Reorder { id, before } => state.queue.reorder(id, before)?,
            Request::CancelAll => state.queue.cancel_all(),
            Request::Reveal { path, select } => reveal(path, select)?,
            Request::Start {
                batch,
                plan,
                paths,
                directory,
                mark,
                resume,
            } => {
                ensure!(
                    batch > 0
                        && batch < (1u64 << 53)
                        && !paths.is_empty()
                        && paths.len() <= files::MAX_BATCH
                        && mark.len() <= 80
                        && serde_json::to_vec(&plan)?.len() <= 16384,
                    "Invalid workflow request"
                );
                ensure!(
                    directory.is_none() || directory == *state.directory.lock().unwrap(),
                    "Reselect the destination"
                );
                ensure!(
                    state.updates.lock().unwrap().len() <= files::MAX_BATCH,
                    "Let pending updates drain"
                );
                let items = {
                    let clips = state.clips.lock().unwrap();
                    let inputs = state.inputs.lock().unwrap();
                    let mut unique = std::collections::HashSet::new();
                    paths
                        .into_iter()
                        .map(|p| {
                            ensure!(
                                !clips.contains_key(&p),
                                "Save clipboard images as files before using a recoverable batch"
                            );
                            ensure!(unique.insert(p.clone()), "Duplicate input");
                            let folder = inputs
                                .get(&p)
                                .ok_or_else(|| {
                                    anyhow::anyhow!("Reselect each input before starting")
                                })?
                                .clone();
                            Ok((p, folder))
                        })
                        .collect::<Result<Vec<_>>>()?
                };
                let tasks = workflow::Ticket::tasks(
                    plan,
                    items,
                    directory,
                    config,
                    &mark,
                    resume.as_deref(),
                )?;
                state.queue.enqueue_batch(tasks, Some(batch))?;
            }
        }
        Ok(Value::Null)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

// Reveal an existing local item, never run the item or interpret a shell command.
fn reveal(path: PathBuf, select: bool) -> Result<()> {
    files::local_path(&path)?;
    files::validate(&path, path.is_dir())?;
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("Invalid output location"))?;
    launch(if select { &path } else { parent }, select)
}
pub fn open_folder(path: PathBuf) -> Result<()> {
    files::validate(&path, true)?;
    launch(&path, false)
}
fn launch(path: &std::path::Path, select: bool) -> Result<()> {
    use std::process::Command;
    #[cfg(windows)]
    let mut command = {
        let root = std::env::var_os("SystemRoot")
            .ok_or_else(|| anyhow::anyhow!("Windows location unavailable"))?;
        let mut c = Command::new(PathBuf::from(root).join("explorer.exe"));
        if select {
            c.arg("/select,");
        }
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = Command::new("/usr/bin/open");
        if select {
            c.arg("-R");
        } else {
            // Target Finder explicitly, including for package directories.
            c.args(["-b", "com.apple.finder"]);
        }
        c
    };
    #[cfg(target_os = "linux")]
    let mut command = {
        let _ = select;
        Command::new("/usr/bin/xdg-open")
    };
    #[cfg(target_os = "linux")]
    let path = if select {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    command.arg(path).spawn()?;
    Ok(())
}
