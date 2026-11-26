pub fn panel_height(work_area_height: f64) -> f64 {
    (work_area_height - 96.0).clamp(320.0, 760.0)
}

pub fn fits_monitor(
    position: (i32, i32),
    size: (u32, u32),
    monitor_position: (i32, i32),
    monitor_size: (u32, u32),
) -> bool {
    let (x, y) = (i64::from(position.0), i64::from(position.1));
    let (left, top) = (i64::from(monitor_position.0), i64::from(monitor_position.1));
    x >= left
        && y >= top
        && x + i64::from(size.0) <= left + i64::from(monitor_size.0)
        && y + i64::from(size.1) <= top + i64::from(monitor_size.1)
}

pub fn work_area_center(origin: (i32, i32), area: (u32, u32), window: (u32, u32)) -> (i32, i32) {
    (
        origin
            .0
            .saturating_add((area.0.saturating_sub(window.0) / 2) as i32),
        origin
            .1
            .saturating_add((area.1.saturating_sub(window.1) / 2) as i32),
    )
}

#[cfg(test)]
mod tests {
    use super::{fits_monitor, panel_height, work_area_center};

    #[test]
    fn short_work_area_caps_the_panel_height() {
        assert_eq!(panel_height(600.0), 504.0);
        assert_eq!(panel_height(900.0), 760.0);
    }

    #[test]
    fn short_screen_keeps_minimum_window_height() {
        assert_eq!(panel_height(400.0), 320.0);
    }

    #[test]
    fn chosen_visible_position_is_preserved_including_negative_monitor_coordinates() {
        assert!(fits_monitor((100, 100), (416, 760), (0, 0), (1920, 1080)));
        assert!(fits_monitor(
            (-1800, 100),
            (416, 760),
            (-1920, 0),
            (1920, 1080)
        ));
    }

    #[test]
    fn unplugged_or_clipped_monitor_position_requires_recovery() {
        assert!(!fits_monitor(
            (-1800, 100),
            (416, 760),
            (0, 0),
            (1920, 1080)
        ));
        assert!(!fits_monitor((1800, 100), (416, 760), (0, 0), (1920, 1080)));
    }

    #[test]
    fn recovery_centers_in_the_inset_work_area() {
        let origin = (-1920, 40);
        let area = (1920, 960);
        let window = (416, 760);
        assert!(!fits_monitor((-1800, 0), window, origin, area));
        let position = work_area_center(origin, area, window);
        assert_eq!(position, (-1168, 140));
        assert!(fits_monitor(position, window, origin, area));
    }
}
