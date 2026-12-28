//! The small panel sends intentions only. The main WebView owns job draining,
//! IndexedDB and settings. File grants stay in the native drop transaction.
use super::{AppHandle, Discovery, Emitter, Manager, PathBuf, WindowEvent, Workspace};
use anyhow::{ensure, Context, Result};
use media_toolbox::{files, workflow};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};
use tauri::{PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
#[cfg(any(windows, target_os = "macos"))]
mod shell;

#[derive(Default)]
pub struct Desktop {
    sequence: AtomicU64,
    pending: Mutex<Option<Delivery>>,
    scanning: Mutex<()>,
    background: AtomicBool,
    minimize: AtomicBool,
    busy: AtomicBool,
    // A cancellation can arrive during preflight, before Queue knows this tag.
    cancelled: AtomicU64,
    submitting: Mutex<()>,
    #[cfg(any(windows, target_os = "macos"))]
    keys: Mutex<[String; 4]>,
    #[cfg(any(windows, target_os = "macos"))]
    menu_favorites: Mutex<Option<Vec<(String, String)>>>,
}
struct Delivery {
    id: u64,
    items: Vec<(PathBuf, PathBuf)>,
}

fn send(app: &AppHandle, v: Value) {
    let _ = app.emit_to("main", "desktop", v);
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}
fn incoming(app: &AppHandle, paths: Vec<PathBuf>, automatic: bool) {
    let state = app.state::<Desktop>();
    let id = state.sequence.fetch_add(1, Ordering::SeqCst) + 1;
    *state.pending.lock().unwrap() = None;
    send(app, json!({"key":"reading","id":id}));
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        let _scan = state.scanning.lock().unwrap();
        if id != state.sequence.load(Ordering::SeqCst) {
            return;
        }
        let result = inspect(&state, id, paths, automatic);
        if id == state.sequence.load(Ordering::SeqCst) {
            send(
                &app,
                result.unwrap_or_else(|e| json!({"key":"error","message":e.to_string()})),
            );
        }
    });
}
fn inspect(state: &Desktop, id: u64, paths: Vec<PathBuf>, automatic: bool) -> Result<Value> {
    let mut scan = Discovery::default();
    scan.dropped(paths).map_err(anyhow::Error::msg)?;
    let grants = Mutex::default();
    let mut ordered = Vec::new();
    let mut kinds = std::collections::BTreeSet::new();
    let mut first = String::new();
    let mut size = 0u64;
    loop {
        ensure!(
            state.sequence.load(Ordering::SeqCst) == id,
            "Selection replaced"
        );
        let page = scan.read(&grants);
        if let Some(error) = page.errors.first() {
            anyhow::bail!("Check dropped files: {error}")
        }
        for f in page.files {
            if ordered.is_empty() {
                first = f.name.clone()
            }
            let ext = f
                .path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            kinds.insert((ext, f.format));
            ensure!(
                kinds.len() <= 256,
                "Use Batch Processing for more than 256 file types"
            );
            size = size.saturating_add(f.size);
            ordered.push(f.path);
        }
        if !page.more {
            break;
        }
    }
    ensure!(
        !ordered.is_empty(),
        "Drop regular files or a nonempty folder"
    );
    let mut grants = grants.into_inner().unwrap();
    let items: Vec<_> = ordered
        .into_iter()
        .filter_map(|p| grants.remove(&p).map(|f| (p, f)))
        .collect();
    let summary = json!({"key":"drop","id":id,"name":first,"count":items.len(),"size":size,"kinds":kinds,"automatic":automatic});
    let mut pending = state.pending.lock().unwrap();
    ensure!(
        state.sequence.load(Ordering::SeqCst) == id,
        "Selection replaced"
    );
    *pending = Some(Delivery { id, items });
    Ok(summary)
}
fn take(state: &Desktop, id: u64) -> Result<Delivery> {
    let mut pending = state.pending.lock().unwrap();
    ensure!(
        pending.as_ref().is_some_and(|p| p.id == id),
        "Drop these files again"
    );
    Ok(pending.take().unwrap())
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Command {
    Configure {
        background: bool,
        minimize: bool,
        tray: bool,
        startup: Option<bool>,
        keys: [String; 4],
        favorites: Vec<(String, String)>,
    },
    Display {
        expanded: bool,
        width: u32,
        opacity: u8,
        pin: bool,
        position: Option<[i32; 2]>,
    },
    Fit,
    Hide,
    Main,
    ToggleMain,
    Quit,
    Clear,
    Browse,
    Transfer {
        id: u64,
    },
    Start {
        id: u64,
        batch: u64,
        plan: workflow::Plan,
    },
    Update {
        snapshot: Value,
    },
    Folder,
    Cancel {
        batch: u64,
    },
    #[cfg(feature = "native-smoke")]
    Fixture,
    #[cfg(feature = "native-smoke")]
    Probe {
        step: String,
    },
}
#[tauri::command]
pub async fn desktop(app: AppHandle, request: Command) -> Result<(), String> {
    if matches!(request, Command::Browse) {
        if let Some(files) = rfd::AsyncFileDialog::new().pick_files().await {
            incoming(
                &app,
                files.into_iter().map(|f| f.path().into()).collect(),
                false,
            )
        }
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || execute(&app, request))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

fn execute(app: &AppHandle, request: Command) -> Result<()> {
    let d = app.state::<Desktop>();
    let ws = app.state::<Workspace>();
    use Command::*;
    match request {
        Configure {
            background,
            minimize,
            tray,
            startup,
            keys,
            favorites,
        } => {
            ensure!(
                favorites.len() <= 12
                    && favorites.iter().all(|(id, name)| id.len() <= 96
                        && name.len() <= 384
                        && !name.contains('\0')),
                "Invalid favorites"
            );
            validate_keys(&keys)?;
            #[cfg(any(windows, target_os = "macos"))]
            shell::configure(
                app,
                &keys,
                tray || background || minimize,
                startup,
                favorites,
            )?;
            #[cfg(not(any(windows, target_os = "macos")))]
            {
                let _ = tray;
                ensure!(
                    !background
                        && !minimize
                        && !startup.unwrap_or(false)
                        && keys.iter().all(String::is_empty),
                    "System integration requires macOS or Windows"
                );
            }
            d.background.store(background, Ordering::Release);
            d.minimize.store(minimize, Ordering::Release);
            if !background
                && !minimize
                && !tray
                && app
                    .get_webview_window("main")
                    .is_some_and(|w| !w.is_visible().unwrap_or(true))
            {
                show_main(app)
            }
        }
        Display {
            expanded,
            width,
            opacity,
            pin,
            position,
        } => display(app, expanded, width, opacity, pin, position)?,
        Update { snapshot } => {
            if let Some(panel) = app.get_webview_window("panel") {
                panel.emit_to("panel", "snapshot", snapshot)?;
            }
        }
        Clear => {
            d.sequence.fetch_add(1, Ordering::SeqCst);
            *d.pending.lock().unwrap() = None;
        }
        Fit => {
            if let Some(w) = app.get_webview_window("panel") {
                let p = w.outer_position()?;
                let size = w.outer_size()?;
                let areas: Vec<_> = app
                    .available_monitors()?
                    .into_iter()
                    .map(|m| {
                        let a = m.work_area();
                        Area {
                            origin: [a.position.x, a.position.y],
                            size: [a.size.width, a.size.height],
                            scale: 1.,
                        }
                    })
                    .collect();
                let (pos, _) = placement(&areas, Some([p.x, p.y]), size.width, size.height)?;
                if pos != [p.x, p.y] {
                    w.set_position(PhysicalPosition::new(pos[0], pos[1]))?;
                }
            }
        }
        Hide => {
            if let Some(w) = app.get_webview_window("panel") {
                w.destroy()?;
                send(app, json!({"key":"closed"}));
            }
        }
        Main => show_main(app),
        ToggleMain => {
            let w = app.get_webview_window("main").context("Missing window")?;
            if w.is_visible()? && !w.is_minimized()? {
                w.hide()?
            } else {
                show_main(app)
            }
        }
        Quit => {
            if !ws.queue.busy() && !d.busy.load(Ordering::Acquire) {
                app.exit(0)
            } else {
                show_main(app);
                app.emit_to("main", "busy", ())?
            }
        }
        Cancel { batch } => {
            d.cancelled.store(batch, Ordering::Release);
            let _guard = d.submitting.lock().unwrap();
            ws.queue.cancel_batch(Some(batch))
        }
        Folder => {
            let dir = ws
                .directory
                .lock()
                .unwrap()
                .clone()
                .context("Choose an output folder in Settings")?;
            super::automation::open_folder(dir)?
        }
        Browse => unreachable!(),
        Transfer { id } => {
            let delivery = take(&d, id)?;
            ws.discovery
                .lock()
                .unwrap()
                .granted(delivery.items)
                .map_err(anyhow::Error::msg)?;
            show_main(app);
            app.emit_to("main", "selection", Option::<String>::None)?;
        }
        Start { id, batch, plan } => {
            ensure!(
                batch > 0 && batch < 1u64 << 53 && serde_json::to_vec(&plan)?.len() <= 16384,
                "Invalid recipe"
            );
            ensure!(
                ws.updates.lock().unwrap().len() <= files::MAX_BATCH,
                "Let pending jobs drain"
            );
            ensure!(!d.busy.swap(true, Ordering::AcqRel), "Already submitting");
            struct Reset<'a>(&'a AtomicBool);
            impl Drop for Reset<'_> {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::Release)
                }
            }
            let _reset = Reset(&d.busy);
            let delivery = take(&d, id)?;
            let directory = ws.directory.lock().unwrap().clone();
            let tasks = workflow::Ticket::tasks(
                plan,
                delivery.items,
                directory,
                ws.config.parent().unwrap(),
                "",
                None,
            )?;
            let _guard = d.submitting.lock().unwrap();
            if d.cancelled.load(Ordering::Acquire) == batch {
                // The request was deliberately abandoned. Retire its checkpoint.
                if let media_toolbox::processing::Operation::Workflow { ticket } =
                    &tasks[0].options.operation
                {
                    ticket.accepted();
                }
                anyhow::bail!("Cancelled before processing");
            }
            ws.queue.enqueue_batch(tasks, Some(batch))?;
        }
        #[cfg(feature = "native-smoke")]
        Fixture => {
            let panel = app
                .get_webview_window("panel")
                .context("Missing drop target")?;
            event(
                &panel.as_ref().window(),
                &WindowEvent::DragDrop(tauri::DragDropEvent::Drop {
                    paths: vec![ws.fixture.path().join("sample.png")],
                    position: PhysicalPosition::new(5., 5.),
                }),
            );
        }
        #[cfg(feature = "native-smoke")]
        Probe { step } => match step.as_str() {
            "expand" | "process" => {
                let panel = app.get_webview_window("panel").context("Missing panel")?;
                panel.eval(if step == "expand" {
                    r#"document.querySelector('#more').click()"#
                } else {
                    r#"document.querySelector('[data-key^="run:"][data-key$=":compress"]').click()"#
                })?;
            }
            "hidden" => {
                ensure!(
                    app.get_webview_window("panel").is_none(),
                    "Panel unexpectedly reopened"
                );
            }
            "verify" => {
                ensure!(!ws.queue.busy(), "Pending work");
                let results = std::fs::read_dir(ws.fixture.path())?
                    .filter_map(|e| e.ok().map(|f| f.path()))
                    .filter(|p| p.extension().is_some_and(|e| e == "webp"))
                    .collect::<Vec<_>>();
                ensure!(results.len() == 1, "Expected exactly one export");
                let result = &results[0];
                ensure!(
                    image::image_dimensions(result)? == (2048, 1536),
                    "Expected full-resolution export"
                );
                #[cfg(any(windows, target_os = "macos"))]
                shell::probe(app)?;
            }
            #[cfg(any(windows, target_os = "macos"))]
            "settings" => shell::menu_action(app, "desk:settings"),
            #[cfg(not(any(windows, target_os = "macos")))]
            "settings" => send(app, json!({"key":"settings"})),
            _ => anyhow::bail!("Unexpected test step"),
        },
    }
    Ok(())
}

