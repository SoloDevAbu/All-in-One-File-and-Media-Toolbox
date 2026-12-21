//! Bounded, one-use, local image URLs. No preview paths or binary IPC.
use crate::{AppHandle, Workspace};
use media_toolbox::pdf;
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};
use tauri::Manager;

#[derive(Default)]
pub struct Views {
    cache: Mutex<VecDeque<(String, Vec<u8>)>>,
    slot: Mutex<()>,
    rendering: Mutex<std::collections::HashSet<u64>>,
    epoch: AtomicU64,
}
impl Views {
    pub fn take(&self, key: &str) -> Vec<u8> {
        let mut entries = self.cache.lock().unwrap();
        entries
            .iter()
            .position(|(k, _)| k == key)
            .and_then(|i| entries.remove(i))
            .map(|(_, v)| v)
            .unwrap_or_default()
    }
    pub fn store(&self, data: Vec<u8>) -> anyhow::Result<String> {
        let mut token = [0u8; 16];
        getrandom::fill(&mut token).map_err(|_| anyhow::anyhow!("Preview ID unavailable"))?;
        let key = format!("{:032x}", u128::from_le_bytes(token));
        let mut entries = self.cache.lock().unwrap();
        entries.push_back((key.clone(), data));
        while entries.len() > 48
            || entries.iter().map(|(_, v)| v.len()).sum::<usize>() > 24 * 1024 * 1024
        {
            entries.pop_front();
        }
        Ok(key)
    }
}
#[tauri::command]
pub fn pdf_clear(app: AppHandle) {
    let views = app.state::<Views>();
    views.epoch.fetch_add(1, Ordering::Release);
    views.cache.lock().unwrap().clear();
    views.rendering.lock().unwrap().clear();
}
#[tauri::command]
pub fn pdf_abort(app: AppHandle, id: u64) {
    app.state::<Views>().rendering.lock().unwrap().remove(&id);
}
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Request {
    Info,
    Estimate { edit: Box<pdf::Edit> },
    Render { id: u64, page: i32, edge: i32 },
    Search { query: String, from: i32 },
}
#[tauri::command]
pub async fn pdf_view(
    app: AppHandle,
    path: PathBuf,
    password: pdf::Secret,
    request: Request,
) -> Result<Value, String> {
    let epoch = app.state::<Views>().epoch.load(Ordering::Acquire);
    if let Request::Render { id, .. } = &request {
        let views = app.state::<Views>();
        let mut pending = views.rendering.lock().unwrap();
        if pending.len() >= 48 || !pending.insert(*id) {
            return Err("Preview queue full".into());
        }
    }
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<Value> {
        let views = app.state::<Views>();
        let _guard = views.slot.lock().unwrap_or_else(|p| p.into_inner());
        let valid = || {
            views.epoch.load(Ordering::Acquire) == epoch
                && app
                    .state::<Workspace>()
                    .inputs
                    .lock()
                    .unwrap()
                    .contains_key(&path)
        };
        if let Request::Render { id, .. } = &request {
            anyhow::ensure!(views.rendering.lock().unwrap().remove(id), "Cancelled");
        }
        anyhow::ensure!(valid(), "PDF no longer selected");
        Ok(match request {
            Request::Estimate { edit } => json!(pdf::estimate(&path, &edit, valid)?),
            Request::Info => json!(pdf::inspect(&path, &password.0)?),
            Request::Search { query, from } => {
                json!(pdf::search(&path, &password.0, &query, from)?)
            }
            Request::Render { page, edge, .. } => {
                let data = pdf::render(&path, &password.0, page, edge)?;
                anyhow::ensure!(valid(), "Cancelled");
                json!(views.store(data)?)
            }
        })
    })
    .await
    .map_err(|_| "Cannot process PDF".to_string())?
    .map_err(|e| e.to_string())
}
