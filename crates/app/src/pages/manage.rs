//! Instance management page: game settings with preset inheritance, automatic
//! loader installation, schematic organisation and shared content management.

use crate::app::{AppView, ConfirmAction, Modal, OverlayPanel};
use crate::i18n as t;
use crate::nav::*;
use crate::pages::{scroll_page, text_field};
use crate::runtime::Command;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::content::SchematicEntry;
use qelvo_core::download::CancellationToken;
use qelvo_core::instances::LoaderKind;
use qelvo_core::loaders::{self, companion_components};
use qelvo_core::settings::{
    GameSettingsPartial, GraphicsApi, JavaSelection, LauncherVisibility, MemorySetting,
    ProcessPriority, QuickPlayConfig, WindowMode,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const LOADER_KINDS: [LoaderKind; 8] = [
    LoaderKind::Fabric,
    LoaderKind::Quilt,
    LoaderKind::Forge,
    LoaderKind::NeoForge,
    LoaderKind::OptiFine,
    LoaderKind::LiteLoader,
    LoaderKind::Cleanroom,
    LoaderKind::LegacyFabric,
];

pub fn parse_list(text: &str) -> Vec<String> {
    text.split(['\n', ';'])
        .flat_map(|part| part.split_whitespace())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn format_env(env: &BTreeMap<String, String>) -> String {
    env.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn parse_env(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.split(['\n', ';']) {
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                map.insert(key.to_string(), v.trim().to_string());
            }
        }
    }
    map
}

pub fn visibility_label(v: LauncherVisibility) -> &'static str {
    match v {
        LauncherVisibility::KeepOpen => "保持打开",
        LauncherVisibility::Minimize => "最小化",
        LauncherVisibility::Hide => "隐藏",
        LauncherVisibility::Close => "关闭启动器",
    }
}

pub fn window_mode_label(m: WindowMode) -> &'static str {
    match m {
        WindowMode::Windowed => "窗口",
        WindowMode::Borderless => "无边框",
        WindowMode::Fullscreen => "全屏",
    }
}

pub fn priority_label(p: ProcessPriority) -> &'static str {
    match p {
        ProcessPriority::Low => "低",
        ProcessPriority::BelowNormal => "低于正常",
        ProcessPriority::Normal => "正常",
        ProcessPriority::AboveNormal => "高于正常",
        ProcessPriority::High => "高",
    }
}

pub fn graphics_label(g: GraphicsApi) -> &'static str {
    match g {
        GraphicsApi::Auto => "自动",
        GraphicsApi::OpenGl => "OpenGL",
        GraphicsApi::Vulkan => "Vulkan",
    }
}

pub fn choice_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
) -> FilterChip {
    FilterChip::new(id, label).selected(selected)
}

/// Shared chip row helper used by both instance overrides and global presets.
pub fn chip_row(children: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(rem(6.))
        .flex_wrap()
        .children(children)
}

impl AppView {
    pub fn render_manage(
        &mut self,
        tab: ManageTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match tab {
            ManageTab::GameSettings => self.render_manage_game_settings(window, cx),
            ManageTab::AutoInstall => self.render_auto_install(window, cx),
            ManageTab::Mods | ManageTab::ResourcePacks => self.render_manage_content(window, cx),
            ManageTab::Worlds => self.render_manage_worlds(cx),
            ManageTab::Schematics => self.render_manage_schematics(window, cx),
        }
    }