fn validate_keys(keys: &[String; 4]) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    for key in keys.iter().filter(|s| !s.is_empty()) {
        let Some((mods, letter)) = key.rsplit_once('+') else {
            anyhow::bail!("Include a modifier")
        };
        ensure!(
            matches!(
                mods,
                "CommandOrControl+Shift" | "Alt+Shift" | "CommandOrControl+Alt"
            ) && letter.len() == 1
                && letter.as_bytes()[0].is_ascii_uppercase(),
            "Choose a supported shortcut"
        );
        ensure!(seen.insert(key), "Shortcut conflict: {key}");
    }
    Ok(())
}
#[tauri::command]
pub fn panel(window: WebviewWindow, key: String) -> Result<(), String> {
    if window.label() != "panel" || key.len() > 128 {
        return Err("Invalid panel action".into());
    }
    #[cfg(feature = "native-smoke")]
    if let Some(stage) = key.strip_prefix("probe:") {
        if let Some(main) = window.app_handle().get_webview_window("main") {
            main.eval(format!("window.desktopStage={}", json!(stage)))
                .map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    if key == "drag" {
        return window.start_dragging().map_err(|e| e.to_string());
    }
    if !matches!(
        key.as_str(),
        "ready"
            | "expand"
            | "collapse"
            | "settings"
            | "queue"
            | "open"
            | "hide"
            | "browse"
            | "cancel"
            | "output"
            | "clear"
            | "pin"
            | "batch"
            | "rename"
            | "inspect"
    ) && !key.starts_with("run:")
        && !key.starts_with("choose:")
    {
        return Err("Unknown panel action".into());
    }
    send(window.app_handle(), json!({"key":key}));
    Ok(())
}

#[derive(Clone, Copy)]
struct Area {
    origin: [i32; 2],
    size: [u32; 2],
    scale: f64,
}
fn placement(
    areas: &[Area],
    position: Option<[i32; 2]>,
    width: u32,
    height: u32,
) -> Result<([i32; 2], [u32; 2])> {
    let area = areas
        .iter()
        .find(|a| {
            position.is_some_and(|p| {
                (0..2).all(|i| (0..a.size[i] as i64).contains(&(p[i] as i64 - a.origin[i] as i64)))
            })
        })
        .or(areas.first())
        .context("No connected display")?;
    let mut size = [width, height];
    let mut pos = [0, 0];
    for i in 0..2 {
        size[i] = ((size[i] as f64 * area.scale).round() as u32).min(area.size[i]);
        let lo = area.origin[i];
        let hi = lo.saturating_add(area.size[i].saturating_sub(size[i]) as i32);
        pos[i] = position
            .map_or(hi.saturating_sub(24), |p| p[i])
            .clamp(lo, hi);
    }
    Ok((pos, size))
}
fn display(
    app: &AppHandle,
    expanded: bool,
    width: u32,
    opacity: u8,
    pin: bool,
    position: Option<[i32; 2]>,
) -> Result<()> {
    ensure!(
        (300..=420).contains(&width) && (60..=100).contains(&opacity),
        "Invalid panel appearance"
    );
    let areas: Vec<_> = app
        .available_monitors()?
        .into_iter()
        .map(|m| {
            let a = m.work_area();
            Area {
                origin: [a.position.x, a.position.y],
                size: [a.size.width, a.size.height],
                scale: m.scale_factor(),
            }
        })
        .collect();
    let ([x, y], [w, h]) = placement(&areas, position, width, if expanded { 448 } else { 84 })?;
    let panel = match app.get_webview_window("panel") {
        Some(panel) => panel,
        None => WebviewWindowBuilder::new(app, "panel", WebviewUrl::App("panel.html".into()))
            .title("Toolbox Drop Zone")
            .decorations(false)
            .resizable(cfg!(target_os = "linux"))
            .skip_taskbar(true)
            .inner_size(width as f64, 84.)
            // Tao honors the non-activating flag at creation. A later show()
            // would instead make the window key on macOS and activate it on Windows.
            .visible(cfg!(any(windows, target_os = "macos")))
            .focused(false)
            .build()?,
    };
    panel.set_always_on_top(pin)?;
    panel.set_position(PhysicalPosition::new(x, y))?;
    panel.set_size(PhysicalSize::new(w, h))?;
    #[cfg(any(windows, target_os = "macos"))]
    shell::opacity(&panel, opacity)?;
    #[cfg(not(any(windows, target_os = "macos")))]
    if !panel.is_visible()? {
        panel.show()?;
    }
    Ok(())
}
pub fn event(window: &tauri::Window, event: &WindowEvent) -> bool {
    let app = window.app_handle();
    let Some(d) = app.try_state::<Desktop>() else {
        return false;
    };
    if window.label() == "panel" {
        match event {
            WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                incoming(app, paths.clone(), true)
            }
            WindowEvent::DragDrop(tauri::DragDropEvent::Enter { .. }) => {
                send(app, json!({"key":"enter"}))
            }
            WindowEvent::DragDrop(tauri::DragDropEvent::Leave) => send(app, json!({"key":"leave"})),
            WindowEvent::Moved(p) => send(app, json!({"key":"moved","position":[p.x,p.y]})),
            WindowEvent::ScaleFactorChanged { .. } => send(app, json!({"key":"scale"})),
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                send(app, json!({"key":"hide"}))
            }
            _ => (),
        }
        return true;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        if d.background.load(Ordering::Acquire) {
            api.prevent_close();
            let _ = window.hide();
            return true;
        }
        if d.busy.load(Ordering::Acquire) {
            api.prevent_close();
            let _ = window.emit("busy", ());
            return true;
        }
        if !window.state::<Workspace>().queue.busy() {
            if let Some(panel) = app.get_webview_window("panel") {
                let _ = panel.destroy();
            }
        }
    }
    if matches!(event, WindowEvent::Resized(_))
        && d.minimize.load(Ordering::Acquire)
        && window.is_minimized().unwrap_or(false)
    {
        let _ = window.hide();
    }
    false
}

