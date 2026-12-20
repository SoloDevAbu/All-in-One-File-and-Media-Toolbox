use super::*;
use media_toolbox::archive::{Edit, Entry};

#[derive(Default)]
pub struct Views {
    cancel: Mutex<Arc<AtomicBool>>,
    entries: Mutex<Option<(u32, Arc<Vec<Entry>>)>>,
}
impl Views {
    fn begin(&self) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        std::mem::replace(&mut *self.cancel.lock().unwrap(), cancel.clone())
            .store(true, Ordering::Release);
        *self.entries.lock().unwrap() = None;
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
