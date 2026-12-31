//! Hidden self-consumed helper module for the global game-settings preset
//! editor. Kept separate from the general settings page so each file stays
//! focused and reviewable.

use crate::app::{AppView, symbol};
use crate::components::{
    SettingOption, dropdown_row, expandable_row, section_group, set_settings_open, switch_row,
    toggle_settings_open,
};
use crate::pages::manage::{
    format_env, graphics_api_description, graphics_label, parse_env, parse_list,
    priority_description, priority_label, visibility_label, window_mode_label,
};
use crate::pages::{BrowseRequest, browse_button_for, text_field};
use crate::t;
use crate::theme;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::settings::{
    GameSettings, GraphicsApi, JavaSelection, LauncherVisibility, MemorySetting, ProcessPriority,
    QuickPlayConfig, WindowMode,
};
use std::path::PathBuf;

impl AppView {
    pub(super) fn prefill_game_settings(
        &self,
        gs: &GameSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let memory = match &gs.memory {
            MemorySetting::Manual(mb) => mb.to_string(),
            MemorySetting::Auto => String::new(),
        };
        self.inputs.set("game_memory_mb", memory, window, cx);
        self.inputs.set(
            "game_min_memory",
            gs.min_memory_mb.map(|v| v.to_string()).unwrap_or_default(),
            window,
            cx,
        );
        self.inputs.set(
            "game_metaspace",
            gs.metaspace_mb.map(|v| v.to_string()).unwrap_or_default(),
            window,
            cx,
        );
        self.inputs.set(
            "game_natives_dir",
            gs.natives_directory
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            window,
            cx,
        );
        self.inputs
            .set("game_window_w", gs.window.width.to_string(), window, cx);
        self.inputs
            .set("game_window_h", gs.window.height.to_string(), window, cx);
        self.inputs
            .set("game_language", gs.language.clone(), window, cx);
        self.inputs
            .set("game_jvm_args", gs.jvm_args.join(" "), window, cx);
        self.inputs
            .set("game_args", gs.game_args.join(" "), window, cx);
        self.inputs.set("game_env", format_env(&gs.env), window, cx);
        self.inputs.set(
            "game_pre_cmd",
            gs.pre_launch_command.clone().unwrap_or_default(),
            window,
            cx,
        );
        self.inputs.set(
            "game_post_cmd",
            gs.post_exit_command.clone().unwrap_or_default(),
            window,
            cx,
        );
        self.inputs.set(
            "game_wrapper",
            gs.wrapper_command.clone().unwrap_or_default(),
            window,
            cx,
        );
        self.inputs.set(
            "game_run_path",
            gs.run_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            window,
            cx,
        );
        self.inputs
            .set("game_renderer", gs.graphics.renderer.clone(), window, cx);
        let quick = match &gs.quick_play {
            Some(QuickPlayConfig::Singleplayer(v)) => format!("s:{v}"),
            Some(QuickPlayConfig::Multiplayer(v)) => format!("m:{v}"),
            Some(QuickPlayConfig::Realms(v)) => format!("r:{v}"),
            None => String::new(),
        };
        self.inputs.set("game_quick_play", quick, window, cx);
    }

