mod geometry;
mod state;
mod widget;

use state::WidgetState;
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            widget::report(widget::show_widget(app));
        }))
        .manage(WidgetState::default())
        .invoke_handler(tauri::generate_handler![
            widget::get_window_state,
            widget::set_pinned,
            widget::set_always_on_top,
            widget::hide_widget,
            widget::quit_widget
        ])
        .setup(|app| {
            if widget::create_tray(app.handle()).is_err() {
                // A missing tray must not strand the window on GNOME/Wayland.
                eprintln!("Docket: tepsi kullanılamıyor; uygulama başlatıcıdan yeniden açılabilir.");
            }
            widget::show_widget(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                widget::report(window.hide());
            }
            tauri::WindowEvent::Focused(focused) => {
                if window.state::<WidgetState>().focus_changed(*focused) {
                    widget::report(window.hide());
                }
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("Docket başlatılamadı");
}
