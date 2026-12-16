#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[tauri::command]
fn check_setup() -> &'static str {
    "Desktop check passed"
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
    let builder = tauri::Builder::default();
    #[cfg(feature = "native-smoke")]
    let builder = builder
        .invoke_handler(tauri::generate_handler![check_setup, finish_smoke])
        .on_page_load(|window, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                window.eval(include_str!("../../tests/native.js")).unwrap();
            }
        });
    #[cfg(not(feature = "native-smoke"))]
    let builder = builder.invoke_handler(tauri::generate_handler![check_setup]);

    builder
        .run(tauri::generate_context!())
        .expect("Tauri failed");
}

#[cfg(test)]
mod tests {
    #[test]
    fn setup_response_matches_ui() {
        assert_eq!(super::check_setup(), "Desktop check passed");
    }
}
