use super::*;
use media_toolbox::vision::{models, Edit};
use serde_json::Value;
use std::io::Write;
use tauri::ipc::{InvokeBody, Request};

#[tauri::command]
pub async fn vision_models(
    app: AppHandle,
    id: Option<String>,
    remove: bool,
) -> Result<Value, String> {
    let dir = app.state::<Workspace>().models();
    let src = if id.is_some() && !remove {
        let Some(file) = AsyncFileDialog::new()
            .add_filter("Local model", &["onnx", "traineddata"])
            .pick_file()
            .await
        else {
            return Ok(models::list(&dir));
        };
        Some(file.path().to_owned())
    } else {
        None
    };
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<Value> {
        if let Some(id) = id {
            models::pack(&id)?.change(&dir, src.as_deref())?;
        }
        Ok(models::list(&dir))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn vision_stop(app: AppHandle, clear: bool) -> Result<(), String> {
    let state = app.state::<Workspace>();
    state
        .vision_cancel
        .lock()
        .unwrap()
        .store(true, Ordering::Release);
    if clear {
        tauri::async_runtime::spawn_blocking(move || {
            *app.state::<Workspace>().vision_proxy.lock().unwrap() = Default::default();
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[tauri::command]
pub async fn vision_source(app: AppHandle, path: PathBuf) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<String> {
        let _guard = PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
        anyhow::ensure!(
            app.state::<Workspace>()
                .inputs
                .lock()
                .unwrap()
                .contains_key(&path),
            "Select an image"
        );
        let img = media_toolbox::imaging::read_image(&path, false)?
            .pixels
            .thumbnail(1200, 1200);
        let mut bytes = Vec::new();
        files::write_png(&img, &mut bytes)?;
        app.state::<pdf_bridge::Views>().store(bytes)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn vision_view(
    app: AppHandle,
    path: PathBuf,
    mut edit: Box<Edit>,
) -> Result<Value, String> {
    let state = app.state::<Workspace>();
    state.allow_vision(&mut edit, std::slice::from_ref(&path))?;
    let cancel = Arc::new(AtomicBool::new(false));
    std::mem::replace(&mut *state.vision_cancel.lock().unwrap(), cancel.clone())
        .store(true, Ordering::Release);
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<Value> {
        let ctx = JobContext {
            cancel: &cancel,
            progress: &|_| {},
        };
        let (mut data, image) = edit.preview(
            &mut app.state::<Workspace>().vision_proxy.lock().unwrap(),
            &path,
            &ctx,
        )?;
        anyhow::ensure!(!cancel.load(Ordering::Acquire), "Cancelled");
        if let Some(img) = image {
            data["key"] = app.state::<pdf_bridge::Views>().store(img)?.into();
        }
        Ok(data)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub async fn vision_paste(app: AppHandle, request: Request<'_>) -> Result<(), String> {
    let InvokeBody::Raw(data) = request.body() else {
        return Err("Paste a PNG screenshot".into());
    };
    if data.len() > 16 * 1024 * 1024 || !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Paste a PNG up to 16 MiB".into());
    }
    let bytes = data.clone();
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<()> {
        let state = app.state::<Workspace>();
        let mut clips = state.clips.lock().unwrap();
        anyhow::ensure!(clips.len() < 8, "Remove an earlier clipboard image first");
        let mut file = tempfile::Builder::new()
            .prefix("Clipboard-")
            .suffix(".png")
            .tempfile()?;
        file.write_all(&bytes)?;
        let path = file.path().canonicalize()?;
        let size = imagesize::size(&path)?;
        media_toolbox::imaging::bounds(size.width.try_into()?, size.height.try_into()?)?;
        state
            .discovery
            .lock()
            .unwrap()
            .files(vec![path.clone()])
            .map_err(anyhow::Error::msg)?;
        clips.insert(path, file);
        app.emit("selection", None::<String>)?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

impl Workspace {
    pub fn models(&self) -> PathBuf {
        self.config.with_file_name("vision-packs-v1")
    }
    pub fn allow_vision(&self, edit: &mut Edit, paths: &[PathBuf]) -> Result<(), String> {
        let inputs = self.inputs.lock().unwrap();
        if paths
            .iter()
            .chain(edit.backdrop.iter())
            .any(|p| !inputs.contains_key(p))
        {
            return Err("Reselect the source and background images".into());
        }
        if paths.len() > 1 && (edit.text.is_some() || !edit.strokes.is_empty()) {
            return Err("Text edits and brush strokes apply to one file".into());
        }
        edit.dir = self.models();
        Ok(())
    }
}
