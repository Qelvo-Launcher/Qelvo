//! Application shell: theme synchronisation only.
//! Navigation rendering lives in `app.rs` (collapsed rail on home,
//! expanded Material You list panel on other pages); per-page sidebar
//! models were removed with the old sidebar layout.

use crate::app::AppView;
use crate::theme;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;

impl AppView {
    /// Keep the Material component theme in sync with settings and the system
    /// appearance. Transitions are advanced with the library motion tokens;
    /// frames are only requested while a transition is running.
    pub fn sync_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sys = theme::system_dark(cx);
        if sys != self.system_dark {
            self.system_dark = sys;
        }
        let key = self.theme_key();
        let scheme = theme::scheme_for(&self.settings.appearance, self.system_dark);
        let scale = self.settings.appearance.text_scale.clamp(0.5, 2.0);
        if self.applied_theme_key.as_ref() != Some(&key) {
            theme::init_component_theme(scheme, scale, cx);
            theme::apply_motion(&self.settings.appearance, cx);
            self.applied_theme_key = Some(key);
            self.pending_theme_frame = false;
        }
        let running = theme::advance_component_theme(scheme, scale, window, cx);
        if running && !self.pending_theme_frame {
            self.pending_theme_frame = true;
            let view = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.pending_theme_frame = false;
                    this.sync_theme(window, cx);
                    cx.notify();
                });
            });
        }
    }
}
