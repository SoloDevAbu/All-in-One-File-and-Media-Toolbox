use super::*;
use media_toolbox::archive::{Edit, Entry};

#[derive(Default)]
pub struct Views {
    identities: Mutex<rename::PreviewCache>,
    preview: Mutex<Option<Arc<media_toolbox::rename::Preview>>>,
    cancel: Mutex<Arc<AtomicBool>>,
    entries: Mutex<Option<(u32, Arc<Vec<Entry>>)>>,
}
impl Views {
    fn begin(&self) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        std::mem::replace(&mut *self.cancel.lock().unwrap(), cancel.clone())
            .store(true, Ordering::Release);
        *self.entries.lock().unwrap() = None;
        *self.preview.lock().unwrap() = None;
        *self.identities.lock().unwrap() = Default::default();
        cancel
    }
}

#[tauri::command]
pub fn stop_file_view(views: State<Views>) {
    views.begin();
}

#[tauri::command]
pub async fn archive_index(
    app: AppHandle,
    path: PathBuf,
    edit: Edit,
    token: u32,
) -> Result<u64, String> {
    if !app
        .state::<Workspace>()
        .inputs
        .lock()
        .unwrap()
        .contains_key(&path)
    {
        return Err("Select an archive first".into());
    }
    let cancel = app.state::<Views>().begin();
    tauri::async_runtime::spawn_blocking(move || {
        let entries = edit
            .browse(
                &path,
                &JobContext {
                    cancel: &cancel,
                    progress: &|_| {},
                },
            )
            .map_err(|e| format!("{e:#}"))?;
        let size = entries.iter().map(|e| e.size).sum();
        let views = app.state::<Views>();
        let mut cache = views.entries.lock().unwrap();
        if cancel.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        *cache = Some((token, Arc::new(entries)));
        Ok(size)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn archive_page(
    views: State<'_, Views>,
    token: u32,
    query: String,
    offset: usize,
) -> Result<(usize, Vec<Entry>), String> {
    let rows = views
        .entries
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(id, _)| token == *id)
        .map(|(_, rows)| rows.clone())
        .ok_or("Browse the archive again")?;
    tauri::async_runtime::spawn_blocking(move || {
        let q = query.to_lowercase();
        if q.is_empty() {
            return (
                rows.len(),
                rows.iter().skip(offset).take(128).cloned().collect(),
            );
        }
        let mut count = 0;
        let mut found = Vec::new();
        for e in rows.iter().filter(|e| e.name.to_lowercase().contains(&q)) {
            if count >= offset && found.len() < 128 {
                found.push(e.clone());
            }
            count += 1;
        }
        (count, found)
    })
    .await
    .map_err(|e| e.to_string())
}
use media_toolbox::rename::{self, Journal, Row, Rule, Transaction};
#[tauri::command]
pub async fn rename_preview(
    app: AppHandle,
    paths: Vec<PathBuf>,
    rules: Vec<Rule>,
    sort: String,
) -> Result<(String, usize, usize), String> {
    {
        let state = app.state::<Workspace>();
        let known = state.inputs.lock().unwrap();
        if paths.iter().any(|p| !known.contains_key(p)) {
            return Err("Select files again".into());
        }
    }
    let mut cache = std::mem::take(&mut *app.state::<Views>().identities.lock().unwrap());
    let cancel = app.state::<Views>().begin();
    tauri::async_runtime::spawn_blocking(move || {
        let plan = rename::preview_incremental(
            paths,
            &rules,
            &sort,
            &JobContext {
                cancel: &cancel,
                progress: &|_| {},
            },
            &mut cache,
        )
        .map_err(|e| e.to_string())?;
        let data = (
            plan.journal.id.clone(),
            plan.journal.count(),
            plan.conflicts,
        );
        let views = app.state::<Views>();
        let mut entry = views.preview.lock().unwrap();
        if cancel.load(Ordering::Acquire) {
            return Err("Cancelled".into());
        }
        *views.identities.lock().unwrap() = cache;
        *entry = Some(Arc::new(plan));
        Ok(data)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn rename_page(
    views: State<'_, Views>,
    id: String,
    query: String,
    errors: bool,
    offset: usize,
) -> Result<(usize, Vec<Row>), String> {
    let plan = views
        .preview
        .lock()
        .unwrap()
        .as_ref()
        .filter(|p| p.journal.id == id)
        .cloned()
        .ok_or("Preview expired")?;
    tauri::async_runtime::spawn_blocking(move || {
        let q = query.to_lowercase();
        let mut count = 0;
        let mut found = Vec::new();
        for r in &plan.rows {
            if (errors && r.error.is_empty())
                || (!q.is_empty()
                    && !r.before.to_lowercase().contains(&q)
                    && !r.after.to_lowercase().contains(&q))
            {
                continue;
            }
            if count >= offset && found.len() < 128 {
                found.push(r.clone())
            }
            count += 1;
        }
        (count, found)
    })
    .await
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn rename_history(
    state: State<'_, Workspace>,
) -> Result<Option<(String, usize, bool)>, String> {
    let path = state.config.with_file_name("rename-v1.json");
    tauri::async_runtime::spawn_blocking(move || {
        Journal::load(&path)
            .map(|j| j.map(|v| (v.id.clone(), v.count(), v.complete)))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn rename_commit(app: AppHandle, id: String, undo: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Workspace>();
        let path = state.config.with_file_name("rename-v1.json");
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let journal = if undo {
            Journal::load(&path)
                .map_err(|e| e.to_string())?
                .ok_or("No recovery available")?
        } else {
            let plan = app
                .state::<Views>()
                .preview
                .lock()
                .unwrap()
                .take()
                .ok_or("Refresh the preview")?;
            let inputs = state.inputs.lock().unwrap();
            if plan.conflicts != 0 || plan.rows.iter().any(|r| !inputs.contains_key(&r.path)) {
                return Err("Selection changed or contains conflicts".into());
            }
            plan.journal.clone()
        };
        if journal.id != id {
            return Err("Plan changed. Confirm again".into());
        }
        let source = journal.first().ok_or("No changes")?.to_owned();
        let edit = Box::new(Transaction {
            journal: Arc::new(journal),
            path,
            undo,
        });
        let options = Options {
            operation: Operation::Rename { edit },
            directory: None,
            overwrite: false,
            report: false,
            suffix: String::new(),
        };
        state
            .queue
            .enqueue(vec![Task {
                source,
                options,
                protected: Arc::default(),
            }])
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn metadata_view(
    app: AppHandle,
    path: PathBuf,
) -> Result<media_toolbox::metadata::Report, String> {
    if !app
        .state::<Workspace>()
        .inputs
        .lock()
        .unwrap()
        .contains_key(&path)
    {
        return Err("Select a file first".into());
    }
    let cancel = app.state::<Views>().begin();
    tauri::async_runtime::spawn_blocking(move || {
        media_toolbox::metadata::inspect(
            &path,
            media_toolbox::metadata::extension(&path).unwrap_or(""),
            &JobContext {
                cancel: &cancel,
                progress: &|_| {},
            },
        )
        .map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