    pub(super) fn apply_global_game_settings(&mut self, announce: bool, cx: &mut Context<Self>) {
        let active_id = self.settings.active_preset_id.clone();
        let Some(mut draft) = self
            .settings
            .presets
            .iter()
            .find(|p| p.id == active_id)
            .map(|p| p.settings.clone())
        else {
            if announce {
                self.set_status(t!("game_settings.active_preset_not_found"), true, cx);
            }
            return;
        };
        let before = draft.clone();
        let mut error: Option<String> = None;
        let memory_text = self.inputs.text("game_memory_mb", cx);
        if matches!(draft.memory, MemorySetting::Manual(_)) {
            match memory_text.trim().parse::<u32>() {
                Ok(v) if (256..=131_072).contains(&v) => draft.memory = MemorySetting::Manual(v),
                _ => error = Some(t!("game_settings.memory_must_be_an_integer_between")),
            }
        }
        let parse_optional = |text: String| -> Result<Option<u32>, String> {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            match trimmed.parse::<u32>() {
                Ok(v) if v <= 1_048_576 => Ok(Some(v)),
                _ => Err(t!("game_settings.optional_memory_invalid")),
            }
        };
        match parse_optional(self.inputs.text("game_min_memory", cx)) {
            Ok(v) => draft.min_memory_mb = v,
            Err(e) => {
                if error.is_none() {
                    error = Some(e);
                }
            }
        }
        match parse_optional(self.inputs.text("game_metaspace", cx)) {
            Ok(v) => draft.metaspace_mb = v,
            Err(e) => {
                if error.is_none() {
                    error = Some(e);
                }
            }
        }
        let width_text = self.inputs.text("game_window_w", cx);
        let height_text = self.inputs.text("game_window_h", cx);
        match width_text.trim().parse::<u32>() {
            Ok(v) if v >= 320 => draft.window.width = v,
            _ => {
                if error.is_none() {
                    error = Some(t!("game_settings.window_width_must_be_an_integer"));
                }
            }
        }
        match height_text.trim().parse::<u32>() {
            Ok(v) if v >= 240 => draft.window.height = v,
            _ => {
                if error.is_none() {
                    error = Some(t!("game_settings.window_height_must_be_an_integer"));
                }
            }
        }
        let language = self.inputs.text("game_language", cx).trim().to_string();
        if !language.is_empty() {
            draft.language = language;
        }
        draft.jvm_args = parse_list(&self.inputs.text("game_jvm_args", cx));
        draft.game_args = parse_list(&self.inputs.text("game_args", cx));
        draft.env = parse_env(&self.inputs.text("game_env", cx));
        let pre = self.inputs.text("game_pre_cmd", cx);
        draft.pre_launch_command = (!pre.trim().is_empty()).then(|| pre.trim().to_string());
        let post = self.inputs.text("game_post_cmd", cx);
        draft.post_exit_command = (!post.trim().is_empty()).then(|| post.trim().to_string());
        let wrapper = self.inputs.text("game_wrapper", cx);
        draft.wrapper_command = (!wrapper.trim().is_empty()).then(|| wrapper.trim().to_string());
        let run_path = self.inputs.text("game_run_path", cx);
        draft.run_path = (!run_path.trim().is_empty()).then(|| PathBuf::from(run_path.trim()));
        let natives = self.inputs.text("game_natives_dir", cx);
        draft.natives_directory =
            (!natives.trim().is_empty()).then(|| PathBuf::from(natives.trim()));
        draft.graphics.renderer = self.inputs.text("game_renderer", cx).trim().to_string();
        let quick = self.inputs.text("game_quick_play", cx).trim().to_string();
        if quick.is_empty() {
            draft.quick_play = None;
        } else if let Some(value) = quick.strip_prefix("s:") {
            draft.quick_play = Some(QuickPlayConfig::Singleplayer(value.trim().to_string()));
        } else if let Some(value) = quick.strip_prefix("m:") {
            draft.quick_play = Some(QuickPlayConfig::Multiplayer(value.trim().to_string()));
        } else if let Some(value) = quick.strip_prefix("r:") {
            draft.quick_play = Some(QuickPlayConfig::Realms(value.trim().to_string()));
        } else if error.is_none() {
            error = Some(t!("manage.quick_play_format_s_world_name"));
        }
        if draft != before
            && let Some(preset) = self
                .settings
                .presets
                .iter_mut()
                .find(|p| p.id == self.settings.active_preset_id)
        {
            preset.settings = draft;
            self.save_settings_silent(cx);
            self.ui.settings_instance_loaded = None;
        }
        if let Some(message) = error
            && announce
        {
            self.set_status(message, true, cx);
        }
        cx.notify();
    }

