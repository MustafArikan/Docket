mod codex_live;
mod claude;
mod geometry;
mod live;
mod opencode;
mod state;
mod usage;
mod widget;

use state::WidgetState;
use tauri::Manager;

pub fn run() {
    let linux_wayland =
        cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            widget::report(widget::show_widget(app));
        }))
        .manage(WidgetState::default())
        .invoke_handler(tauri::generate_handler![
            usage::get_codex_usage,
            live::get_live_provider_state,
            live::get_live_provider_settings,
            live::set_live_provider_settings,
            live::answer_live_approval,
            live::compact_live_session,
            live::send_compact_to_terminal,
            widget::get_window_state,
            widget::set_pinned,
            widget::set_always_on_top,
            widget::hide_widget,
            widget::quit_widget
        ])
        .setup(move |app| {
            app.manage(live::LiveProviders::load(app.handle()));
            live::approvals::start_heartbeat();
            if widget::create_tray(app.handle()).is_err() {
                // A missing tray must not strand the window on GNOME/Wayland.
                eprintln!(
                    "Docket: no system tray available; reopen the panel from the app launcher."
                );
            }
            #[cfg(target_os = "linux")]
            if linux_wayland {
                widget::report(widget::bind_window_menu(app.handle()));
            }
            // Autostart passes --hidden: approvals and limits work, the panel stays closed until opened.
            if !std::env::args().any(|arg| arg == "--hidden") {
                widget::show_widget(app.handle())?;
            }
            Ok(())
        })
        .on_window_event(move |window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                widget::report(window.hide());
            }
            tauri::WindowEvent::Focused(focused) => {
                if window.state::<WidgetState>().focus_changed(*focused) && !linux_wayland {
                    widget::report(window.hide());
                }
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("Docket failed to start")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = _event
            {
                widget::report(widget::show_widget(_app));
            }
        });
}
