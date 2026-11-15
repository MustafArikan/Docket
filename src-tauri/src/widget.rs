use crate::{
    geometry::{fits_monitor, panel_height},
    state::WidgetState,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, LogicalSize, Manager, State,
};

pub fn report(result: tauri::Result<()>) {
    if let Err(error) = result {
        eprintln!("Docket pencere işlemi başarısız: {error}");
    }
}

pub fn show_widget(app: &AppHandle) -> tauri::Result<()> {
    let window = app
        .get_webview_window("main")
        .ok_or(tauri::Error::WebviewNotFound)?;
    report(window.unminimize());

    let position_visible = match (
        window.outer_position(),
        window.outer_size(),
        window.available_monitors(),
    ) {
        (Ok(position), Ok(size), Ok(monitors)) => monitors.iter().any(|monitor| {
            fits_monitor(
                (position.x, position.y),
                (size.width, size.height),
                (monitor.position().x, monitor.position().y),
                (monitor.size().width, monitor.size().height),
            )
        }),
        _ => false,
    };
    // Keep the chosen location; recover it only if a display change made it inaccessible.
    if !position_visible {
        let logical_height =
            |monitor: tauri::Monitor| monitor.size().height as f64 / monitor.scale_factor();
        let current = window.current_monitor().ok().flatten().map(logical_height);
        let primary = window.primary_monitor().ok().flatten().map(logical_height);
        if let Some(height) = panel_height(current, primary) {
            let existing_height = window.inner_size()?.height as f64 / window.scale_factor()?;
            report(window.set_size(LogicalSize::new(416.0, existing_height.min(height))));
        }
        report(window.center());
    }
    window.show()?;
    report(window.set_focus());
    Ok(())
}

pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Widget’ı aç", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide", "Gizle", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Çıkış", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &hide, &quit])?;
    let mut tray = TrayIconBuilder::with_id("docket-tray")
        .tooltip("Docket · örnek görünüm")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => report(show_widget(app)),
            "hide" => {
                if let Some(window) = app.get_webview_window("main") {
                    report(window.hide());
                }
            }
            "quit" => app.exit(0),
            _ => {}
        });

    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }

    #[cfg(target_os = "windows")]
    let tray = tray
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                report(show_widget(tray.app_handle()));
            }
        });

    tray.build(app)?;
    Ok(())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowState {
    pinned: bool,
    always_on_top: bool,
    can_always_on_top: bool,
}

#[tauri::command]
pub fn get_window_state(state: State<'_, WidgetState>) -> WindowState {
    WindowState {
        pinned: state.is_pinned(),
        always_on_top: state.is_always_on_top(),
        can_always_on_top: cfg!(target_os = "windows"),
    }
}

#[tauri::command]
pub fn set_pinned(
    pinned: bool,
    window: tauri::WebviewWindow,
    state: State<'_, WidgetState>,
) -> Result<bool, String> {
    let previous = state.is_pinned();
    state.set_pinned(pinned);
    if let Err(error) = window.set_resizable(!pinned) {
        state.set_pinned(previous);
        return Err(error.to_string());
    }
    Ok(pinned)
}

#[tauri::command]
pub fn set_always_on_top(
    enabled: bool,
    window: tauri::WebviewWindow,
    state: State<'_, WidgetState>,
) -> Result<bool, String> {
    if !cfg!(target_os = "windows") {
        return Err("Bu platformda üstte gösterme henüz doğrulanmadı.".into());
    }
    let previous = state.is_always_on_top();
    state.set_always_on_top(enabled);
    if let Err(error) = window.set_always_on_top(enabled) {
        state.set_always_on_top(previous);
        return Err(error.to_string());
    }
    Ok(enabled)
}

#[tauri::command]
pub fn hide_widget(window: tauri::WebviewWindow) -> Result<(), String> {
    window.hide().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn quit_widget(app: AppHandle) {
    app.exit(0);
}