    pub fn manage_action(
        &mut self,
        action: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            "menu_browse" => {
                self.ui.panel = Some(OverlayPanel::Browse);
            }
            "menu_manage" => {
                self.ui.panel = Some(OverlayPanel::Manage);
            }
            "detail_info" => {
                self.ui.detail_section = 0;
            }
            "detail_versions" => {
                self.ui.detail_section = 1;
            }
            "detail_install" => {
                self.install_detail_selected(window, cx);
            }
            "detail_close" => {
                self.back(cx);
                return;
            }
            _ => {}
        }
        cx.notify();
    }

    pub fn launch_selected(&mut self, cx: &mut Context<Self>) {
        self.start_launch(None, cx);
    }

    // ------------------------------------------------------------------
    // Game settings (instance overrides over the active global preset)
    // ------------------------------------------------------------------

    fn toggle_instance_override(
        &mut self,
        field: &'static str,
        enable: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(instance) = self.selected_instance().cloned() else {
            return;
        };
        let resolved = self
            .settings
            .resolve_game_settings(&self.settings.active_preset_id, &instance.overrides);
        let mut prefill: Vec<(&'static str, String)> = Vec::new();
        if let Ok(target) = self.store.instance_mut(&instance.id) {
            let o = &mut target.overrides;
            match field {
                "java_selection" => {
                    o.java_selection = if enable {
                        Some(resolved.java_selection.clone())
                    } else {
                        None
                    }
                }
                "memory" => {
                    o.memory = if enable {
                        Some(resolved.memory.clone())
                    } else {
                        None
                    };
                    if enable && let MemorySetting::Manual(mb) = resolved.memory {
                        prefill.push(("game_memory_mb", mb.to_string()));
                    }
                }
                "launcher_visibility" => {
                    o.launcher_visibility = if enable {
                        Some(resolved.launcher_visibility)
                    } else {
                        None
                    }
                }
                "window" => {
                    o.window = if enable {
                        Some(resolved.window.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push(("game_window_w", resolved.window.width.to_string()));
                        prefill.push(("game_window_h", resolved.window.height.to_string()));
                    }
                }
                "language" => {
                    o.language = if enable {
                        Some(resolved.language.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push(("game_language", resolved.language.clone()));
                    }
                }
                "show_game_log" => {
                    o.show_game_log = if enable {
                        Some(resolved.show_game_log)
                    } else {
                        None
                    }
                }
                "debug_log" => {
                    o.debug_log = if enable {
                        Some(resolved.debug_log)
                    } else {
                        None
                    }
                }
                "integrity_check" => {
                    o.integrity_check = if enable {
                        Some(resolved.integrity_check)
                    } else {
                        None
                    }
                }
                "quick_play" => {
                    o.quick_play = if enable {
                        Some(resolved.quick_play.clone())
                    } else {
                        None
                    };
                    if enable {
                        let value = match &resolved.quick_play {
                            Some(QuickPlayConfig::Singleplayer(v)) => format!("s:{v}"),
                            Some(QuickPlayConfig::Multiplayer(v)) => format!("m:{v}"),
                            Some(QuickPlayConfig::Realms(v)) => format!("r:{v}"),
                            None => String::new(),
                        };
                        prefill.push(("game_quick_play", value));
                    }
                }
                "run_path" => {
                    o.run_path = if enable {
                        Some(resolved.run_path.clone())
                    } else {
                        None
                    };
                    if enable {
                        let value = resolved
                            .run_path
                            .as_ref()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        prefill.push(("game_run_path", value));
                    }
                }
                "game_args" => {
                    o.game_args = if enable {
                        Some(resolved.game_args.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push(("game_args", resolved.game_args.join(" ")));
                    }
                }
                "env" => {
                    o.env = if enable {
                        Some(resolved.env.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push(("game_env", format_env(&resolved.env)));
                    }
                }
                "process_priority" => {
                    o.process_priority = if enable {
                        Some(resolved.process_priority)
                    } else {
                        None
                    }
                }
                "jvm_args" => {
                    o.jvm_args = if enable {
                        Some(resolved.jvm_args.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push(("game_jvm_args", resolved.jvm_args.join(" ")));
                    }
                }
                "pre_launch_command" => {
                    o.pre_launch_command = if enable {
                        Some(resolved.pre_launch_command.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push((
                            "game_pre_cmd",
                            resolved.pre_launch_command.clone().unwrap_or_default(),
                        ));
                    }
                }
                "post_exit_command" => {
                    o.post_exit_command = if enable {
                        Some(resolved.post_exit_command.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push((
                            "game_post_cmd",
                            resolved.post_exit_command.clone().unwrap_or_default(),
                        ));
                    }
                }
                "wrapper_command" => {
                    o.wrapper_command = if enable {
                        Some(resolved.wrapper_command.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push((
                            "game_wrapper",
                            resolved.wrapper_command.clone().unwrap_or_default(),
                        ));
                    }
                }
                "graphics" => {
                    o.graphics = if enable {
                        Some(resolved.graphics.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push(("game_renderer", resolved.graphics.renderer.clone()));
                    }
                }
                _ => {}
            }
        }
        for (key, value) in prefill {
            self.inputs.set(key, value, window, cx);
        }
        self.save_store(cx);
        cx.notify();
    }

    fn save_instance_overrides(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.selected_instance().cloned() else {
            return;
        };
        let memory_text = self.inputs.text("game_memory_mb", cx);
        let width_text = self.inputs.text("game_window_w", cx);
        let height_text = self.inputs.text("game_window_h", cx);
        let language = self.inputs.text("game_language", cx);
        let jvm = self.inputs.text("game_jvm_args", cx);
        let args = self.inputs.text("game_args", cx);
        let env = self.inputs.text("game_env", cx);
        let pre = self.inputs.text("game_pre_cmd", cx);
        let post = self.inputs.text("game_post_cmd", cx);
        let wrapper = self.inputs.text("game_wrapper", cx);
        let run_path = self.inputs.text("game_run_path", cx);
        let renderer = self.inputs.text("game_renderer", cx);
        let quick = self.inputs.text("game_quick_play", cx);
        let mut error: Option<String> = None;
        let mut updated: Option<GameSettingsPartial> = None;
        if let Ok(target) = self.store.instance_mut(&instance.id) {
            let o = &mut target.overrides;
            if let Some(MemorySetting::Manual(_mb)) = o.memory {
                match memory_text.trim().parse::<u32>() {
                    Ok(v) if v >= 256 => o.memory = Some(MemorySetting::Manual(v)),
                    _ => error = Some("内存必须是 ≥256 的整数（MiB）".into()),
                }
            }
            if let Some(w) = o.window.as_mut() {
                if let Ok(v) = width_text.trim().parse::<u32>() {
                    w.width = v.max(320);
                } else {
                    error = Some("窗口宽度必须是整数".into());
                }
                if let Ok(v) = height_text.trim().parse::<u32>() {
                    w.height = v.max(240);
                } else {
                    error = Some("窗口高度必须是整数".into());
                }
            }
            if o.language.is_some() {
                o.language = Some(language.trim().to_string());
            }
            if o.jvm_args.is_some() {
                o.jvm_args = Some(parse_list(&jvm));
            }
            if o.game_args.is_some() {
                o.game_args = Some(parse_list(&args));
            }
            if o.env.is_some() {
                o.env = Some(parse_env(&env));
            }
            if o.pre_launch_command.is_some() {
                o.pre_launch_command = Some(if pre.trim().is_empty() {
                    None
                } else {
                    Some(pre.trim().to_string())
                });
            }
            if o.post_exit_command.is_some() {
                o.post_exit_command = Some(if post.trim().is_empty() {
                    None
                } else {
                    Some(post.trim().to_string())
                });
            }
            if o.wrapper_command.is_some() {
                o.wrapper_command = Some(if wrapper.trim().is_empty() {
                    None
                } else {
                    Some(wrapper.trim().to_string())
                });
            }
            if o.run_path.is_some() {
                o.run_path = Some(if run_path.trim().is_empty() {
                    None
                } else {
                    Some(PathBuf::from(run_path.trim()))
                });
            }
            if let Some(g) = o.graphics.as_mut() {
                g.renderer = renderer.trim().to_string();
            }
            if o.quick_play.is_some() {
                let text = quick.trim();
                if text.is_empty() {
                    o.quick_play = Some(None);
                } else if let Some(value) = text.strip_prefix("s:") {
                    o.quick_play = Some(Some(QuickPlayConfig::Singleplayer(
                        value.trim().to_string(),
                    )));
                } else if let Some(value) = text.strip_prefix("m:") {
                    o.quick_play =
                        Some(Some(QuickPlayConfig::Multiplayer(value.trim().to_string())));
                } else if let Some(value) = text.strip_prefix("r:") {
                    o.quick_play = Some(Some(QuickPlayConfig::Realms(value.trim().to_string())));
                } else {
                    error = Some("快速游玩格式：s:世界名 / m:服务器地址 / r:RealmID".into());
                }
            }
            updated = Some(o.clone());
        }
        if let Some(message) = error {
            self.set_status(message, true, cx);
            return;
        }
        let _ = updated;
        self.save_store(cx);
        self.set_status("实例设置已保存", false, cx);
        cx.notify();
    }

    fn override_toggle_button(
        &self,
        id: &'static str,
        enabled: bool,
        field: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        MaterialButton::new(id)
            .variant(ButtonVariant::Text)
            .button_size(ButtonSize::Small)
            .child(if enabled {
                t::MANAGE_OVERRIDDEN
            } else {
                t::MANAGE_INHERIT_PRESET
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_instance_override(field, !enabled, window, cx);
            }))
            .into_any_element()
    }

    fn render_manage_game_settings(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(instance) = self.selected_instance().cloned() else {
            return self.manage_empty(cx, "还没有选择实例。请先在“实例列表”中创建或选择一个实例。");
        };
        let o = instance.overrides.clone();
        let resolved = self
            .settings
            .resolve_game_settings(&self.settings.active_preset_id, &o);
        let preset_name = self
            .settings
            .active_preset()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let overridden_labels = o.overridden_fields();

        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            format!("{} - {}", t::MANAGE_GAME_SETTINGS, instance.name),
            Some(
                "每个字段可以继承全局预设，也可以为当前实例单独覆盖。未覆盖字段实时跟随当前预设。",
            ),
        ));
        let mut head = ui::card("manage-gs-head")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        head = head
            .child(ui::stat_row("当前继承的全局预设", preset_name))
            .child(ui::stat_row(
                "实例覆盖项",
                if overridden_labels.is_empty() {
                    "无".to_string()
                } else {
                    overridden_labels.join("、")
                },
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        MaterialButton::new("manage-gs-save")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("save"))
                            .child(t::SAVE)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.save_instance_overrides(cx)),
                            ),
                    )
                    .child(
                        MaterialButton::new("manage-gs-global")
                            .variant(ButtonVariant::Tonal)
                            .child(t::SETTINGS_GLOBAL_GAME)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.navigate(Page::Settings(SettingsTab::GlobalGame), cx);
                            })),
                    )
                    .child(ui::secondary(t::MANAGE_OVERRIDE_HINT)),
            );
        column = column.child(head);

        // ---- Java & memory ----
        let mut basic = ui::card("manage-gs-basic")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        basic = basic.child(ui::section_title(t::MANAGE_JAVA));
        let mut java_chips: Vec<AnyElement> = Vec::new();
        let auto_selected =
            matches!(resolved.java_selection, JavaSelection::Auto) && !o.java_selection.is_some();
        let java_auto_sel = matches!(resolved.java_selection, JavaSelection::Auto);
        java_chips.push(
            choice_chip("manage-gs-java-auto", t::MANAGE_JAVA_AUTO, java_auto_sel)
                .on_toggle(cx.listener(|this, _, _, cx| {
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            target.overrides.java_selection = Some(JavaSelection::Auto);
                        }
                        this.save_store(cx);
                        cx.notify();
                    }
                }))
                .into_any_element(),
        );
        for (index, java) in self.settings.java_installations.iter().enumerate() {
            let path = java.path.clone();
            let selected =
                matches!(&resolved.java_selection, JavaSelection::Manual(p) if p == &java.path);
            let label = format!("Java {} · {}", java.major_version, java.vendor);
            java_chips.push(
                choice_chip(("manage-gs-java", index), label, selected)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        if let Some(inst) = this.selected_instance().cloned() {
                            if let Ok(target) = this.store.instance_mut(&inst.id) {
                                target.overrides.java_selection =
                                    Some(JavaSelection::Manual(path.clone()));
                            }
                            this.save_store(cx);
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
            );
        }
        let _ = auto_selected;
        basic = basic.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(rem(8.))
                .flex_wrap()
                .child(chip_row(java_chips))
                .child(self.override_toggle_button(
                    "manage-gs-java-override",
                    o.java_selection.is_some(),
                    "java_selection",
                    cx,
                )),
        );

        // Memory
        let memory_manual = matches!(o.memory, Some(MemorySetting::Manual(_)));
        let effective_manual = matches!(resolved.memory, MemorySetting::Manual(_));
        let mut memory_chips: Vec<AnyElement> = Vec::new();
        memory_chips.push(
            choice_chip(
                "manage-gs-mem-auto",
                t::MANAGE_MEMORY_AUTO,
                !effective_manual,
            )
            .on_toggle(cx.listener(|this, _, _, cx| {
                if let Some(inst) = this.selected_instance().cloned() {
                    if let Ok(target) = this.store.instance_mut(&inst.id) {
                        target.overrides.memory = Some(MemorySetting::Auto);
                    }
                    this.save_store(cx);
                    cx.notify();
                }
            }))
            .into_any_element(),
        );
        memory_chips.push(
            choice_chip(
                "manage-gs-mem-manual",
                t::MANAGE_MEMORY_MANUAL,
                effective_manual,
            )
            .on_toggle(cx.listener(|this, _, window, cx| {
                let mb = this.inputs.text("game_memory_mb", cx);
                let value = mb.trim().parse::<u32>().unwrap_or_else(|_| {
                    qelvo_core::settings::default_auto_memory_mb(
                        qelvo_core::settings::total_system_memory_mb(),
                    )
                });
                if let Some(inst) = this.selected_instance().cloned() {
                    if let Ok(target) = this.store.instance_mut(&inst.id) {
                        target.overrides.memory = Some(MemorySetting::Manual(value));
                    }
                    this.inputs
                        .set("game_memory_mb", value.to_string(), window, cx);
                    this.save_store(cx);
                    cx.notify();
                }
            }))
            .into_any_element(),
        );
        let manual_value = match resolved.memory {
            MemorySetting::Manual(mb) => mb.to_string(),
            MemorySetting::Auto => String::new(),
        };
        let _ = memory_manual;
        basic = basic
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(chip_row(memory_chips))
                    .child(div().w(px(160.)).child(text_field(
                        "manage-gs-mem-field",
                        self.inputs.entity("game_memory_mb"),
                        t::MANAGE_MEMORY_MB,
                    )))
                    .child(ui::secondary(format!(
                        "自动内存约为 {} MiB（本机共 {} MiB）",
                        qelvo_core::settings::default_auto_memory_mb(
                            qelvo_core::settings::total_system_memory_mb()
                        ),
                        qelvo_core::settings::total_system_memory_mb()
                    )))
                    .when(!manual_value.is_empty(), |d| {
                        d.child(ui::secondary(format!("当前：{manual_value} MiB")))
                    }),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(self.override_toggle_button(
                        "manage-gs-memory-override",
                        o.memory.is_some(),
                        "memory",
                        cx,
                    )),
            );
        column = column.child(basic);

        // ---- Window / visibility / language ----
        let mut window_card = ui::card("manage-gs-window")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        window_card = window_card.child(ui::section_title(t::MANAGE_WINDOW));
        let mut mode_chips: Vec<AnyElement> = Vec::new();
        for (i, mode) in [
            WindowMode::Windowed,
            WindowMode::Borderless,
            WindowMode::Fullscreen,
        ]
        .into_iter()
        .enumerate()
        {
            mode_chips.push(
                choice_chip(
                    ("manage-gs-wmode", i),
                    window_mode_label(mode),
                    resolved.window.mode == mode,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            let mut w = target.overrides.window.clone().unwrap_or_else(|| {
                                this.settings
                                    .resolve_game_settings(
                                        &this.settings.active_preset_id,
                                        &target.overrides,
                                    )
                                    .window
                            });
                            w.mode = mode;
                            target.overrides.window = Some(w);
                        }
                        this.save_store(cx);
                        cx.notify();
                    }
                }))
                .into_any_element(),
            );
        }
        window_card = window_card
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(chip_row(mode_chips))
                    .child(div().w(px(120.)).child(text_field(
                        "manage-gs-w",
                        self.inputs.entity("game_window_w"),
                        "宽",
                    )))
                    .child(div().w(px(120.)).child(text_field(
                        "manage-gs-h",
                        self.inputs.entity("game_window_h"),
                        "高",
                    )))
                    .when(o.window.is_none(), |d| {
                        d.child(ui::secondary(format!(
                            "继承：{}×{}",
                            resolved.window.width, resolved.window.height
                        )))
                    }),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(self.override_toggle_button(
                        "manage-gs-window-override",
                        o.window.is_some(),
                        "window",
                        cx,
                    )),
            );

        // visibility chips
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
            vis_chips.push(
                choice_chip(
                    ("manage-gs-vis", i),
                    visibility_label(vis),
                    resolved.launcher_visibility == vis,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            target.overrides.launcher_visibility = Some(vis);
                        }
                        this.save_store(cx);
                        cx.notify();
                    }
                }))
                .into_any_element(),
            );
        }
        window_card = window_card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(rem(8.))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(ui::label(t::MANAGE_VISIBILITY))
                        .child(chip_row(vis_chips)),
                )
                .child(self.override_toggle_button(
                    "manage-gs-vis-override",
                    o.launcher_visibility.is_some(),
                    "launcher_visibility",
                    cx,
                )),
        );

        // language
        window_card = window_card.child(
            div()
                .flex()
                .items_end()
                .gap(rem(8.))
                .flex_wrap()
                .child(div().w(px(220.)).child(text_field(
                    "manage-gs-lang",
                    self.inputs.entity("game_language"),
                    t::MANAGE_LANGUAGE,
                )))
                .child(ui::secondary(format!("当前：{}", resolved.language)))
                .child(self.override_toggle_button(
                    "manage-gs-lang-override",
                    o.language.is_some(),
                    "language",
                    cx,
                )),
        );
        column = column.child(window_card);

        // ---- Toggles ----
        let mut toggles = ui::card("manage-gs-toggles")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(6.));
        toggles = toggles.child(ui::section_title("启动行为"));
        macro_rules! bool_row {
            ($field:ident, $label:expr, $desc:expr, $id:expr) => {{
                let checked = resolved.$field;
                let overridden = o.$field.is_some();
                let field_name = stringify!($field);
                let row = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(rem(12.))
                            .flex_wrap()
                            .child(
                                MaterialSwitch::new(ElementId::Name($id.into()), $label)
                                    .checked(checked)
                                    .on_change(cx.listener(move |this, value: &bool, _, cx| {
                                        if let Some(inst) = this.selected_instance().cloned() {
                                            if let Ok(target) = this.store.instance_mut(&inst.id) {
                                                let o = &mut target.overrides;
                                                match field_name {
                                                    "show_game_log" => {
                                                        o.show_game_log = Some(*value)
                                                    }
                                                    "debug_log" => o.debug_log = Some(*value),
                                                    "integrity_check" => {
                                                        o.integrity_check = Some(*value)
                                                    }
                                                    _ => {}
                                                }
                                            }
                                            this.save_store(cx);
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(ui::secondary($desc)),
                    )
                    .child(self.override_toggle_button($id, overridden, field_name, cx));
                toggles = toggles.child(row);
            }};
        }
        bool_row!(
            show_game_log,
            t::MANAGE_SHOW_LOG,
            "在启动器中显示游戏输出窗口",
            "manage-gs-show-log"
        );
        bool_row!(
            debug_log,
            t::MANAGE_DEBUG_LOG,
            "保留更详细的调试信息",
            "manage-gs-debug-log"
        );
        bool_row!(
            integrity_check,
            t::MANAGE_INTEGRITY,
            "启动前校验游戏文件完整性",
            "manage-gs-integrity"
        );
        column = column.child(toggles);

        // ---- Advanced ----
        let mut adv = ui::card("manage-gs-advanced")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        adv = adv.child(ui::section_title(t::MANAGE_ADVANCED));
        macro_rules! text_override_row {
            ($field:ident, $input:expr, $label:expr, $id:expr) => {{
                adv = adv.child(
                    div()
                        .flex()
                        .items_end()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(div().flex_1().min_w(px(220.)).child(text_field(
                            $id,
                            self.inputs.entity($input),
                            $label,
                        )))
                        .child(self.override_toggle_button(
                            $id,
                            o.$field.is_some(),
                            stringify!($field),
                            cx,
                        )),
                );
            }};
        }
        text_override_row!(
            run_path,
            "game_run_path",
            t::MANAGE_RUN_PATH,
            "manage-gs-runpath"
        );
        text_override_row!(
            game_args,
            "game_args",
            t::MANAGE_GAME_ARGS,
            "manage-gs-gameargs"
        );
        text_override_row!(
            jvm_args,
            "game_jvm_args",
            t::MANAGE_JVM_ARGS,
            "manage-gs-jvmargs"
        );
        text_override_row!(
            env,
            "game_env",
            "环境变量（KEY=VALUE，用 ; 分隔）",
            "manage-gs-env"
        );
        text_override_row!(
            pre_launch_command,
            "game_pre_cmd",
            t::MANAGE_PRE_CMD,
            "manage-gs-pre"
        );
        text_override_row!(
            post_exit_command,
            "game_post_cmd",
            t::MANAGE_POST_CMD,
            "manage-gs-post"
        );
        text_override_row!(
            wrapper_command,
            "game_wrapper",
            t::MANAGE_WRAPPER_CMD,
            "manage-gs-wrapper"
        );
        text_override_row!(
            quick_play,
            "game_quick_play",
            "快速游玩（s:世界名 / m:服务器 / r:Realm）",
            "manage-gs-quick"
        );

        // Priority chips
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
            pri_chips.push(
                choice_chip(
                    ("manage-gs-prio", i),
                    priority_label(p),
                    resolved.process_priority == p,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            target.overrides.process_priority = Some(p);
                        }
                        this.save_store(cx);
                        cx.notify();
                    }
                }))
                .into_any_element(),
            );
        }
        adv = adv.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(rem(8.))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(ui::label(t::MANAGE_PRIORITY))
                        .child(chip_row(pri_chips)),
                )
                .child(self.override_toggle_button(
                    "manage-gs-prio-override",
                    o.process_priority.is_some(),
                    "process_priority",
                    cx,
                )),
        );
        adv = adv.child(ui::secondary("自定义命令会按 shell 语义执行（Windows 为 cmd /C，其他系统为 sh -c）；整合包和主题包不会自动写入命令。"));
        column = column.child(adv);

        // ---- Graphics ----
        let mut graphics = ui::card("manage-gs-graphics")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        graphics = graphics.child(ui::section_title(t::MANAGE_GRAPHICS));
        let mut api_chips: Vec<AnyElement> = Vec::new();
        for (i, api) in [GraphicsApi::Auto, GraphicsApi::OpenGl, GraphicsApi::Vulkan]
            .into_iter()
            .enumerate()
        {
            api_chips.push(
                choice_chip(
                    ("manage-gs-api", i),
                    graphics_label(api),
                    resolved.graphics.api == api,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            let mut g = target.overrides.graphics.clone().unwrap_or_else(|| {
                                this.settings
                                    .resolve_game_settings(
                                        &this.settings.active_preset_id,
                                        &target.overrides,
                                    )
                                    .graphics
                            });
                            g.api = api;
                            target.overrides.graphics = Some(g);
                        }
                        this.save_store(cx);
                        cx.notify();
                    }
                }))
                .into_any_element(),
            );
        }
        let prefer_gpu = resolved.graphics.prefer_high_performance_gpu;
        graphics = graphics
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(ui::label(t::MANAGE_GRAPHICS_API))
                            .child(chip_row(api_chips)),
                    )
                    .child(self.override_toggle_button(
                        "manage-gs-graphics-override",
                        o.graphics.is_some(),
                        "graphics",
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().w(px(260.)).child(text_field(
                        "manage-gs-renderer",
                        self.inputs.entity("game_renderer"),
                        t::MANAGE_RENDERER,
                    )))
                    .child(
                        MaterialSwitch::new("manage-gs-gpu", t::MANAGE_HIGH_PERF_GPU)
                            .checked(prefer_gpu)
                            .on_change(cx.listener(|this, value: &bool, _, cx| {
                                if let Some(inst) = this.selected_instance().cloned() {
                                    if let Ok(target) = this.store.instance_mut(&inst.id) {
                                        let mut g =
                                            target.overrides.graphics.clone().unwrap_or_else(
                                                || {
                                                    this.settings
                                                        .resolve_game_settings(
                                                            &this.settings.active_preset_id,
                                                            &target.overrides,
                                                        )
                                                        .graphics
                                                },
                                            );
                                        g.prefer_high_performance_gpu = *value;
                                        target.overrides.graphics = Some(g);
                                    }
                                    this.save_store(cx);
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(ui::secondary(t::MANAGE_GRAPHICS_UNSUPPORTED));
        column = column.child(graphics);

        let handle = self.scroll_handle("manage");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("manage", handle, content))
            .into_any_element()
    }

    fn manage_empty(&self, _cx: &mut Context<Self>, text: &str) -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(rem(24.))
            .gap(rem(16.))
            .child(ui::page_header(t::MANAGE_TITLE, Some(text)))
            .child(ui::empty_state("manage-empty", text))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Automatic loader installation
    // ------------------------------------------------------------------

    fn set_loader_kind(&mut self, kind: LoaderKind, _cx: &mut Context<Self>) {
        self.ui.loader_kind = kind;
        self.ui.loader_versions.clear();
        self.ui.selected_loader_version = None;
        self.ui.loader_status = None;
        if let Some(instance) = self.selected_instance() {
            self.ui.companions = companion_components(kind, &instance.base_version);
        }
    }

    fn fetch_loader_versions(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status("请先选择实例", true, cx);
            return;
        };
        let kind = self.ui.loader_kind;
        if kind == LoaderKind::Vanilla {
            self.set_status("请选择要安装的加载器", true, cx);
            return;
        }
        self.ui.loader_loading = true;
        self.ui.loader_status = None;
        self.pending_refreshes += 1;
        self.runtime.send(Command::FetchLoaderVersions {
            loader: kind,
            mc_version: instance.base_version.clone(),
            http: self.http(),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn install_selected_loader(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status("请先选择实例", true, cx);
            return;
        };
        let kind = self.ui.loader_kind;
        let Some(version) = self.ui.selected_loader_version.clone() else {
            self.set_status("请先获取并选择一个加载器版本", true, cx);
            return;
        };
        let existing: Vec<LoaderKind> = instance
            .loader
            .iter()
            .map(|l| l.kind)
            .filter(|k| *k != kind)
            .collect();
        if let Err(e) = loaders::check_loader_compatibility(kind, &instance.base_version, &existing)
        {
            self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx);
            return;
        }
        let resolved = self
            .settings
            .resolve_game_settings(&self.settings.active_preset_id, &instance.overrides);
        let required_java = self
            .required_java_major_for_instance(&instance)
            .unwrap_or(17);
        let java = match &resolved.java_selection {
            JavaSelection::Manual(path) => Some(path.clone()),
            JavaSelection::Auto => {
                qelvo_core::java::select_java(&self.settings.java_installations, required_java)
                    .map(|j| j.path.clone())
            }
        };
        let run_installer = matches!(kind, LoaderKind::Forge | LoaderKind::NeoForge);
        let cancel = CancellationToken::new();
        let title = format!("安装 {} {}", kind.label(), version);
        let id = self.start_job(title, cancel.clone(), None, Some(instance.id.clone()), cx);
        self.ui.loader_loading = true;
        self.pending_refreshes += 1;
        self.runtime.send(Command::InstallLoader {
            id,
            paths: self.paths.clone(),
            store: self.store.clone(),
            instance_id: instance.id.clone(),
            kind,
            version,
            run_installer,
            java,
            http: self.http(),
            cancel,
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn install_companion(
        &mut self,
        component: loaders::CompanionComponent,
        cx: &mut Context<Self>,
    ) {
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status("请先选择实例", true, cx);
            return;
        };
        let project_id = match component.id.as_str() {
            "fabric-api" => "P7dR8mSH",
            "qsl" => "qsl",
            other => other,
        }
        .to_string();
        let target_dir = self.instance_game_dir(&instance).join(component.target_dir);
        let loader = Some(instance.base_version.clone());
        let _ = loader;
        let loader_arg = Some(component.loader.label().to_ascii_lowercase());
        let cancel = CancellationToken::new();
        let title = format!("安装配套项 {}", component.name);
        let id = self.start_job(title, cancel.clone(), None, Some(instance.id.clone()), cx);
        self.pending_refreshes += 1;
        self.runtime.send(Command::InstallCompanion {
            id,
            project_id,
            mc_version: instance.base_version.clone(),
            loader: loader_arg,
            target_dir,
            http: self.http(),
            options: self.download_options(),
            cancel,
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn install_local_installer(&mut self, cx: &mut Context<Self>) {
        let raw = self.inputs.text("local_installer_path", cx);
        let path = PathBuf::from(raw.trim());
        if raw.trim().is_empty() || !path.is_file() {
            self.set_status("请填写存在的本地安装包路径（.jar/.zip）", true, cx);
            return;
        }
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status("请先选择实例", true, cx);
            return;
        };
        let resolved = self
            .settings
            .resolve_game_settings(&self.settings.active_preset_id, &instance.overrides);
        let required_java = self
            .required_java_major_for_instance(&instance)
            .unwrap_or(17);
        let java = match &resolved.java_selection {
            JavaSelection::Manual(p) => p.clone(),
            JavaSelection::Auto => {
                match qelvo_core::java::select_java(
                    &self.settings.java_installations,
                    required_java,
                )
                .or_else(|| {
                    self.settings
                        .java_installations
                        .iter()
                        .find(|j| !j.disabled)
                }) {
                    Some(j) => j.path.clone(),
                    None => {
                        self.set_status("没有可用的 Java 来运行本地安装器", true, cx);
                        return;
                    }
                }
            }
        };
        let game_dir = self.instance_game_dir(&instance);
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "local_installer".into(),
            task: Box::new(move || {
                let mut command = loaders::accept_local_installer(&path, &java)?;
                let output = command
                    .current_dir(&game_dir)
                    .output()
                    .map_err(|e| anyhow::anyhow!("启动本地安装器失败：{e}"))?;
                if !output.status.success() {
                    anyhow::bail!("本地安装器返回失败状态：{}", output.status);
                }
                Ok("本地安装器已运行完成，请刷新实例列表查看结果。".to_string())
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn render_auto_install(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(instance) = self.selected_instance().cloned() else {
            return self.manage_empty(cx, "还没有选择实例。请先在“实例列表”中创建或选择一个实例。");
        };
        if self.ui.companions.is_empty() && self.ui.loader_kind != LoaderKind::Vanilla {
            self.ui.companions = companion_components(self.ui.loader_kind, &instance.base_version);
        }
        let mc_version = instance.base_version.clone();
        let current_loader = instance
            .loader
            .as_ref()
            .map(|l| format!("{} {}", l.kind.label(), l.version));
        let kind = self.ui.loader_kind;
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::MANAGE_AUTO_INSTALL_TITLE,
            Some("支持 Fabric、Quilt、Forge、NeoForge、OptiFine、LiteLoader、Cleanroom、Legacy Fabric 及配套项。"),
        ));
        column = column.child(ui::warning_box(
            "manage-ai-warning",
            t::MANAGE_INSTALL_WARNING,
        ));

        let mut overview = ui::card("manage-ai-overview")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(4.));
        overview = overview
            .child(ui::stat_row("实例", instance.name.clone()))
            .child(ui::stat_row("Minecraft 版本", mc_version.clone()))
            .child(ui::stat_row(
                "当前已安装加载器",
                current_loader.unwrap_or_else(|| "无（原版）".into()),
            ));
        column = column.child(overview);

        // Loader kind selection.
        let mut kind_card = ui::card("manage-ai-kinds")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        kind_card = kind_card.child(ui::section_title(t::MANAGE_LOADER_KIND));
        let mut chips: Vec<AnyElement> = Vec::new();
        for (i, k) in LOADER_KINDS.iter().copied().enumerate() {
            let kind_label = k.label().to_string();
            chips.push(
                choice_chip(("manage-ai-kind", i), kind_label, kind == k)
                    .on_toggle(cx.listener(move |this, _, _, cx| this.set_loader_kind(k, cx)))
                    .into_any_element(),
            );
        }
        kind_card = kind_card.child(chip_row(chips));
        kind_card = kind_card.child(
            div()
                .flex()
                .items_center()
                .gap(rem(8.))
                .flex_wrap()
                .child(
                    MaterialButton::new("manage-ai-fetch")
                        .variant(ButtonVariant::Filled)
                        .icon(crate::app::symbol("refresh"))
                        .disabled(self.ui.loader_loading)
                        .child(t::MANAGE_FETCH_VERSIONS)
                        .on_click(cx.listener(|this, _, _, cx| this.fetch_loader_versions(cx))),
                )
                .when(self.ui.loader_loading, |d| {
                    d.child(ui::secondary(t::LOADING))
                }),
        );
        column = column.child(kind_card);

        // Version list.
        let mut versions_card = ui::card("manage-ai-versions")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        versions_card = versions_card.child(ui::section_title(t::MANAGE_LOADER_VERSION));
        if let Some(status) = &self.ui.loader_status {
            versions_card = versions_card.child(ui::error_box("manage-ai-status", status.clone()));
        }
        if self.ui.loader_versions.is_empty() {
            versions_card = versions_card.child(ui::secondary(if self.ui.loader_loading {
                t::LOADING
            } else {
                t::MANAGE_INSTALL_STATE_EMPTY
            }));
        }
        let mut version_chips: Vec<AnyElement> = Vec::new();
        for (i, available) in self.ui.loader_versions.iter().take(30).enumerate() {
            let version = available.version.clone();
            let selected = self.ui.selected_loader_version.as_deref() == Some(version.as_str());
            let label = if available.stable {
                version.clone()
            } else {
                format!("{version}（测试版）")
            };
            version_chips.push(
                choice_chip(("manage-ai-version", i), label, selected)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        this.ui.selected_loader_version = Some(version.clone());
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        if !version_chips.is_empty() {
            versions_card = versions_card.child(
                div()
                    .id("manage-ai-version-scroll")
                    .max_h(px(200.))
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(rem(6.))
                            .children(version_chips),
                    ),
            );
        }
        versions_card = versions_card.child(
            MaterialButton::new("manage-ai-install")
                .variant(ButtonVariant::Filled)
                .icon(crate::app::symbol("download"))
                .disabled(self.ui.loader_loading || self.ui.selected_loader_version.is_none())
                .child(t::MANAGE_INSTALL_LOADER)
                .on_click(cx.listener(|this, _, _, cx| this.install_selected_loader(cx))),
        );
        column = column.child(versions_card);

        // Companion components.
        let companions = companion_components(kind, &mc_version);
        let mut comp_card = ui::card("manage-ai-companions")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        comp_card = comp_card.child(ui::section_title(t::MANAGE_COMPANIONS));
        if companions.is_empty() {
            comp_card = comp_card.child(ui::secondary("当前加载器没有需要自动安装的配套项。"));
        }
        for (i, component) in companions.into_iter().enumerate() {
            let clone = component.clone();
            comp_card = comp_card.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(8.))
                    .flex_wrap()
                    .p(rem(8.))
                    .rounded(RADIUS_CARD)
                    .bg(color(ColorRole::SURFACE_CONTAINER))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(ui::label(component.name.clone()))
                            .child(ui::secondary(component.description.clone())),
                    )
                    .child(
                        MaterialButton::new(("manage-ai-companion", i))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t::MANAGE_INSTALL_COMPANION)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.install_companion(clone.clone(), cx);
                            })),
                    ),
            );
        }
        column = column.child(comp_card);

        // Local installer.
        let mut local = ui::card("manage-ai-local")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        local = local
            .child(ui::section_title(t::MANAGE_LOCAL_INSTALLER))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().flex_1().min_w(px(240.)).child(text_field(
                        "manage-ai-local-field",
                        self.inputs.entity("local_installer_path"),
                        t::MANAGE_LOCAL_INSTALLER_PH,
                    )))
                    .child(
                        MaterialButton::new("manage-ai-local-install")
                            .variant(ButtonVariant::Tonal)
                            .child(t::MANAGE_INSTALL_LOCAL)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.install_local_installer(cx)),
                            ),
                    ),
            )
            .child(ui::secondary(
                "本地安装包不可信：仅校验文件头并在独立目录中通过 Java 运行，不会通过 shell 执行。",
            ));
        column = column.child(local);

        let handle = self.scroll_handle("manage");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("manage", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Worlds tab (link to the dedicated Worlds page)
    // ------------------------------------------------------------------

    fn render_manage_worlds(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(instance) = self.selected_instance().cloned() else {
            return self.manage_empty(cx, "还没有选择实例。请先在“实例列表”中创建或选择一个实例。");
        };
        let saves = self.instance_game_dir(&instance).join("saves");
        let worlds = self.worlds.len();
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            format!("{} - {}", t::MANAGE_WORLDS_TITLE, instance.name),
            Some("世界信息、备份恢复、数据包管理和直接进入世界在专属世界页完成。"),
        ));
        column = column.child(
            ui::card("manage-worlds-card")
                .p(rem(16.))
                .flex()
                .flex_col()
                .gap(rem(8.))
                .child(ui::stat_row("世界目录", saves.display().to_string()))
                .child(ui::stat_row("已发现世界", format!("{worlds} 个")))
                .child(
                    div()
                        .flex()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(
                            MaterialButton::new("manage-worlds-open")
                                .variant(ButtonVariant::Filled)
                                .icon(crate::app::symbol("public"))
                                .child(t::MANAGE_WORLDS_OPEN_MANAGE)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_world_detail();
                                    this.navigate(Page::Worlds(WorldTab::Info), cx);
                                })),
                        )
                        .child(
                            MaterialButton::new("manage-worlds-folder")
                                .variant(ButtonVariant::Tonal)
                                .icon(crate::app::symbol("folder_open"))
                                .child(t::MANAGE_OPEN_FOLDER)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let _ = std::fs::create_dir_all(&saves);
                                    this.open_path_task(saves.clone(), cx);
                                })),
                        ),
                )
                .child(ui::secondary(if worlds == 0 {
                    t::MANAGE_WORLDS_EMPTY
                } else {
                    "点击“世界管理”进入世界页。"
                })),
        );
        let handle = self.scroll_handle("manage");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("manage", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Schematics
    // ------------------------------------------------------------------

    fn create_schematic_folder(&mut self, cx: &mut Context<Self>) {
        let name = self.inputs.text("schem_folder", cx).trim().to_string();
        if name.is_empty() {
            self.set_status("请填写文件夹名称", true, cx);
            return;
        }
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status("请先选择实例", true, cx);
            return;
        };
        let root = self.instance_game_dir(&instance).join("schematics");
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "schem_folder".into(),
            task: Box::new(move || {
                let path = qelvo_core::content::create_schematic_folder(&root, &name)?;
                Ok(format!("已创建原理图文件夹 {}", path.display()))
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn render_manage_schematics(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(instance) = self.selected_instance().cloned() else {
            return self.manage_empty(cx, "还没有选择实例。请先在“实例列表”中创建或选择一个实例。");
        };
        let game_dir = self.instance_game_dir(&instance);
        let root = game_dir.join("schematics");
        let schematics: Vec<SchematicEntry> = self.schematics.clone();
        let selected = self.ui.selected_schematic.clone();
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::MANAGE_SCHEMATICS_TITLE,
            Some("读取 .schem、.nbt、.litematic 结构信息，并可按文件夹整理；也可将本地原理图拖入窗口导入。"),
        ));

        let mut tools = ui::card("manage-schem-tools")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        tools = tools.child(
            div()
                .flex()
                .items_end()
                .gap(rem(8.))
                .flex_wrap()
                .child(div().w(px(240.)).child(text_field(
                    "manage-schem-folder",
                    self.inputs.entity("schem_folder"),
                    t::MANAGE_SCHEMATICS_FOLDER_NAME_PH,
                )))
                .child(
                    MaterialButton::new("manage-schem-create-folder")
                        .variant(ButtonVariant::Tonal)
                        .icon(crate::app::symbol("create_new_folder"))
                        .child(t::MANAGE_SCHEMATICS_NEW_FOLDER)
                        .on_click(cx.listener(|this, _, _, cx| this.create_schematic_folder(cx))),
                )
                .child(
                    MaterialButton::new("manage-schem-open")
                        .variant(ButtonVariant::Text)
                        .icon(crate::app::symbol("folder_open"))
                        .child(t::MANAGE_OPEN_FOLDER)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let _ = std::fs::create_dir_all(&root);
                            this.open_path_task(root.clone(), cx);
                        })),
                )
                .child(
                    MaterialButton::new("manage-schem-refresh")
                        .variant(ButtonVariant::Text)
                        .icon(crate::app::symbol("refresh"))
                        .child(t::REFRESH)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.refresh_instance_data(cx);
                            cx.notify();
                        })),
                ),
        );
        tools = tools.child(ui::secondary(
            "将 .schem / .nbt / .litematic 文件拖到窗口即可添加到 schematics 目录。",
        ));
        column = column.child(tools);

        let mut list = ui::card("manage-schem-list")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        list = list.child(ui::section_title(format!(
            "原理图列表（{}）",
            schematics.len()
        )));
        if schematics.is_empty() {
            list = list.child(ui::empty_state(
                "manage-schem-empty",
                t::MANAGE_SCHEMATICS_EMPTY,
            ));
        }
        for (index, entry) in schematics.iter().enumerate() {
            let path = entry.path.clone();
            let is_selected = selected.as_deref() == Some(entry.name.as_str());
            let info = &entry.info;
            let info_text = if info.ok {
                let mut parts = vec![info.format.clone()];
                if let Some((x, y, z)) = info.dimensions {
                    parts.push(format!("{x}×{y}×{z}"));
                }
                if let Some(palette) = info.palette_size {
                    parts.push(format!("{palette} 种方块"));
                }
                parts.join(" · ")
            } else {
                "无法解析结构信息".to_string()
            };
            let path_sel = path.clone();
            let path_move = path.clone();
            let path_del = path.clone();
            let path_nbt = path.clone();
            list = list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(4.))
                    .p(rem(8.))
                    .rounded(RADIUS_CARD)
                    .bg(color(ColorRole::SURFACE_CONTAINER))
                    .when(is_selected, |d| {
                        d.border_1().border_color(color(ColorRole::PRIMARY))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(ui::label(entry.name.clone()))
                                    .child(ui::secondary(format!(
                                        "{}{} · {} · {}",
                                        if entry.relative_dir.is_empty() {
                                            "根目录".to_string()
                                        } else {
                                            entry.relative_dir.clone()
                                        },
                                        "",
                                        ui::format_bytes(entry.size),
                                        info_text
                                    ))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(rem(4.))
                                    .flex_wrap()
                                    .child(
                                        choice_chip(
                                            ("manage-schem-select", index),
                                            if is_selected { "已选" } else { t::SELECT },
                                            is_selected,
                                        )
                                        .on_toggle(
                                            cx.listener(move |this, _, _, cx| {
                                                this.ui.selected_schematic = Some(
                                                    path_sel
                                                        .file_name()
                                                        .map(|n| n.to_string_lossy().into_owned())
                                                        .unwrap_or_default(),
                                                );
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .child(
                                        MaterialButton::new(("manage-schem-move", index))
                                            .variant(ButtonVariant::Text)
                                            .button_size(ButtonSize::Small)
                                            .child(t::MANAGE_SCHEMATICS_MOVE)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if let Some(entry) = this
                                                    .schematics
                                                    .iter()
                                                    .find(|s| s.path == path_move)
                                                    .cloned()
                                                {
                                                    this.ui.selected_schematic =
                                                        Some(entry.name.clone());
                                                    this.inputs.set(
                                                        "schem_move_target",
                                                        entry.relative_dir.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                    this.ui.schematic_move_target =
                                                        entry.relative_dir.clone();
                                                    this.modal = Some(Modal::SchematicMove {
                                                        path: entry.path.clone(),
                                                    });
                                                } else {
                                                    let _ = window;
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        MaterialButton::new(("manage-schem-nbt", index))
                                            .variant(ButtonVariant::Text)
                                            .button_size(ButtonSize::Small)
                                            .child("NBT 信息")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.open_path_task(path_nbt.clone(), cx);
                                            })),
                                    )
                                    .child(
                                        MaterialButton::new(("manage-schem-delete", index))
                                            .variant(ButtonVariant::Text)
                                            .tone(ButtonTone::Danger)
                                            .button_size(ButtonSize::Small)
                                            .child(t::DELETE)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.modal = Some(Modal::Confirm {
                                                    title: "删除原理图".into(),
                                                    body: format!(
                                                        "确定删除原理图 {}？",
                                                        path_del
                                                            .file_name()
                                                            .map(|n| n
                                                                .to_string_lossy()
                                                                .into_owned())
                                                            .unwrap_or_default()
                                                    ),
                                                    confirm_label: t::DELETE.to_string(),
                                                    danger: true,
                                                    action: ConfirmAction::DeleteSchematic {
                                                        path: path_del.clone(),
                                                    },
                                                });
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    ),
            );
        }
        column = column.child(list);

        if let Some(name) = &selected
            && let Some(entry) = schematics.iter().find(|s| &s.name == name)
        {
            let mut detail = ui::card("manage-schem-detail")
                .p(rem(16.))
                .flex()
                .flex_col()
                .gap(rem(4.));
            detail = detail
                .child(ui::section_title(t::SCHEMATIC_INFO))
                .child(ui::stat_row("名称", entry.name.clone()))
                .child(ui::stat_row("路径", entry.path.display().to_string()))
                .child(ui::stat_row("格式", entry.info.format.clone()))
                .child(ui::stat_row(
                    "尺寸",
                    entry
                        .info
                        .dimensions
                        .map(|(x, y, z)| format!("{x} × {y} × {z}"))
                        .unwrap_or_else(|| "未知".into()),
                ))
                .child(ui::stat_row(
                    "调色板",
                    entry
                        .info
                        .palette_size
                        .map(|n| format!("{n} 种"))
                        .unwrap_or_else(|| "未知".into()),
                ));
            column = column.child(detail);
        }

        let handle = self.scroll_handle("manage");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .id("manage-schem-drop")
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .on_drop::<ExternalPaths>(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                let mut ok = 0usize;
                let mut last_err = None;
                for source in paths.paths() {
                    let Some(instance) = this.selected_instance().cloned() else {
                        break;
                    };
                    let dir = this.instance_game_dir(&instance).join("schematics");
                    match qelvo_core::content::add_content_file(
                        &dir,
                        source,
                        qelvo_core::content::ContentKind::Schematic,
                    ) {
                        Ok(_) => ok += 1,
                        Err(e) => last_err = Some(e.to_string()),
                    }
                }
                this.refresh_instance_data(cx);
                if let Some(err) = last_err {
                    this.set_status(
                        format!("已导入 {ok} 个原理图；部分失败：{err}"),
                        ok == 0,
                        cx,
                    );
                } else {
                    this.set_status(format!("已导入 {ok} 个原理图"), false, cx);
                }
                cx.notify();
            }))
            .child(scroll_page("manage", handle, content))
            .into_any_element()
    }
}
