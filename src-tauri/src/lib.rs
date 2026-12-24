mod diagnostics;
mod platform;
mod runtime;
mod settings;
mod snapshot;

use runtime::{
    clipboard, initial_snapshot, net, permissions_view, Command, CommandEnvelope, Event, Runtime,
    SettingsPatchInput,
};
use serde::Deserialize;
use settings::Store;
use snapshot::{Snapshot, SNAPSHOT_EVENT};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

pub struct AppState {
    events: UnboundedSender<Event>,
    snapshot: Arc<RwLock<Snapshot>>,
}

async fn dispatch(state: &AppState, command: Command) -> Result<Snapshot, String> {
    let (reply_tx, reply_rx) = oneshot::channel();
    state
        .events
        .send(Event::Ui(CommandEnvelope {
            command,
            reply: Some(reply_tx),
        }))
        .map_err(|_| "runtime non disponibile".to_string())?;
    match tokio::time::timeout(Duration::from_secs(3), reply_rx).await {
        Ok(Ok(snapshot)) => Ok(snapshot),
        _ => state
            .snapshot
            .read()
            .map(|snapshot| snapshot.clone())
            .map_err(|_| "stato non disponibile".to_string()),
    }
}

#[tauri::command]
async fn glide_get_snapshot(state: State<'_, AppState>) -> Result<Snapshot, String> {
    state
        .snapshot
        .read()
        .map(|snapshot| snapshot.clone())
        .map_err(|_| "stato non disponibile".to_string())
}

#[tauri::command]
async fn glide_start_search(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::StartSearch).await
}

#[tauri::command]
async fn glide_stop_search(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::StopSearch).await
}

#[tauri::command]
async fn glide_pair_with(state: State<'_, AppState>, device_id: String) -> Result<Snapshot, String> {
    dispatch(&state, Command::PairWith { device_id }).await
}

#[tauri::command]
async fn glide_respond_pairing(
    state: State<'_, AppState>,
    invite_id: String,
    decision: String,
) -> Result<Snapshot, String> {
    dispatch(&state, Command::RespondPairing { invite_id, decision }).await
}

#[tauri::command]
async fn glide_cancel_pairing(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::CancelPairing).await
}

/// Starts a native drag of Glide.app so it can be dropped into the Privacy list.
#[tauri::command]
fn glide_drag_app(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let bundle = exe.ancestors().nth(3).map(|p| p.to_path_buf()).ok_or("bundle not found")?;
        if bundle.extension().and_then(|e| e.to_str()) != Some("app") {
            return Err("not running from an app bundle".into());
        }
        let icon = bundle.join("Contents/Resources/icon.icns");
        drag::start_drag(
            &window,
            drag::DragItem::Files(vec![bundle]),
            drag::Image::File(icon),
            |_, _| {},
            Default::default(),
        )
        .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Ok(())
    }
}

#[tauri::command]
async fn glide_open_permission_settings(kind: String) -> Result<(), String> {
    crate::platform::request_permission(&kind);
    crate::platform::open_privacy_settings(&kind);
    Ok(())
}

#[tauri::command]
async fn glide_refresh_permissions(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::RefreshPermissions).await
}

#[tauri::command]
async fn glide_cancel_permissions(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::CancelPermissions).await
}

#[tauri::command]
fn glide_restart(app: AppHandle) -> Result<(), String> {
    crate::platform::shutdown();
    app.restart();
}

#[tauri::command]
async fn glide_set_layout(
    state: State<'_, AppState>,
    device_id: String,
    x: f64,
    y: f64,
) -> Result<Snapshot, String> {
    dispatch(&state, Command::SetLayout { device_id, x, y }).await
}

#[tauri::command]
async fn glide_reset_layout(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::ResetLayout).await
}

#[tauri::command]
async fn glide_browse(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::Browse).await
}

#[tauri::command]
async fn glide_close_browse(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::CloseBrowse).await
}

#[tauri::command]
async fn glide_start_remote(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::StartRemote).await
}

#[tauri::command]
async fn glide_pause_remote(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::PauseRemote).await
}

#[tauri::command]
async fn glide_resume_remote(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::ResumeRemote).await
}

#[tauri::command]
async fn glide_end_session(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::EndSession).await
}

#[tauri::command]
async fn glide_retry_now(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::RetryNow).await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsPatchView {
    device_name: Option<String>,
    clipboard_sync: Option<bool>,
    launch_at_login: Option<bool>,
    gestures_enabled: Option<bool>,
    language: Option<String>,
}

