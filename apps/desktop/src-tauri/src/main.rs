//! Spire desktop app backend.
//!
//! The UI is a client of the Spire background service's authenticated local
//! API (http://127.0.0.1:<api_port>). This process never performs DNS or
//! filtering itself; closing the window leaves the service running.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

struct ApiClient {
    base: String,
    token: String,
}

fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("SPIRE_DATA_DIR") {
        return PathBuf::from(d);
    }
    #[cfg(target_os = "macos")]
    {
        PathBuf::from("/Library/Application Support/Spire")
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("C:/ProgramData"))
            .join("Spire")
    }
    #[cfg(target_os = "linux")]
    {
        PathBuf::from("/var/lib/spire")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        std::env::var("HOME")
            .map(|h| PathBuf::from(h).join(".spire"))
            .unwrap_or_else(|_| PathBuf::from(".spire"))
    }
}

fn api_port() -> u16 {
    // Read persisted settings if present; default matches service.
    let db = data_dir().join("spire.db");
    let _ = db; // port lives in SQLite; default is fine for v1
    47821
}

fn read_token() -> Result<String, String> {
    let path = data_dir().join("api_token");
    std::fs::read_to_string(&path)
        .map(|s| s.trim().to_string())
        .map_err(|e| format!("cannot read API token at {}: {e}", path.display()))
}

fn client() -> Result<ApiClient, String> {
    Ok(ApiClient {
        base: format!("http://127.0.0.1:{}", api_port()),
        token: read_token()?,
    })
}

async fn api_request(method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let c = client()?;
    let url = format!("{}{}", c.base, path);
    let http = reqwest::Client::new();
    let mut req = match method {
        "GET" => http.get(&url),
        "POST" => http.post(&url),
        "PUT" => http.put(&url),
        "DELETE" => http.delete(&url),
        _ => return Err("bad method".into()),
    };
    req = req.header("Authorization", format!("Bearer {}", c.token));
    if let Some(b) = body {
        req = req.json(&b);
    }
    let resp = req.send().await.map_err(|e| {
        if e.is_connect() {
            "Spire service is not running. Start it and try again.".to_string()
        } else {
            e.to_string()
        }
    })?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("API {}: {}", status, text));
    }
    if text.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| format!("bad JSON: {e}"))
}

// ---------- Tauri commands ----------

#[tauri::command]
async fn api_get(path: String) -> Result<Value, String> {
    api_request("GET", &path, None).await
}

#[tauri::command]
async fn api_post(path: String, body: Option<Value>) -> Result<Value, String> {
    api_request("POST", &path, body).await
}

#[tauri::command]
async fn api_put(path: String, body: Value) -> Result<Value, String> {
    api_request("PUT", &path, Some(body)).await
}

#[tauri::command]
async fn api_delete(path: String) -> Result<Value, String> {
    api_request("DELETE", &path, None).await
}

#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
fn data_dir_path() -> String {
    data_dir().display().to_string()
}

/// Ensure the Spire service is running; if not, attempt to start it via the
/// platform service manager (launchd/systemd/sc.exe).
#[tauri::command]
async fn ensure_service() -> Result<bool, String> {
    // Cheap check: is the API reachable?
    if api_request("GET", "/v1/health", None).await.is_ok() {
        return Ok(true);
    }
    start_service().await
}

async fn start_service() -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    {
        let _ = tokio::process::Command::new("launchctl")
            .args(["load", "/Library/LaunchDaemons/com.spire.service.plist"])
            .output()
            .await;
        let _ = tokio::process::Command::new("launchctl")
            .args(["kickstart", "-k", "system/com.spire.service"])
            .output()
            .await;
    }
    #[cfg(target_os = "linux")]
    {
        let _ = tokio::process::Command::new("systemctl")
            .args(["start", "spire.service"])
            .output()
            .await;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = tokio::process::Command::new("sc.exe")
            .args(["start", "Spire"])
            .output()
            .await;
    }
    // Poll for health.
    for _ in 0..30 {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if api_request("GET", "/v1/health", None).await.is_ok() {
            return Ok(true);
        }
    }
    Ok(false)
}

// ---------- tray ----------

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Spire", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Toggle Protection", true, None::<&str>)?;
    let activity = MenuItem::with_id(app, "activity", "Activity", true, None::<&str>)?;
    let lists = MenuItem::with_id(app, "lists", "Protection Lists", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Spire", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &toggle, &activity, &lists, &settings, &quit])?;

    // macOS menu bar uses a dedicated monochrome template icon (adapts to
    // light/dark menu bar); other platforms use the full-color app icon.
    #[cfg(target_os = "macos")]
    let tray_icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png")).ok();
    #[cfg(not(target_os = "macos"))]
    let tray_icon = app.default_window_icon().cloned();

    let mut tray = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Spire — DNS protection");
    #[cfg(target_os = "macos")]
    if let Some(icon) = tray_icon {
        tray = tray.icon_templated(icon);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(icon) = tray_icon {
        tray = tray.icon(icon);
    }
    tray.on_menu_event(|app, event| match event.id.as_ref() {
        "open" => show_main_window(app),
        "toggle" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = api_request("GET", "/v1/protection", None).await;
                // Toggle based on current state.
                if let Ok(v) = api_request("GET", "/v1/protection", None).await {
                    let enabled = v.get("enabled").and_then(|e| e.as_bool()).unwrap_or(false);
                    let _ = api_request(
                        "POST",
                        "/v1/protection",
                        Some(serde_json::json!({ "enabled": !enabled })),
                    )
                    .await;
                    let _ = app.emit("protection-changed", !enabled);
                }
            });
        }
        "activity" => {
            show_main_window(app);
            let _ = app.emit("navigate", "activity");
        }
        "lists" => {
            show_main_window(app);
            let _ = app.emit("navigate", "lists");
        }
        "settings" => {
            show_main_window(app);
            let _ = app.emit("navigate", "settings");
        }
        "quit" => {
            // Quitting the UI does NOT stop the background service.
            app.exit(0);
        }
        _ => {}
    })
    .build(app)?;
    let _ = tray;
    Ok(())
}

fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(Mutex::new(ApiClient {
            base: String::new(),
            token: String::new(),
        }))
        .invoke_handler(tauri::generate_handler![
            api_get,
            api_post,
            api_put,
            api_delete,
            app_version,
            data_dir_path,
            ensure_service
        ])
        .setup(|app| {
            build_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window hides it; protection keeps running.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Spire");
}
