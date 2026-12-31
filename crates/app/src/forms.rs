//! Registry of single-line text fields so page render code can look them up by
//! a stable key while all persistent values live in the launcher settings.

use gpui_base::input::{InputEvent, InputState};
use gpui_kit::gpui::{App, AppContext, Context, Entity, Subscription, Window};
use std::collections::HashMap;

pub const FIELDS: &[(&str, &str)] = &[
    ("acct_authlib_name", ""),
    ("acct_authlib_url", ""),
    ("acct_authlib_user", ""),
    ("acct_authlib_pass", ""),
    ("acct_authlib_injector", ""),
    ("acct_skin_path", ""),
    ("acct_offline_name", ""),
    ("acct_offline_uuid", ""),
    ("inst_search", ""),
    ("folder_name", ""),
    ("folder_path", ""),
    ("inst_new_name", ""),
    ("inst_new_version", ""),
    ("manage_search", ""),
    ("content_add_path", ""),
    ("world_import_path", ""),
    ("world_backup_name", ""),
    ("schem_folder", ""),
    ("schem_move_target", ""),
    // No InputState placeholder here: the TextField label already stands in
    // for it at rest, and showing both overlaps into garbled text (P0-2).
    ("download_search", ""),
    ("search_game_version", ""),
    ("search_category", ""),
    ("modpack_path", ""),
    ("detail_game_version", ""),
    ("detail_loader", ""),
    ("nbt_path", ""),
    ("nbt_tag_path", ""),
    ("nbt_tag_value", ""),
    ("server_name", ""),
    ("server_address", ""),
    ("preset_name", ""),
    ("update_path", ""),
    ("rename_name", ""),
    ("export_path", ""),
    ("screenshot_bg_path", ""),
    ("color_picker_hex", ""),
    ("settings_bg_image", ""),
    ("settings_opacity", ""),
    ("settings_font", ""),
    ("settings_log_font", ""),
    ("settings_theme_pack", ""),
    ("settings_export_theme", ""),
    ("settings_mirror", ""),
    ("settings_cache", ""),
    ("settings_proxy_host", ""),
    ("settings_proxy_port", ""),
    ("settings_proxy_user", ""),
    ("settings_proxy_pass", ""),
    ("settings_java_add", ""),
    ("settings_export_logs", ""),
    ("log_export_path", ""),
    ("local_installer_path", ""),
    ("nbt_search", ""),
    ("web_url", ""),
    ("game_memory_mb", ""),
    ("game_min_memory", ""),
    ("game_metaspace", ""),
    ("game_natives_dir", ""),
    ("game_window_w", ""),
    ("game_window_h", ""),
    ("game_language", ""),
    ("game_jvm_args", ""),
    ("game_args", ""),
    ("game_env", ""),
    ("game_pre_cmd", ""),
    ("game_post_cmd", ""),
    ("game_wrapper", ""),
    ("game_run_path", ""),
    ("game_renderer", ""),
    ("game_quick_play", ""),
    ("inst_icon_path", ""),
    ("world_export_path", ""),
    ("world_copy_name", ""),
    ("datapack_path", ""),
];

pub struct TextInputs {
    fields: HashMap<&'static str, Entity<InputState>>,
    _subscriptions: Vec<Subscription>,
}

impl TextInputs {
    pub fn new(window: &mut Window, cx: &mut Context<crate::app::AppView>) -> Self {
        let mut fields = HashMap::new();
        let mut subscriptions = Vec::new();
        for (key, placeholder) in FIELDS {
            let input = cx.new(|cx| {
                let mut state = InputState::new(window, cx);
                if !placeholder.is_empty() {
                    state = state.placeholder(*placeholder);
                }
                state
            });
            let subscription_key = *key;
            subscriptions.push(cx.subscribe_in(
                &input,
                window,
                move |this: &mut crate::app::AppView, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.on_settings_input_changed(subscription_key, window, cx);
                        cx.notify();
                    } else if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        this.on_settings_input_committed(subscription_key, window, cx);
                        cx.notify();
                    }
                },
            ));
            fields.insert(*key, input);
        }
        Self {
            fields,
            _subscriptions: subscriptions,
        }
    }

    pub fn entity(&self, key: &str) -> &Entity<InputState> {
        self.fields
            .get(key)
            .unwrap_or_else(|| panic!("unknown text field key: {key}"))
    }

    pub fn text(&self, key: &str, cx: &App) -> String {
        self.entity(key).read(cx).value().to_string()
    }

    pub fn set(&self, key: &str, value: impl Into<String>, window: &mut Window, cx: &mut App) {
        let value = value.into();
        self.entity(key)
            .update(cx, |state, cx| state.set_value(value, window, cx));
    }

    pub fn clear(&self, key: &str, window: &mut Window, cx: &mut App) {
        self.set(key, "", window, cx);
    }
}
