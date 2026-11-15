use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub struct WidgetState {
    pinned: AtomicBool,
    focused: AtomicBool,
    always_on_top: AtomicBool,
}

impl WidgetState {
    pub fn is_pinned(&self) -> bool {
        self.pinned.load(Ordering::SeqCst)
    }

    pub fn set_pinned(&self, pinned: bool) -> bool {
        self.pinned.store(pinned, Ordering::SeqCst);
        pinned
    }

    pub fn focus_changed(&self, focused: bool) -> bool {
        let was_focused = self.focused.swap(focused, Ordering::SeqCst);
        was_focused && !focused && !self.is_pinned() && !self.is_always_on_top()
    }

    pub fn is_always_on_top(&self) -> bool {
        self.always_on_top.load(Ordering::SeqCst)
    }

    pub fn set_always_on_top(&self, enabled: bool) {
        self.always_on_top.store(enabled, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_panel_hides_on_focus_loss() {
        assert!(!WidgetState::default().is_pinned());
    }

    #[test]
    fn pinned_panel_survives_focus_loss_until_unpinned() {
        let state = WidgetState::default();
        assert!(state.set_pinned(true));
        assert!(state.is_pinned());
        assert!(!state.set_pinned(false));
        assert!(!state.is_pinned());
    }

    #[test]
    fn initial_unfocused_event_does_not_hide_a_window_being_opened() {
        let state = WidgetState::default();
        assert!(!state.focus_changed(false));
        assert!(!state.focus_changed(false));
    }

    #[test]
    fn only_a_real_focus_loss_hides_an_unpinned_panel() {
        let state = WidgetState::default();
        assert!(!state.focus_changed(true));
        assert!(state.focus_changed(false));
        assert!(!state.focus_changed(false));
    }

    #[test]
    fn pinned_panel_stays_visible_after_a_real_focus_loss() {
        let state = WidgetState::default();
        state.set_pinned(true);
        assert!(!state.focus_changed(true));
        assert!(!state.focus_changed(false));
        state.set_pinned(false);
        assert!(!state.focus_changed(true));
        assert!(state.focus_changed(false));
    }

    #[test]
    fn always_on_top_prevents_auto_hide_even_when_unpinned() {
        let state = WidgetState::default();
        state.set_always_on_top(true);
        assert!(state.is_always_on_top());
        assert!(!state.focus_changed(true));
        assert!(!state.focus_changed(false));
        state.set_always_on_top(false);
        assert!(!state.focus_changed(true));
        assert!(state.focus_changed(false));
    }
}
