use crate::{
    geometry::{fits_monitor, panel_height, work_area_center},
    state::WidgetState,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, LogicalSize, Manager, PhysicalPosition, State,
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
            let work_area = monitor.work_area();
            fits_monitor(
                (position.x, position.y),
                (size.width, size.height),
                (work_area.position.x, work_area.position.y),
                (work_area.size.width, work_area.size.height),
            )
        }),
        _ => false,
    };
    // Keep the chosen location; recover it only if a display change made it inaccessible.
    if !position_visible {
        let monitor = window
            .current_monitor()
            .ok()
            .flatten()
            .or_else(|| window.primary_monitor().ok().flatten());
        if let Some(monitor) = monitor {
            let area = monitor.work_area();
            let scale = monitor.scale_factor();
            let existing = window
                .inner_size()?
                .to_logical::<f64>(window.scale_factor()?);
            let size = LogicalSize::new(
                existing.width,
                existing
                    .height
                    .min(panel_height(f64::from(area.size.height) / scale)),
            );
            let target_size = size.to_physical::<u32>(scale);
            let (x, y) = work_area_center(
                (area.position.x, area.position.y),
                (area.size.width, area.size.height),
                (target_size.width, target_size.height),
            );
            report(window.set_position(PhysicalPosition::new(x, y)));
            report(window.set_size(size));
        } else {
            report(window.center());
        }
    }
    window.show()?;
    report(window.set_focus());
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn bind_window_menu(app: &AppHandle) -> tauri::Result<()> {
    use webkit2gtk::{HitTestResultExt, WebViewExt};

    let window = app
        .get_webview_window("main")
        .ok_or(tauri::Error::WebviewNotFound)?;
    window.with_webview(|webview| {
        webview.inner().connect_context_menu(|_, _, event, hit| {
            if !event.triggers_context_menu()
                || hit.context_is_editable()
                || hit.context_is_selection()
                || hit.context_is_link()
            {
                return false;
            }
            // Wayland needs the original button event to open the compositor menu.
            event.window().is_some_and(|window| {
                window.toplevel().show_window_menu(&mut event.clone())
            })
        });
    })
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
