//! Hidden self-consumed helper module for the global game-settings preset
//! editor. Kept separate from the general settings page so each file stays
//! focused and reviewable.

use crate::app::{AppView, symbol};
use crate::i18n as t;
use crate::pages::manage::{
    chip_row, choice_chip, format_env, graphics_label, parse_env, parse_list, priority_label,
    visibility_label, window_mode_label,
};
use crate::pages::text_field;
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
    fn prefill_game_settings(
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

    fn save_global_game(&mut self, cx: &mut Context<Self>) {
        let active_id = self.settings.active_preset_id.clone();
        let Some(mut draft) = self
            .settings
            .presets
            .iter()
            .find(|p| p.id == active_id)
            .map(|p| p.settings.clone())
        else {
            self.set_status("找不到当前预设", true, cx);
            return;
        };
        let mut error: Option<String> = None;
        let memory_text = self.inputs.text("game_memory_mb", cx);
        if matches!(draft.memory, MemorySetting::Manual(_)) {
            match memory_text.trim().parse::<u32>() {
                Ok(v) if (256..=131_072).contains(&v) => draft.memory = MemorySetting::Manual(v),
                _ => error = Some("内存必须是 256–131072 的整数（MiB）".into()),
            }
        }
        let width_text = self.inputs.text("game_window_w", cx);
        let height_text = self.inputs.text("game_window_h", cx);
        match width_text.trim().parse::<u32>() {
            Ok(v) if v >= 320 => draft.window.width = v,
            _ => error = Some("窗口宽度必须是 ≥320 的整数".into()),
        }
        match height_text.trim().parse::<u32>() {
            Ok(v) if v >= 240 => draft.window.height = v,
            _ => error = Some("窗口高度必须是 ≥240 的整数".into()),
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
        } else {
            error = Some("快速游玩格式：s:世界名 / m:服务器地址 / r:RealmID".into());
        }
        if let Some(message) = error {
            self.set_status(message, true, cx);
            return;
        }
        if let Some(preset) = self
            .settings
            .presets
            .iter_mut()
            .find(|p| p.id == self.settings.active_preset_id)
        {
            preset.settings = draft;
        }
        self.save_settings_silent(cx);
        self.set_status("全局预设已保存", false, cx);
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
                self.set_status(format!("已添加预设：{name}"), false, cx);
            }
            Err(e) => self.set_status(format!("{}{e}", t::ERROR_PREFIX), true, cx),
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
                self.set_status(format!("预设已重命名为：{name}"), false, cx);
            }
            Err(e) => self.set_status(format!("{}{e}", t::ERROR_PREFIX), true, cx),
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
                self.set_status(format!("已删除预设：{name}"), false, cx);
            }
            Err(e) => self.set_status(format!("{}{e}", t::ERROR_PREFIX), true, cx),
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

        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::SETTINGS_GLOBAL_GAME,
            Some("按预设管理全局游戏设置；实例在“实例管理 → 游戏设置”中继承或覆盖这些字段。"),
        ));

        // ---- Presets ----
        let mut presets_card = ui::card("settings-presets")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(format!(
                "{}（{}）",
                t::SETTINGS_PRESETS,
                preset_count
            )));
        let mut preset_chips: Vec<AnyElement> = Vec::new();
        for (index, preset) in self.settings.presets.clone().into_iter().enumerate() {
            let id = preset.id.clone();
            let selected = id == active_id;
            let label = if selected {
                format!("{} · {}", preset.name, t::SETTINGS_ACTIVE_PRESET)
            } else {
                preset.name.clone()
            };
            preset_chips.push(
                choice_chip(("settings-preset", index), label, selected)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        this.settings.active_preset_id = id.clone();
                        this.ui.settings_preset_loaded = None;
                        this.save_settings_silent(cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        presets_card = presets_card.child(chip_row(preset_chips));
        presets_card = presets_card
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div().w(px(220.)).child(text_field(
                            "settings-preset-name",
                            self.inputs.entity("preset_name"),
                            t::SETTINGS_PRESET_NAME_PH,
                        )),
                    )
                    .child(
                        MaterialButton::new("settings-preset-add")
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .icon(symbol("add"))
                            .child(t::SETTINGS_ADD_PRESET)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_preset(window, cx)
                            })),
                    )
                    .child(
                        MaterialButton::new("settings-preset-rename")
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .child(t::SETTINGS_RENAME_PRESET)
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
                            .child(t::SETTINGS_DELETE_PRESET)
                            .on_click(cx.listener(|this, _, _, cx| this.delete_active_preset(cx))),
                    ),
            )
            .child(ui::secondary(
                "重命名/删除作用于当前选中的预设；至少保留一个预设。预设只保存配置，不包含令牌或账户数据。",
            ));
        column = column.child(presets_card);

        // ---- Java & memory ----
        let mut basic = ui::card("settings-gs-basic")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::MANAGE_JAVA));
        let mut java_chips: Vec<AnyElement> = Vec::new();
        let preset_for_java = active_id.clone();
        java_chips.push(
            choice_chip(
                "settings-gs-java-auto",
                t::MANAGE_JAVA_AUTO,
                matches!(current.java_selection, JavaSelection::Auto),
            )
            .on_toggle(cx.listener(move |this, _, _, cx| {
                if let Some(preset) = this
                    .settings
                    .presets
                    .iter_mut()
                    .find(|p| p.id == preset_for_java)
                {
                    preset.settings.java_selection = JavaSelection::Auto;
                }
                this.save_settings_silent(cx);
                cx.notify();
            }))
            .into_any_element(),
        );
        for (index, java) in self.settings.java_installations.iter().enumerate() {
            let path = java.path.clone();
            let preset_for_java = active_id.clone();
            let selected =
                matches!(&current.java_selection, JavaSelection::Manual(p) if p == &java.path);
            let label = format!("Java {} · {}", java.major_version, java.vendor);
            java_chips.push(
                choice_chip(("settings-gs-java", index), label, selected)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        if let Some(preset) = this
                            .settings
                            .presets
                            .iter_mut()
                            .find(|p| p.id == preset_for_java)
                        {
                            preset.settings.java_selection = JavaSelection::Manual(path.clone());
                        }
                        this.save_settings_silent(cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        if self.settings.java_installations.is_empty() {
            basic = basic.child(ui::warning_box(
                "settings-gs-no-java",
                "尚未检测到 Java。请先在“Java 管理”中刷新检测、手动添加路径或下载官方运行时。",
            ));
        }
        basic = basic
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(ui::label(t::MANAGE_JAVA))
                    .child(chip_row(java_chips)),
            )
            .child(ui::divider())
            .child(ui::label(t::MANAGE_MEMORY));
        let memory_manual = matches!(current.memory, MemorySetting::Manual(_));
        let auto_mb = qelvo_core::settings::default_auto_memory_mb(
            qelvo_core::settings::total_system_memory_mb(),
        );
        let preset_for_mem_auto = active_id.clone();
        let preset_for_mem_manual = active_id.clone();
        let mem_chips = chip_row(vec![
            choice_chip(
                "settings-gs-mem-auto",
                t::MANAGE_MEMORY_AUTO,
                !memory_manual,
            )
            .on_toggle(cx.listener(move |this, _, _, cx| {
                if let Some(preset) = this
                    .settings
                    .presets
                    .iter_mut()
                    .find(|p| p.id == preset_for_mem_auto)
                {
                    preset.settings.memory = MemorySetting::Auto;
                }
                this.save_settings_silent(cx);
                cx.notify();
            }))
            .into_any_element(),
            choice_chip(
                "settings-gs-mem-manual",
                t::MANAGE_MEMORY_MANUAL,
                memory_manual,
            )
            .on_toggle(cx.listener(move |this, _, window, cx| {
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
                this.save_settings_silent(cx);
                cx.notify();
            }))
            .into_any_element(),
        ]);
        basic = basic.child(
            div()
                .flex()
                .items_end()
                .gap(rem(8.))
                .flex_wrap()
                .child(mem_chips)
                .child(div().w(px(160.)).child(text_field(
                    "settings-gs-mem-field",
                    self.inputs.entity("game_memory_mb"),
                    t::MANAGE_MEMORY_MB,
                )))
                .child(ui::secondary(format!(
                    "自动内存约 {auto_mb} MiB（本机共 {} MiB）",
                    qelvo_core::settings::total_system_memory_mb()
                ))),
        );
        column = column.child(basic);

        // ---- Window & visibility ----
        let mut window_card = ui::card("settings-gs-window")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::MANAGE_WINDOW));
        let mut mode_chips: Vec<AnyElement> = Vec::new();
        for (i, mode) in [
            WindowMode::Windowed,
            WindowMode::Borderless,
            WindowMode::Fullscreen,
        ]
        .into_iter()
        .enumerate()
        {
            let preset_id = active_id.clone();
            mode_chips.push(
                choice_chip(
                    ("settings-gs-wmode", i),
                    window_mode_label(mode),
                    current.window.mode == mode,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    if let Some(preset) =
                        this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                    {
                        preset.settings.window.mode = mode;
                    }
                    this.save_settings_silent(cx);
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        window_card = window_card.child(
            div()
                .flex()
                .items_end()
                .gap(rem(8.))
                .flex_wrap()
                .child(ui::label("窗口类型"))
                .child(chip_row(mode_chips))
                .child(div().w(px(120.)).child(text_field(
                    "settings-gs-w",
                    self.inputs.entity("game_window_w"),
                    "宽",
                )))
                .child(div().w(px(120.)).child(text_field(
                    "settings-gs-h",
                    self.inputs.entity("game_window_h"),
                    "高",
                ))),
        );
        let mut vis_chips: Vec<AnyElement> = Vec::new();
        for (i, vis) in [
            LauncherVisibility::KeepOpen,
            LauncherVisibility::Minimize,
            LauncherVisibility::Hide,
            LauncherVisibility::Close,
        ]
        .into_iter()
        .enumerate()
        {
            let preset_id = active_id.clone();
            vis_chips.push(
                choice_chip(
                    ("settings-gs-vis", i),
                    visibility_label(vis),
                    current.launcher_visibility == vis,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    if let Some(preset) =
                        this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                    {
                        preset.settings.launcher_visibility = vis;
                    }
                    this.save_settings_silent(cx);
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        window_card = window_card.child(
            div()
                .flex()
                .items_center()
                .gap(rem(8.))
                .flex_wrap()
                .child(ui::label(t::MANAGE_VISIBILITY))
                .child(chip_row(vis_chips)),
        );
        window_card = window_card.child(
            div()
                .flex()
                .items_end()
                .gap(rem(8.))
                .flex_wrap()
                .child(div().w(px(220.)).child(text_field(
                    "settings-gs-lang",
                    self.inputs.entity("game_language"),
                    t::MANAGE_LANGUAGE,
                )))
                .child(ui::secondary(format!("当前：{}", current.language))),
        );
        column = column.child(window_card);

        // ---- Toggles ----
        let mut toggles = ui::card("settings-gs-toggles")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(6.))
            .child(ui::section_title("启动行为"));
        macro_rules! bool_row {
            ($field:ident, $label:expr, $desc:expr, $id:expr) => {{
                let preset_id = active_id.clone();
                toggles = toggles.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(rem(12.))
                        .flex_wrap()
                        .child(
                            MaterialSwitch::new(ElementId::Name($id.into()), $label)
                                .checked(current.$field)
                                .on_change(cx.listener(move |this, value: &bool, _, cx| {
                                    if let Some(preset) =
                                        this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                                    {
                                        preset.settings.$field = *value;
                                    }
                                    this.save_settings_silent(cx);
                                    cx.notify();
                                })),
                        )
                        .child(ui::secondary($desc)),
                );
            }};
        }
        bool_row!(
            show_game_log,
            t::MANAGE_SHOW_LOG,
            "在启动器中显示游戏输出窗口",
            "settings-gs-show-log"
        );
        bool_row!(
            debug_log,
            t::MANAGE_DEBUG_LOG,
            "保留更详细的调试信息",
            "settings-gs-debug-log"
        );
        bool_row!(
            integrity_check,
            t::MANAGE_INTEGRITY,
            "启动前校验游戏文件完整性",
            "settings-gs-integrity"
        );
        column = column.child(toggles);

        // ---- Advanced ----
        let mut adv = ui::card("settings-gs-advanced")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::MANAGE_ADVANCED));
        macro_rules! text_row {
            ($input:expr, $label:expr, $id:expr) => {
                adv = adv.child(div().flex().flex_col().gap(rem(2.)).child(text_field(
                    $id,
                    self.inputs.entity($input),
                    $label,
                )));
            };
        }
        text_row!("game_run_path", t::MANAGE_RUN_PATH, "settings-gs-runpath");
        text_row!("game_args", t::MANAGE_GAME_ARGS, "settings-gs-gameargs");
        text_row!("game_jvm_args", t::MANAGE_JVM_ARGS, "settings-gs-jvmargs");
        text_row!(
            "game_env",
            "环境变量（KEY=VALUE，用 ; 分隔）",
            "settings-gs-env"
        );
        text_row!("game_pre_cmd", t::MANAGE_PRE_CMD, "settings-gs-pre");
        text_row!("game_post_cmd", t::MANAGE_POST_CMD, "settings-gs-post");
        text_row!("game_wrapper", t::MANAGE_WRAPPER_CMD, "settings-gs-wrapper");
        text_row!(
            "game_quick_play",
            "快速游玩（s:世界名 / m:服务器 / r:Realm）",
            "settings-gs-quick"
        );
        let mut pri_chips: Vec<AnyElement> = Vec::new();
        for (i, p) in [
            ProcessPriority::Low,
            ProcessPriority::BelowNormal,
            ProcessPriority::Normal,
            ProcessPriority::AboveNormal,
            ProcessPriority::High,
        ]
        .into_iter()
        .enumerate()
        {
            let preset_id = active_id.clone();
            pri_chips.push(
                choice_chip(
                    ("settings-gs-prio", i),
                    priority_label(p),
                    current.process_priority == p,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    if let Some(preset) =
                        this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                    {
                        preset.settings.process_priority = p;
                    }
                    this.save_settings_silent(cx);
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        adv = adv
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(ui::label(t::MANAGE_PRIORITY))
                    .child(chip_row(pri_chips)),
            )
            .child(ui::secondary(
                "自定义命令会按 shell 语义执行（Windows 为 cmd /C，其他系统为 sh -c）；整合包和主题包不会静默写入命令。",
            ));
        column = column.child(adv);

        // ---- Graphics ----
        let mut graphics = ui::card("settings-gs-graphics")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::MANAGE_GRAPHICS));
        let mut api_chips: Vec<AnyElement> = Vec::new();
        for (i, api) in [GraphicsApi::Auto, GraphicsApi::OpenGl, GraphicsApi::Vulkan]
            .into_iter()
            .enumerate()
        {
            let preset_id = active_id.clone();
            api_chips.push(
                choice_chip(
                    ("settings-gs-api", i),
                    graphics_label(api),
                    current.graphics.api == api,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    if let Some(preset) =
                        this.settings.presets.iter_mut().find(|p| p.id == preset_id)
                    {
                        preset.settings.graphics.api = api;
                    }
                    this.save_settings_silent(cx);
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        let preset_id_gpu = active_id.clone();
        graphics = graphics
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(ui::label(t::MANAGE_GRAPHICS_API))
                    .child(chip_row(api_chips)),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().w(px(260.)).child(text_field(
                        "settings-gs-renderer",
                        self.inputs.entity("game_renderer"),
                        t::MANAGE_RENDERER,
                    )))
                    .child(
                        MaterialSwitch::new("settings-gs-gpu", t::MANAGE_HIGH_PERF_GPU)
                            .checked(current.graphics.prefer_high_performance_gpu)
                            .on_change(cx.listener(move |this, value: &bool, _, cx| {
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
                            })),
                    ),
            )
            .child(ui::secondary(t::MANAGE_GRAPHICS_UNSUPPORTED));
        column = column.child(graphics);

        // ---- Save text fields ----
        let save_row = div()
            .flex()
            .items_center()
            .gap(rem(12.))
            .flex_wrap()
            .child(
                MaterialButton::new("settings-gs-save")
                    .variant(ButtonVariant::Filled)
                    .icon(symbol("save"))
                    .child(t::SAVE)
                    .on_click(cx.listener(|this, _, _, cx| this.save_global_game(cx))),
            )
            .child(ui::secondary(
                "文本字段修改后点击保存；预设切换会重新载入对应输入值。",
            ));
        column = column.child(save_row);

        let handle = self.scroll_handle("settings");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(crate::pages::scroll_page("settings", handle, content))
            .into_any_element()
    }
}