pub fn install(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    #[cfg(any(windows, target_os = "macos"))]
    let builder = shell::install(builder);
    builder.manage(Desktop::default())
}

pub fn scoped(
    handler: impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    move |ipc| {
        if ipc.message.webview().label() != "main" && ipc.message.command() != "panel" {
            ipc.resolver.reject("Unavailable from Drop Zone");
            return true;
        }
        handler(ipc)
    }
}
pub fn running(app: &AppHandle) -> bool {
    app.try_state::<Desktop>()
        .is_some_and(|d| d.busy.load(Ordering::Acquire))
        || app.try_state::<Workspace>().is_some_and(|s| s.queue.busy())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clamp_after_disconnect_or_scale_change() {
        let main = Area {
            origin: [0, 24],
            size: [1200, 760],
            scale: 1.,
        };
        let left = Area {
            origin: [-1280, 0],
            size: [1280, 960],
            scale: 2.,
        };
        assert_eq!(
            placement(&[main, left], Some([-480, 920]), 320, 448).unwrap(),
            ([-640, 64], [640, 896])
        );
        assert_eq!(
            placement(&[main], Some([-480, 920]), 320, 448).unwrap(),
            ([0, 336], [320, 448])
        );
        assert!(placement(&[], None, 320, 84).is_err());
    }
    #[test]
    fn disabled_and_conflicting_shortcuts() {
        let mut keys = <[String; 4]>::default();
        assert!(validate_keys(&keys).is_ok());
        keys[0] = "Alt+Shift+T".into();
        keys[2] = keys[0].clone();
        assert!(validate_keys(&keys).is_err());
        keys[2] = "X".into();
        assert!(validate_keys(&keys).is_err());
    }
    #[test]
    fn recursive_drop_is_deduplicated_and_authorized_once() {
        let d = Desktop::default();
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("file.pdf");
        std::fs::write(&file, b"%PDF-1.7").unwrap();
        let summary = inspect(&d, 0, vec![root.path().into(), file], true).unwrap();
        assert_eq!(summary["count"], 1);
        assert_eq!(summary["kinds"][0][1], "PDF");
        assert!(take(&d, 1).is_err());
        assert!(take(&d, 0).is_ok());
        assert!(take(&d, 0).is_err());
    }
}
