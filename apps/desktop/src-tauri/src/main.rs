//! Meshly desktop: runs the Meshly runtime in-process (unless one is already
//! running), shows this computer as a display in a native window, and keeps a
//! tray icon so the runtime stays up when the window is closed.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::time::Duration;

use meshly_core::Paths;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const WINDOW: &str = "main";

fn healthy(base: &str) -> bool {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_millis(800))
        .build()
        .get(&format!("{base}/api/health"))
        .call()
        .is_ok()
}

/// Create a one-time pairing code using this machine's admin token.
fn pair_code(base: &str, paths: &Paths) -> Option<String> {
    let token = paths.read_admin_token().ok()??;
    let res: serde_json::Value = ureq::post(&format!("{base}/api/pair/code"))
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(serde_json::json!({}))
        .ok()?
        .into_json()
        .ok()?;
    res.get("code")?.as_str().map(str::to_string)
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(WINDOW) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn main() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("MESHLY_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .try_init();

    tauri::Builder::default()
        .setup(|app| {
            let paths = Paths::resolve()?;
            paths.ensure()?;
            let config = paths.load_config()?;
            let base = format!("http://127.0.0.1:{}", config.port);

            // Reuse a runtime started by the CLI; otherwise run one here.
            if !healthy(&base) {
                let opts = meshly_server::ServeOptions {
                    paths: paths.clone(),
                    port: config.port,
                    network: config.network.clone(),
                    https_port: config.https_port(),
                    tls: config.tls.clone(),
                };
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = meshly_server::run(opts).await {
                        eprintln!("meshly runtime stopped: {e:#}");
                    }
                });
                for _ in 0..50 {
                    if healthy(&base) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }

            // Pair this window as a display (ignored if it is already paired).
            let mut url = format!("http://localhost:{}/", config.port);
            if let Some(code) = pair_code(&base, &paths) {
                url.push_str(&format!("#pair={code}"));
            }
            let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::External(url.parse()?))
                .title("Meshly")
                .inner_size(1100.0, 780.0)
                .min_inner_size(380.0, 520.0)
                .build()?;

            let hide_target = window.clone();
            window.on_window_event(move |event| {
                // Closing the window keeps Meshly running in the tray.
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = hide_target.hide();
                }
            });

            let open = MenuItem::with_id(app, "open", "Open Meshly", true, None::<&str>)?;
            let add = MenuItem::with_id(app, "add", "Add a screen…", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit = MenuItem::with_id(app, "quit", "Quit Meshly", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &add, &sep, &quit])?;

            let mut tray = TrayIconBuilder::with_id("meshly")
                .tooltip("Meshly")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_main(app),
                    "add" => {
                        show_main(app);
                        if let Some(w) = app.get_webview_window(WINDOW) {
                            let _ = w.eval("location.hash = '#/add'");
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Meshly");
}