    fn add_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.inputs.text("preset_name", cx).trim().to_string();
        match self.settings.add_preset(&name) {
            Ok(id) => {
                self.settings.active_preset_id = id;
                self.ui.settings_preset_loaded = None;
                self.inputs.clear("preset_name", window, cx);
                self.save_settings_silent(cx);
                self.set_status(t!("game_settings.preset_added", name = (name)), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    fn rename_active_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.settings.active_preset_id.clone();
        let name = self.inputs.text("preset_name", cx).trim().to_string();
        match self.settings.rename_preset(&id, &name) {
            Ok(()) => {
                self.inputs.clear("preset_name", window, cx);
                self.save_settings_silent(cx);
                self.set_status(
                    t!("game_settings.preset_renamed_to", name = (name)),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    fn delete_active_preset(&mut self, cx: &mut Context<Self>) {
        let id = self.settings.active_preset_id.clone();
        let name = self
            .settings
            .active_preset()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        match self.settings.delete_preset(&id) {
            Ok(()) => {
                self.ui.settings_preset_loaded = None;
                self.save_settings_silent(cx);
                self.set_status(t!("game_settings.preset_deleted", name = (name)), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub(super) fn render_settings_global_game(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active_id = self
            .settings
            .active_preset()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| "default".into());
        if self.settings.active_preset_id != active_id {
            self.settings.active_preset_id = active_id.clone();
        }
        if self.ui.settings_preset_loaded.as_deref() != Some(active_id.as_str())
            && let Some(preset) = self
                .settings
                .presets
                .iter()
                .find(|p| p.id == active_id)
                .cloned()
        {
            self.prefill_game_settings(&preset.settings, window, cx);
            self.ui.settings_preset_loaded = Some(active_id.clone());
        }
        let current = self
            .settings
            .active_preset()
            .map(|p| p.settings.clone())
            .unwrap_or_default();
        let preset_count = self.settings.presets.len();
        let active_name = self
            .settings
            .active_preset()
            .map(|p| p.name.clone())
            .unwrap_or_default();

        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

        // ---- Presets ----
        let preset_open = self.ui.settings_open.as_deref() == Some("settings-preset");
        let mut preset_options = Vec::new();
        for (index, preset) in self.settings.presets.clone().into_iter().enumerate() {
            let id = preset.id.clone();
            let selected = id == active_id;
            preset_options.push(SettingOption::new(
                preset.name.clone(),
                selected,
                cx.listener(move |this, _, _, cx| {
                    this.settings.active_preset_id = id.clone();
                    this.ui.settings_preset_loaded = None;
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
            let _ = index;
        }
        let manage_open = self.ui.settings_open.as_deref() == Some("settings-preset-manage");
        let preset_tiles = vec![
            dropdown_row(
                "settings-preset",
                Some("tune"),
                t!("settings.presets"),
                None,
                active_name,
                preset_open,
                cx.listener(|this, open: &bool, _, cx| {
                    set_settings_open(&mut this.ui.settings_open, "settings-preset", *open);
                    cx.notify();
                }),
                preset_options,
            ),
            expandable_row(
                "settings-preset-manage",
                None,
                t!("settings.manage_presets"),
                None,
                None,
                manage_open,
                cx.listener(|this, _, _, cx| {
                    toggle_settings_open(&mut this.ui.settings_open, "settings-preset-manage");
                    cx.notify();
                }),
                div().flex().flex_col().gap(rem(theme::SP8)).w_full().child(
                    div()
                        .flex()
                        .items_end()
                        .gap(rem(theme::SP8))
                        .flex_wrap()
                        .w_full()
                        .child(div().w(px(220.)).max_w_full().child(text_field(
                            "settings-preset-name",
                            self.inputs.entity("preset_name"),
                            t!("settings.preset_name_ph"),
                        )))
                        .child(
                            MaterialButton::new("settings-preset-add")
                                .variant(ButtonVariant::Tonal)
                                .button_size(ButtonSize::Small)
                                .icon(symbol("add"))
                                .child(t!("settings.add_preset"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.add_preset(window, cx)),
                                ),
                        )
                        .child(
                            MaterialButton::new("settings-preset-rename")
                                .variant(ButtonVariant::Text)
                                .button_size(ButtonSize::Small)
                                .child(t!("settings.rename_preset"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.rename_active_preset(window, cx)
                                })),
                        )
                        .child(
                            MaterialButton::new("settings-preset-delete")
                                .variant(ButtonVariant::Text)
                                .tone(ButtonTone::Danger)
                                .button_size(ButtonSize::Small)
                                .disabled(preset_count <= 1)
                                .child(t!("settings.delete_preset"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.delete_active_preset(cx)),
                                ),
                        ),
                ),
            ),
        ];
        column = column.child(section_group(t!("settings.presets"), preset_tiles));

        // ---- Java ----
        let java_open = self.ui.settings_open.as_deref() == Some("settings-gs-java");
        let mut java_options = Vec::new();
        let preset_for_java_auto = active_id.clone();
        java_options.push(SettingOption::new(
            t!("manage.java_auto"),
            matches!(current.java_selection, JavaSelection::Auto),
            cx.listener(move |this, _, _, cx| {
                if let Some(preset) = this
                    .settings
                    .presets
                    .iter_mut()
                    .find(|p| p.id == preset_for_java_auto)
                {
                    preset.settings.java_selection = JavaSelection::Auto;
                }
                this.ui.settings_open = None;
                this.save_settings_silent(cx);
                cx.notify();
            }),
        ));
        for (index, java) in self.settings.java_installations.iter().enumerate() {
            let path = java.path.clone();
            let preset_for_java = active_id.clone();
            let selected =
                matches!(&current.java_selection, JavaSelection::Manual(p) if p == &java.path);
            let label = t!(
                "settings.java_chip",
                major = (java.major_version),
                vendor = (java.vendor)
            );
            java_options.push(SettingOption::new(
                label,
                selected,
                cx.listener(move |this, _, _, cx| {
                    if let Some(preset) = this
                        .settings
                        .presets
                        .iter_mut()
                        .find(|p| p.id == preset_for_java)
                    {
                        preset.settings.java_selection = JavaSelection::Manual(path.clone());
                    }
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
            let _ = index;
        }
        let java_value = match &current.java_selection {
            JavaSelection::Auto => t!("manage.java_auto"),
            JavaSelection::Manual(path) => self
                .settings
                .java_installations
                .iter()
                .find(|java| &java.path == path)
                .map(|java| {
                    t!(
                        "settings.java_chip",
                        major = (java.major_version),
                        vendor = (java.vendor)
                    )
                })
                .unwrap_or_else(|| t!("manage.java_auto")),
        };
        column = column.child(section_group(
            t!("manage.java"),
            vec![dropdown_row(
                "settings-gs-java",
                Some("coffee"),
                t!("manage.java"),
                None,
                java_value,
                java_open,
                cx.listener(|this, open: &bool, _, cx| {
                    set_settings_open(&mut this.ui.settings_open, "settings-gs-java", *open);
                    cx.notify();
                }),
                java_options,
            )],
        ));
        if self.settings.java_installations.is_empty() {
            column = column.child(ui::warning_box(
                "settings-gs-no-java",
                t!("game_settings.no_java_detected_yet_refresh_detection"),
            ));
        }

        // ---- Memory ----
        let memory_manual = matches!(current.memory, MemorySetting::Manual(_));
        let manual_mb = match current.memory {
            MemorySetting::Manual(mb) => mb,
            MemorySetting::Auto => 0,
        };
        let auto_mb = qelvo_core::settings::default_auto_memory_mb(
            qelvo_core::settings::total_system_memory_mb(),
        );
        let mem_mode_open = self.ui.settings_open.as_deref() == Some("settings-gs-mem-mode");
        let preset_for_mem_auto = active_id.clone();
        let preset_for_mem_manual = active_id.clone();
        let mut mem_options = Vec::new();
        mem_options.push(SettingOption::new(
            t!("manage.memory_auto"),
            !memory_manual,
            cx.listener(move |this, _, _, cx| {
                if let Some(preset) = this
                    .settings
                    .presets
                    .iter_mut()
                    .find(|p| p.id == preset_for_mem_auto)
                {
                    preset.settings.memory = MemorySetting::Auto;
                }
                this.ui.settings_open = None;
                this.save_settings_silent(cx);
                cx.notify();
            }),
        ));
        mem_options.push(SettingOption::new(
            t!("manage.memory_manual"),
            memory_manual,
            cx.listener(move |this, _, window, cx| {
                let text = this.inputs.text("game_memory_mb", cx);
                let value = text
                    .trim()
                    .parse::<u32>()
                    .unwrap_or_else(|_| {
                        qelvo_core::settings::default_auto_memory_mb(
                            qelvo_core::settings::total_system_memory_mb(),
                        )
                    })
                    .max(256);
                if let Some(preset) = this
                    .settings
                    .presets
                    .iter_mut()
                    .find(|p| p.id == preset_for_mem_manual)
                {
                    preset.settings.memory = MemorySetting::Manual(value);
                }
                this.inputs
                    .set("game_memory_mb", value.to_string(), window, cx);
                this.ui.settings_open = None;
                this.save_settings_silent(cx);
                cx.notify();
            }),
        ));
        let mut memory_tiles = vec![dropdown_row(
            "settings-gs-mem-mode",
            Some("memory"),
            t!("manage.memory"),
            None,
            if memory_manual {
                t!("manage.memory_manual")
            } else {
                t!("manage.memory_auto")
            },
            mem_mode_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-gs-mem-mode", *open);
                cx.notify();
            }),
            mem_options,
        )];
        if memory_manual {
            let mem_open = self.ui.settings_open.as_deref() == Some("settings-gs-memory");
            memory_tiles.push(expandable_row(
                "settings-gs-memory",
                None,
                t!("manage.memory_mb"),
                None,
                Some(format!("{manual_mb} MiB")),
                mem_open,
                cx.listener(|this, _, _, cx| {
                    toggle_settings_open(&mut this.ui.settings_open, "settings-gs-memory");
                    cx.notify();
                }),
                text_field(
                    "settings-gs-mem-field",
                    self.inputs.entity("game_memory_mb"),
                    t!("manage.memory_mb"),
                ),
            ));
        } else {
            let _ = auto_mb;
        }
        column = column.child(section_group(t!("manage.memory"), memory_tiles));

        // ---- Window & visibility ----
        let mode_open = self.ui.settings_open.as_deref() == Some("settings-gs-wmode");
        let mut mode_options = Vec::new();
        for mode in [
            WindowMode::Windowed,
            WindowMode::Borderless,
            WindowMode::Fullscreen,
        ] {
            let preset_id = active_id.clone();
            mode_options.push(SettingOption::new(
                window_mode_label(mode),
                current.window.mode == mode,
                cx.listener(move |this, _, _, cx| {
                    if let Some(preset) =
                        this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                    {
                        preset.settings.window.mode = mode;
                    }
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        let vis_open = self.ui.settings_open.as_deref() == Some("settings-gs-vis");
        let mut vis_options = Vec::new();
        for vis in [
            LauncherVisibility::KeepOpen,
            LauncherVisibility::Minimize,
            LauncherVisibility::Hide,
            LauncherVisibility::Close,
        ] {
            let preset_id = active_id.clone();
            vis_options.push(SettingOption::new(
                visibility_label(vis),
                current.launcher_visibility == vis,
                cx.listener(move |this, _, _, cx| {
                    if let Some(preset) =
                        this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                    {
                        preset.settings.launcher_visibility = vis;
                    }
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        let window_size_open = self.ui.settings_open.as_deref() == Some("settings-gs-window-size");
        let lang_open = self.ui.settings_open.as_deref() == Some("settings-gs-lang");
        column = column.child(section_group(
            t!("manage.window"),
            vec![
                dropdown_row(
                    "settings-gs-wmode-row",
                    Some("aspect_ratio"),
                    t!("game_settings.window_type"),
                    None,
                    window_mode_label(current.window.mode),
                    mode_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(&mut this.ui.settings_open, "settings-gs-wmode", *open);
                        cx.notify();
                    }),
                    mode_options,
                ),
                expandable_row(
                    "settings-gs-window-size",
                    None,
                    t!("manage.window_size"),
                    None,
                    Some(format!(
                        "{}×{}",
                        current.window.width, current.window.height
                    )),
                    window_size_open,
                    cx.listener(|this, _, _, cx| {
                        toggle_settings_open(&mut this.ui.settings_open, "settings-gs-window-size");
                        cx.notify();
                    }),
                    div()
                        .flex()
                        .items_end()
                        .gap(rem(theme::SP8))
                        .flex_wrap()
                        .w_full()
                        .child(div().w(px(120.)).child(text_field(
                            "settings-gs-w",
                            self.inputs.entity("game_window_w"),
                            t!("manage.width"),
                        )))
                        .child(div().w(px(120.)).child(text_field(
                            "settings-gs-h",
                            self.inputs.entity("game_window_h"),
                            t!("manage.high"),
                        ))),
                ),
                dropdown_row(
                    "settings-gs-visibility",
                    Some("visibility"),
                    t!("manage.visibility"),
                    None,
                    visibility_label(current.launcher_visibility),
                    vis_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(&mut this.ui.settings_open, "settings-gs-vis", *open);
                        cx.notify();
                    }),
                    vis_options,
                ),
                expandable_row(
                    "settings-gs-language",
                    Some("language"),
                    t!("manage.language"),
                    None,
                    Some(current.language.clone()),
                    lang_open,
                    cx.listener(|this, _, _, cx| {
                        toggle_settings_open(&mut this.ui.settings_open, "settings-gs-lang");
                        cx.notify();
                    }),
                    div().w(px(220.)).max_w_full().child(text_field(
                        "settings-gs-lang-field",
                        self.inputs.entity("game_language"),
                        t!("manage.language"),
                    )),
                ),
            ],
        ));

        // ---- Launch behavior ----
        macro_rules! bool_tile {
            ($field:ident, $label:expr, $id:expr) => {{
                let preset_id = active_id.clone();
                switch_row(
                    $id,
                    $label,
                    None,
                    current.$field,
                    cx.listener(move |this, value: &bool, _, cx| {
                        if let Some(preset) =
                            this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                        {
                            preset.settings.$field = *value;
                        }
                        this.save_settings_silent(cx);
                        cx.notify();
                    }),
                )
            }};
        }
        let behavior_tiles = vec![
            bool_tile!(show_game_log, t!("manage.show_log"), "settings-gs-show-log"),
            bool_tile!(debug_log, t!("manage.debug_log"), "settings-gs-debug-log"),
            bool_tile!(
                integrity_check,
                t!("manage.integrity"),
                "settings-gs-integrity"
            ),
            bool_tile!(
                allow_auto_agent,
                t!("settings.game.allow_auto_agent"),
                "settings-gs-auto-agent"
            ),
            bool_tile!(
                disable_auto_game_options,
                t!("settings.game.disable_auto_game_options"),
                "settings-gs-auto-options"
            ),
            bool_tile!(
                not_use_javaw,
                t!("settings.game.not_use_javaw"),
                "settings-gs-no-javaw"
            ),
            bool_tile!(
                no_jvm_args,
                t!("settings.game.no_jvm_args"),
                "settings-gs-no-jvm-args"
            ),
            bool_tile!(
                no_optimizing_jvm_args,
                t!("settings.game.no_optimizing_jvm_args"),
                "settings-gs-no-opt-jvm-args"
            ),
            bool_tile!(
                not_check_jvm,
                t!("settings.game.not_check_jvm"),
                "settings-gs-no-check-jvm"
            ),
        ];
        column = column.child(section_group(t!("manage.startup_behavior"), behavior_tiles));

        // ---- Advanced ----
        let mut advanced_tiles = Vec::new();
        macro_rules! expandable_field {
            ($key:expr, $icon:expr, $label:expr, $input:expr, $id:expr, $support:expr $(, $browse:expr)?) => {{
                let is_open = self.ui.settings_open.as_deref() == Some($key);
                let label = $label;
                let field_label = label.clone();
                let control = div()
                    .flex()
                    .items_end()
                    .gap(rem(theme::SP8))
                    .flex_wrap()
                    .w_full()
                    .child(div().flex_1().min_w(px(180.)).child(text_field(
                        $id,
                        self.inputs.entity($input),
                        field_label,
                    )));
                $(
                    let control = control.child(browse_button_for(
                        format!("{}-browse", $key),
                        $input,
                        $browse,
                        cx,
                    ));
                )?
                expandable_row(
                    $key,
                    (!$icon.is_empty()).then_some($icon),
                    label,
                    $support,
                    None,
                    is_open,
                    cx.listener(|this, _, _, cx| {
                        toggle_settings_open(&mut this.ui.settings_open, $key);
                        cx.notify();
                    }),
                    control,
                )
            }};
        }
        advanced_tiles.push(expandable_field!(
            "settings-gs-runpath",
            "folder",
            t!("manage.run_path"),
            "game_run_path",
            "settings-gs-runpath-field",
            None,
            BrowseRequest::folder()
        ));
        advanced_tiles.push(expandable_field!(
            "settings-gs-gameargs",
            "terminal",
            t!("manage.game_args"),
            "game_args",
            "settings-gs-gameargs-field",
            Some(t!("settings.game.game_args_support"))
        ));
        advanced_tiles.push(expandable_field!(
            "settings-gs-jvmargs",
            "",
            t!("manage.jvm_args"),
            "game_jvm_args",
            "settings-gs-jvmargs-field",
            Some(t!("settings.game.jvm_args_support"))
        ));
        advanced_tiles.push(expandable_field!(
            "settings-gs-env",
            "",
            t!("manage.env"),
            "game_env",
            "settings-gs-env-field",
            Some(t!("settings.game.env_support"))
        ));
        advanced_tiles.push(expandable_field!(
            "settings-gs-pre",
            "",
            t!("manage.pre_cmd"),
            "game_pre_cmd",
            "settings-gs-pre-field",
            Some(t!("settings.game.pre_cmd_support"))
        ));
        advanced_tiles.push(expandable_field!(
            "settings-gs-post",
            "",
            t!("manage.post_cmd"),
            "game_post_cmd",
            "settings-gs-post-field",
            Some(t!("settings.game.post_cmd_support"))
        ));
        advanced_tiles.push(expandable_field!(
            "settings-gs-wrapper",
            "",
            t!("manage.wrapper_cmd"),
            "game_wrapper",
            "settings-gs-wrapper-field",
            Some(t!("settings.game.wrapper_cmd_support"))
        ));
        advanced_tiles.push(expandable_field!(
            "settings-gs-quick",
            "play_arrow",
            t!("manage.quick_play"),
            "game_quick_play",
            "settings-gs-quick-field",
            Some(t!("game_settings.quick_play_hint"))
        ));

        let pri_open = self.ui.settings_open.as_deref() == Some("settings-gs-priority");
        let mut pri_options = Vec::new();
        for p in [
            ProcessPriority::Low,
            ProcessPriority::BelowNormal,
            ProcessPriority::Normal,
            ProcessPriority::AboveNormal,
            ProcessPriority::High,
        ] {
            let preset_id = active_id.clone();
            pri_options.push(SettingOption::new(
                priority_label(p),
                current.process_priority == p,
                cx.listener(move |this, _, _, cx| {
                    if let Some(preset) =
                        this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                    {
                        preset.settings.process_priority = p;
                    }
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        advanced_tiles.push(dropdown_row(
            "settings-gs-priority-row",
            Some("speed"),
            t!("manage.priority"),
            Some(priority_description(current.process_priority)),
            priority_label(current.process_priority),
            pri_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-gs-priority", *open);
                cx.notify();
            }),
            pri_options,
        ));

        let extra_mem_open = self.ui.settings_open.as_deref() == Some("settings-gs-extra-memory");
        advanced_tiles.push(expandable_row(
            "settings-gs-extra-memory",
            None,
            t!("settings.game.memory_limits"),
            Some(t!("settings.game.memory_limits_support")),
            None,
            extra_mem_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-gs-extra-memory");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().w(px(190.)).child(text_field(
                    "settings-gs-min-memory",
                    self.inputs.entity("game_min_memory"),
                    t!("settings.game.min_memory"),
                )))
                .child(div().w(px(190.)).child(text_field(
                    "settings-gs-metaspace",
                    self.inputs.entity("game_metaspace"),
                    t!("settings.game.metaspace"),
                ))),
        ));
        let preset_for_natives = active_id.clone();
        advanced_tiles.push(switch_row(
            "settings-gs-custom-natives",
            t!("settings.game.use_custom_natives_dir"),
            None,
            current.use_custom_natives_dir,
            cx.listener(move |this, value: &bool, _, cx| {
                if let Some(preset) = this
                    .settings
                    .presets
                    .iter_mut()
                    .find(|p| p.id == preset_for_natives)
                {
                    preset.settings.use_custom_natives_dir = *value;
                }
                this.save_settings_silent(cx);
                cx.notify();
            }),
        ));
        if current.use_custom_natives_dir {
            advanced_tiles.push(expandable_field!(
                "settings-gs-natives-dir",
                "",
                t!("settings.game.natives_directory"),
                "game_natives_dir",
                "settings-gs-natives-dir-field",
                None,
                BrowseRequest::folder()
            ));
        }
        advanced_tiles.push(bool_tile!(
            not_patch_natives,
            t!("settings.game.not_patch_natives"),
            "settings-gs-not-patch-natives"
        ));
        advanced_tiles.push(bool_tile!(
            use_native_glfw,
            t!("settings.game.use_native_glfw"),
            "settings-gs-native-glfw"
        ));
        advanced_tiles.push(bool_tile!(
            use_native_openal,
            t!("settings.game.use_native_openal"),
            "settings-gs-native-openal"
        ));
        column = column.child(section_group(t!("manage.advanced"), advanced_tiles));

        // ---- Graphics ----
        let api_open = self.ui.settings_open.as_deref() == Some("settings-gs-api");
        let mut api_options = Vec::new();
        for api in [GraphicsApi::Auto, GraphicsApi::OpenGl, GraphicsApi::Vulkan] {
            let preset_id = active_id.clone();
            api_options.push(SettingOption::new(
                graphics_label(api),
                current.graphics.api == api,
                cx.listener(move |this, _, _, cx| {
                    if let Some(preset) =
                        this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                    {
                        preset.settings.graphics.api = api;
                    }
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        let renderer_open = self.ui.settings_open.as_deref() == Some("settings-gs-renderer");
        let preset_id_gpu = active_id.clone();
        column = column.child(section_group(
            t!("manage.graphics"),
            vec![
                dropdown_row(
                    "settings-gs-api-row",
                    Some("sports_esports"),
                    t!("manage.graphics_api"),
                    Some(graphics_api_description(current.graphics.api)),
                    graphics_label(current.graphics.api),
                    api_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(&mut this.ui.settings_open, "settings-gs-api", *open);
                        cx.notify();
                    }),
                    api_options,
                ),
                expandable_row(
                    "settings-gs-renderer",
                    None,
                    t!("manage.renderer"),
                    None,
                    (!current.graphics.renderer.is_empty())
                        .then(|| current.graphics.renderer.clone()),
                    renderer_open,
                    cx.listener(|this, _, _, cx| {
                        toggle_settings_open(&mut this.ui.settings_open, "settings-gs-renderer");
                        cx.notify();
                    }),
                    div().w(px(260.)).max_w_full().child(text_field(
                        "settings-gs-renderer-field",
                        self.inputs.entity("game_renderer"),
                        t!("manage.renderer"),
                    )),
                ),
                switch_row(
                    "settings-gs-gpu",
                    t!("manage.high_perf_gpu"),
                    None,
                    current.graphics.prefer_high_performance_gpu,
                    cx.listener(move |this, value: &bool, _, cx| {
                        if let Some(preset) = this
                            .settings
                            .presets
                            .iter_mut()
                            .find(|p| p.id == preset_id_gpu)
                        {
                            preset.settings.graphics.prefer_high_performance_gpu = *value;
                        }
                        this.save_settings_silent(cx);
                        cx.notify();
                    }),
                ),
            ],
        ));

        column = column.child(ui::secondary(t!("manage.graphics_unsupported")));
        column = column.child(ui::secondary(t!("settings.auto_save_hint")));

        let handle = self.scroll_handle("settings");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(crate::pages::scroll_page("settings", handle, content))
            .into_any_element()
    }
}
