use super::*;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const ID: &str = "toolbox";
pub fn install(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app)
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--login")
                .build(),
        )
        .on_menu_event(|app, event| menu_action(app, event.id().as_ref()))
}
pub(super) fn menu_action(app: &AppHandle, id: &str) {
    if let Some(key) = id.strip_prefix("desk:") {
        send(app, json!({"key":key}));
    }
}
#[cfg(feature = "native-smoke")]
pub(super) fn probe(app: &AppHandle) -> Result<()> {
    ensure!(app.tray_by_id(ID).is_some(), "Tray was not created");
    let combo = "Alt+Shift+Y";
    let mut keys = <[String; 4]>::default();
    keys[0] = combo.into();
    register(app, &keys)?;
    ensure!(
        app.global_shortcut().is_registered(combo),
        "Shortcut missing"
    );
    register(app, &Default::default())?;
    ensure!(
        !app.global_shortcut().is_registered(combo),
        "Shortcut retained"
    );
    Ok(())
}
fn register(app: &AppHandle, keys: &[String; 4]) -> Result<()> {
    let manager = app.global_shortcut();
    manager.unregister_all()?;
    for (combo, action) in keys.iter().zip(["main", "toggle", "quick", "queue"]) {
        if !combo.is_empty() {
            manager
                .on_shortcut(combo.as_str(), move |app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        send(app, json!({"key":action}));
                    }
                })
                .with_context(|| format!("Shortcut unavailable: {combo}"))?;
        }
    }
    Ok(())
}
pub(super) fn configure(
    app: &AppHandle,
    keys: &[String; 4],
    tray: bool,
    startup: Option<bool>,
    favorites: Vec<(String, String)>,
) -> Result<()> {
    let d = app.state::<Desktop>();
    let mut old = d.keys.lock().unwrap();
    if &*old != keys {
        if let Err(error) = register(app, keys) {
            register(app, &old)
                .context("Could not restore shortcuts. Disable shortcuts and try again.")?;
            return Err(error);
        }
    }
    let result = (|| -> Result<()> {
        // Width, opacity and shortcut edits do not change the native menu.
        let mut installed = d.menu_favorites.lock().unwrap();
        if tray && (installed.as_ref() != Some(&favorites) || app.tray_by_id(ID).is_none()) {
            let menu = Menu::new(app)?;
            let add = |key: &str, title: &str| -> Result<()> {
                let item =
                    MenuItem::with_id(app, format!("desk:{key}"), title, true, None::<&str>)?;
                menu.append(&item)?;
                Ok(())
            };
            add("open", "Open Toolbox")?;
            add("toggle", "Show or hide Drop Zone")?;
            add("quick", "Quick processing…")?;
            for (id, label) in &favorites {
                add(
                    &format!("favorite:{id}"),
                    &format!("★ {}", label.replace('&', "&&")),
                )?;
            }
            add("queue", "Processing queue")?;
            add("pause", "Pause or resume pending jobs")?;
            add("output", "Open output folder")?;
            add("settings", "Settings")?;
            add("quit", "Quit Toolbox")?;
            if let Some(icon) = app.tray_by_id(ID) {
                icon.set_menu(Some(menu))?
            } else {
                TrayIconBuilder::with_id(ID)
                    .tooltip("File and Media Toolbox")
                    .icon(
                        app.default_window_icon()
                            .context("Missing tray icon")?
                            .clone(),
                    )
                    .menu(&menu)
                    .build(app)?;
            }
            *installed = Some(favorites);
        }
        if let Some(on) = startup {
            let login = app.autolaunch();
            if on {
                login.enable()?
            } else {
                login.disable()?
            }
        }
        if !tray {
            app.remove_tray_by_id(ID);
            *installed = None;
        }
        Ok(())
    })();
    if let Err(error) = result {
        if &*old != keys {
            register(app, &old)?
        }
        return Err(error);
    }
    old.clone_from(keys);
    Ok(())
}

#[cfg(windows)]
pub(super) fn opacity(window: &WebviewWindow, value: u8) -> Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SetLayeredWindowAttributes, SetWindowLongW, GWL_EXSTYLE, LWA_ALPHA,
        WS_EX_LAYERED,
    };
    let hwnd = window.hwnd()?.0;
    // SAFETY: The handle belongs to this live panel. Preserve unrelated flags.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        if value == 100 && style & WS_EX_LAYERED as i32 == 0 {
            return Ok(());
        }
        SetWindowLongW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
        ensure!(
            SetLayeredWindowAttributes(hwnd, 0, (value as u16 * 255 / 100) as u8, LWA_ALPHA) != 0,
            "Could not change Drop Zone opacity"
        );
    }
    Ok(())
}
#[cfg(target_os = "macos")]
pub(super) fn opacity(window: &WebviewWindow, value: u8) -> Result<()> {
    extern "C" {
        fn tb_window_alpha(window: *mut std::ffi::c_void, alpha: f64);
    }
    let w = window.clone();
    window.run_on_main_thread(move || {
        if let Ok(ptr) = w.ns_window() {
            // SAFETY: Access the AppKit object on its owning thread while live.
            unsafe { tb_window_alpha(ptr, f64::from(value) / 100.) }
        }
    })?;
    Ok(())
}