#[tauri::command]
async fn glide_update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: SettingsPatchView,
) -> Result<Snapshot, String> {
    if let Some(enabled) = patch.launch_at_login {
        let autolaunch = app.autolaunch();
        if let Err(err) = if enabled {
            autolaunch.enable()
        } else {
            autolaunch.disable()
        } {
            return Err(format!("Impossibile aggiornare l'avvio automatico: {err}"));
        }
    }
    dispatch(
        &state,
        Command::UpdateSettings {
            patch: SettingsPatchInput {
                device_name: patch.device_name,
                clipboard_sync: patch.clipboard_sync,
                launch_at_login: patch.launch_at_login,
                gestures_enabled: patch.gestures_enabled,
                language: patch.language,
            },
        },
    )
    .await
}

#[tauri::command]
async fn glide_update_download(state: State<'_, AppState>, version: String) -> Result<Snapshot, String> {
    let status = runtime::updates::glide_update_status();
    if status.available.as_deref() != Some(&version) || status.downloading || status.restarting {
        return Err("Update status changed".into());
    }
    dispatch(&state, Command::DownloadUpdate(version)).await
}

#[tauri::command]
async fn glide_update_restart(state: State<'_, AppState>, version: String) -> Result<Snapshot, String> {
    let status = runtime::updates::glide_update_status();
    if cfg!(debug_assertions) || status.ready.as_deref() != Some(&version) || status.downloading || status.restarting {
        return Err("Update status changed".into());
    }
    dispatch(&state, Command::InstallUpdate(version)).await
}

#[tauri::command]
async fn glide_forget_device(
    state: State<'_, AppState>,
    device_id: String,
) -> Result<Snapshot, String> {
    dispatch(&state, Command::ForgetDevice { device_id }).await
}

#[tauri::command]
async fn glide_allow_control(
    state: State<'_, AppState>,
    device_id: String,
) -> Result<Snapshot, String> {
    dispatch(&state, Command::AllowControl { device_id }).await
}

#[tauri::command]
async fn glide_dismiss_notice(state: State<'_, AppState>, id: String) -> Result<Snapshot, String> {
    dispatch(&state, Command::DismissNotice { id }).await
}

#[tauri::command]
async fn glide_dismiss_error(state: State<'_, AppState>) -> Result<Snapshot, String> {
    dispatch(&state, Command::DismissError).await
}

#[tauri::command]
async fn glide_quit(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let _ = dispatch(&state, Command::Shutdown).await;
    app.exit(0);
    Ok(())
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Resolves a stored language preference to "it" or "en". "system" reads the
/// locale environment; unknown settings fall back to Italian.
pub fn effective_language(preference: &str) -> &'static str {
    match preference {
        "it" => "it",
        "en" => "en",
        _ => {
            for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
                let value = std::env::var(key).unwrap_or_default().to_ascii_lowercase();
                if value.starts_with("it") {
                    return "it";
                }
                if value.starts_with("en") {
                    return "en";
                }
            }
            "it"
        }
    }
}

fn tray_menu(app: &AppHandle, language: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let (show_text, quit_text) = if language == "en" {
        ("Open Glide", "Quit Glide")
    } else {
        ("Apri Glide", "Esci da Glide")
    };
    let show = MenuItem::with_id(app, "tray-show", show_text, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "tray-quit", quit_text, true, None::<&str>)?;
    Menu::with_items(app, &[&show, &quit])
}

