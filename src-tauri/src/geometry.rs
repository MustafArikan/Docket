pub fn panel_height(current: Option<f64>, primary: Option<f64>) -> Option<f64> {
    current
        .or(primary)
        .map(|height| (height - 96.0).clamp(320.0, 760.0))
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

#[cfg(test)]
mod tests {
    use super::{fits_monitor, panel_height};

    #[test]
    fn short_current_monitor_takes_priority_over_tall_primary() {
        assert_eq!(panel_height(Some(600.0), Some(1080.0)), Some(504.0));
    }

    #[test]
    fn missing_current_monitor_uses_primary() {
        assert_eq!(panel_height(None, Some(900.0)), Some(760.0));
        assert_eq!(panel_height(None, None), None);
    }

    #[test]
    fn short_screen_keeps_minimum_window_height() {
        assert_eq!(panel_height(Some(400.0), None), Some(320.0));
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
}