/// Re-labels the tray menu after a language change from the settings screen.
pub fn refresh_tray_language(app: &AppHandle, preference: &str) {
    let language = effective_language(preference);
    if let Ok(menu) = tray_menu(app, language) {
        if let Some(tray) = app.tray_by_id("glide-tray") {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

fn build_tray(app: &AppHandle, preference: &str) -> tauri::Result<()> {
    let menu = tray_menu(app, effective_language(preference))?;
    let tray_icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;
    let builder = TrayIconBuilder::with_id("glide-tray")
        .tooltip("Glide")
        .icon_templated(tray_icon)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray-show" => show_main(app),
            "tray-quit" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app.state::<AppState>();
                    let _ = dispatch(&state, Command::Shutdown).await;
                    app.exit(0);
                });
            }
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
    builder.build(app)?;
    Ok(())
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    if std::env::var("GLIDE_ALLOW_MULTI_INSTANCE").ok().as_deref() != Some("1") {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }));
    }

    builder
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            let handle = app.handle().clone();
            let dir = glide_net::default_data_dir();
            glide_net::identity::ensure_private_dir(&dir).map_err(|e| e.to_string())?;
            diagnostics::start(&dir);
            let identity =
                glide_net::Identity::load_or_create(&dir).map_err(|e| e.to_string())?;
            let store = Store::load(&dir);
            let model = snapshot::machine_model();
            let shared_name = Arc::new(RwLock::new(store.settings.device_name.clone()));
            let permissions = permissions_view();
            let initial = initial_snapshot(&identity, &store, &model, permissions);
            let cache = Arc::new(RwLock::new(initial));
            let (events_tx, events_rx) = tokio::sync::mpsc::unbounded_channel();

            let input_tx = events_tx.clone();
            crate::platform::set_callback(move |event| {
                let _ = input_tx.send(Event::Input(event));
            });
            crate::platform::install_tap();

            app.manage(AppState {
                events: events_tx.clone(),
                snapshot: cache.clone(),
            });
            build_tray(&handle, &store.settings.language)?;

            let events_for_init = events_tx.clone();
            let cache_for_init = cache.clone();
            tauri::async_runtime::spawn(async move {
                let std_listener = match std::net::TcpListener::bind(("0.0.0.0", 0)) {
                    Ok(listener) => listener,
                    Err(err) => {
                        diagnostics::record("listener failed");
                        eprintln!("glide: impossibile aprire la porta di ascolto: {err}");
                        return;
                    }
                };
                let _ = std_listener.set_nonblocking(true);
                let tcp_port = std_listener.local_addr().map(|addr| addr.port()).unwrap_or(0);
                let listener = match tokio::net::TcpListener::from_std(std_listener) {
                    Ok(listener) => listener,
                    Err(err) => {
                        diagnostics::record("listener failed");
                        eprintln!("glide: listener non valido: {err}");
                        return;
                    }
                };
                let clipboard_shared = clipboard::spawn(handle.clone(), events_for_init.clone());
                let screen = crate::platform::screen_info();
                let runtime = Runtime::new(
                    handle.clone(),
                    dir,
                    identity.clone(),
                    store,
                    model,
                    shared_name.clone(),
                    events_for_init.clone(),
                    clipboard_shared,
                    cache_for_init,
                    tcp_port,
                );
                let local_hello = net::LocalHello {
                    mode: glide_core::HelloMode::Session,
                    device_id: identity.device_id.clone(),
                    name: shared_name,
                    model: snapshot::machine_model(),
                    platform: snapshot::local_platform(),
                    width: screen.width.max(1) as u32,
                    height: screen.height.max(1) as u32,
                    monitors: glide_core::sanitize_monitors(
                        &crate::platform::monitors(),
                        screen.width.max(1) as u32,
                        screen.height.max(1) as u32,
                    ),
                    cert_der: identity.cert_der.clone(),
                    tcp_port,
                };
                net::spawn_accept_loop(listener, identity, local_hello, events_for_init);
                runtime.run(events_rx).await;
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            runtime::updates::glide_update_status,
            runtime::updates::glide_open_logs,
            glide_get_snapshot,
            glide_start_search,
            glide_stop_search,
            glide_pair_with,
            glide_respond_pairing,
            glide_cancel_pairing,
            glide_open_permission_settings,
            glide_drag_app,
            glide_refresh_permissions,
            glide_cancel_permissions,
            glide_restart,
            glide_set_layout,
            glide_reset_layout,
            glide_browse,
            glide_close_browse,
            glide_start_remote,
            glide_pause_remote,
            glide_resume_remote,
            glide_end_session,
            glide_retry_now,
            glide_update_settings,
            glide_update_download,
            glide_update_restart,
            glide_forget_device,
            glide_allow_control,
            glide_dismiss_notice,
            glide_dismiss_error,
            glide_quit,
        ])
        .build(tauri::generate_context!())
        .expect("errore durante la build di Glide")
        .run(|app, event| match event {
            tauri::RunEvent::Exit => {
                crate::platform::shutdown();
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => {
                show_main(app);
            }
            _ => {}
        });
}

#[allow(dead_code)]
fn _keep_event_name_used() -> &'static str {
    SNAPSHOT_EVENT
}
