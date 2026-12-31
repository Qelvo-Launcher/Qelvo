//! Instance management page: game settings with preset inheritance, automatic
//! loader installation, schematic organisation and shared content management.

use crate::app::{AppView, ConfirmAction, Modal, OverlayPanel};
use crate::components::{
    ItemRow, SettingOption, dropdown_row, dropdown_row_with_extra, expandable_row,
    expandable_row_with_extra, leading_icon, raw_tile, section_group, section_rows,
    set_settings_open, toggle_settings_open,
};
use crate::nav::*;
use crate::pages::{BrowseRequest, browse_button_for, scroll_page, text_field};
use crate::runtime::Command;
use crate::t;
use crate::theme::{self, *};
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::content::SchematicEntry;
use qelvo_core::download::CancellationToken;
use qelvo_core::instances::LoaderKind;
use qelvo_core::loaders::{self, companion_components};
use qelvo_core::settings::{
    GraphicsApi, JavaSelection, LauncherVisibility, MemorySetting, ProcessPriority,
    QuickPlayConfig, WindowMode,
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

pub fn visibility_label(v: LauncherVisibility) -> String {
    match v {
        LauncherVisibility::KeepOpen => t!("manage.keep_open"),
        LauncherVisibility::Minimize => t!("common.minimize"),
        LauncherVisibility::Hide => t!("manage.hide"),
        LauncherVisibility::Close => t!("manage.close_launcher"),
    }
}

pub fn window_mode_label(m: WindowMode) -> String {
    match m {
        WindowMode::Windowed => t!("manage.window"),
        WindowMode::Borderless => t!("manage.borderless"),
        WindowMode::Fullscreen => t!("manage.fullscreen"),
    }
}

pub fn priority_label(p: ProcessPriority) -> String {
    match p {
        ProcessPriority::Low => t!("manage.low"),
        ProcessPriority::BelowNormal => t!("manage.below_normal"),
        ProcessPriority::Normal => t!("manage.normal"),
        ProcessPriority::AboveNormal => t!("manage.above_normal"),
        ProcessPriority::High => t!("manage.high"),
    }
}

pub fn graphics_api_description(g: GraphicsApi) -> String {
    match g {
        GraphicsApi::Auto => t!("settings.game.graphics_api_auto_desc"),
        GraphicsApi::OpenGl => t!("settings.game.graphics_api_opengl_desc"),
        GraphicsApi::Vulkan => t!("settings.game.graphics_api_vulkan_desc"),
    }
}

pub fn priority_description(p: ProcessPriority) -> String {
    match p {
        ProcessPriority::Low => t!("settings.game.priority_low_desc"),
        ProcessPriority::BelowNormal => t!("settings.game.priority_below_normal_desc"),
        ProcessPriority::Normal => t!("settings.game.priority_normal_desc"),
        ProcessPriority::AboveNormal => t!("settings.game.priority_above_normal_desc"),
        ProcessPriority::High => t!("settings.game.priority_high_desc"),
    }
}

pub fn graphics_label(g: GraphicsApi) -> String {
    match g {
        GraphicsApi::Auto => t!("manage.memory_auto"),
        GraphicsApi::OpenGl => "OpenGL".to_string(),
        GraphicsApi::Vulkan => "Vulkan".to_string(),
    }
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
                "allow_auto_agent" => {
                    o.allow_auto_agent = enable.then_some(resolved.allow_auto_agent);
                }
                "disable_auto_game_options" => {
                    o.disable_auto_game_options =
                        enable.then_some(resolved.disable_auto_game_options);
                }
                "not_use_javaw" => {
                    o.not_use_javaw = enable.then_some(resolved.not_use_javaw);
                }
                "no_jvm_args" => {
                    o.no_jvm_args = enable.then_some(resolved.no_jvm_args);
                }
                "no_optimizing_jvm_args" => {
                    o.no_optimizing_jvm_args = enable.then_some(resolved.no_optimizing_jvm_args);
                }
                "not_check_jvm" => {
                    o.not_check_jvm = enable.then_some(resolved.not_check_jvm);
                }
                "memory_limits" => {
                    if enable {
                        o.min_memory_mb = Some(resolved.min_memory_mb);
                        o.metaspace_mb = Some(resolved.metaspace_mb);
                        prefill.push((
                            "game_min_memory",
                            resolved
                                .min_memory_mb
                                .map(|v| v.to_string())
                                .unwrap_or_default(),
                        ));
                        prefill.push((
                            "game_metaspace",
                            resolved
                                .metaspace_mb
                                .map(|v| v.to_string())
                                .unwrap_or_default(),
                        ));
                    } else {
                        o.min_memory_mb = None;
                        o.metaspace_mb = None;
                    }
                }
                "use_custom_natives_dir" => {
                    o.use_custom_natives_dir = enable.then_some(resolved.use_custom_natives_dir);
                }
                "natives_directory" => {
                    o.natives_directory = if enable {
                        Some(resolved.natives_directory.clone())
                    } else {
                        None
                    };
                    if enable {
                        prefill.push((
                            "game_natives_dir",
                            resolved
                                .natives_directory
                                .as_ref()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ));
                    }
                }
                "not_patch_natives" => {
                    o.not_patch_natives = enable.then_some(resolved.not_patch_natives);
                }
                "use_native_glfw" => {
                    o.use_native_glfw = enable.then_some(resolved.use_native_glfw);
                }
                "use_native_openal" => {
                    o.use_native_openal = enable.then_some(resolved.use_native_openal);
                }
                _ => {}
            }
        }
        for (key, value) in prefill {
            self.inputs.set(key, value, window, cx);
        }
        self.ui.settings_instance_loaded = None;
        self.save_store(cx);
        cx.notify();
    }

    pub(super) fn apply_instance_overrides(&mut self, announce: bool, cx: &mut Context<Self>) {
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
        let min_memory = self.inputs.text("game_min_memory", cx);
        let metaspace = self.inputs.text("game_metaspace", cx);
        let natives = self.inputs.text("game_natives_dir", cx);
        let mut error: Option<String> = None;
        let mut set_error = |message: String| {
            if error.is_none() {
                error = Some(message);
            }
        };
        let before = instance.overrides.clone();
        if let Ok(target) = self.store.instance_mut(&instance.id) {
            let o = &mut target.overrides;
            if let Some(MemorySetting::Manual(_mb)) = o.memory {
                match memory_text.trim().parse::<u32>() {
                    Ok(v) if v >= 256 => o.memory = Some(MemorySetting::Manual(v)),
                    _ => set_error(t!("manage.memory_must_be_an_integer_256")),
                }
            }
            if let Some(w) = o.window.as_mut() {
                if let Ok(v) = width_text.trim().parse::<u32>() {
                    w.width = v.max(320);
                } else {
                    set_error(t!("manage.window_width_must_be_an_integer"));
                }
                if let Ok(v) = height_text.trim().parse::<u32>() {
                    w.height = v.max(240);
                } else {
                    set_error(t!("manage.window_height_must_be_an_integer"));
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
                    set_error(t!("manage.quick_play_format_s_world_name"));
                }
            }
            let parse_optional_mb = |text: &str| -> Result<Option<u32>, String> {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    return Ok(None);
                }
                match trimmed.parse::<u32>() {
                    Ok(v) if v <= 1_048_576 => Ok(Some(v)),
                    _ => Err(t!("game_settings.optional_memory_invalid")),
                }
            };
            if o.min_memory_mb.is_some() {
                match parse_optional_mb(&min_memory) {
                    Ok(v) => o.min_memory_mb = Some(v),
                    Err(e) => set_error(e),
                }
            }
            if o.metaspace_mb.is_some() {
                match parse_optional_mb(&metaspace) {
                    Ok(v) => o.metaspace_mb = Some(v),
                    Err(e) => set_error(e),
                }
            }
            if o.natives_directory.is_some() {
                let trimmed = natives.trim();
                o.natives_directory = Some(if trimmed.is_empty() {
                    None
                } else {
                    Some(PathBuf::from(trimmed))
                });
            }
        }
        let changed = self
            .store
            .instance(&instance.id)
            .is_some_and(|current| current.overrides != before);
        if changed {
            self.save_store(cx);
        }
        if let Some(message) = error
            && announce
        {
            self.set_status(message, true, cx);
        }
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
                t!("manage.overridden")
            } else {
                t!("manage.inherit_preset")
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_instance_override(field, !enabled, window, cx);
            }))
            .into_any_element()
    }

    fn render_manage_game_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(instance) = self.selected_instance().cloned() else {
            return self.manage_empty(cx, &t!("manage.no_instance_selected_create_or_select"));
        };
        let o = instance.overrides.clone();
        let resolved = self
            .settings
            .resolve_game_settings(&self.settings.active_preset_id, &o);
        let instance_key = format!("{}:{}", instance.id, self.settings.active_preset_id);
        if self.ui.settings_instance_loaded.as_deref() != Some(instance_key.as_str()) {
            self.prefill_game_settings(&resolved, window, cx);
            self.ui.settings_instance_loaded = Some(instance_key);
        }
        let preset_name = self
            .settings
            .active_preset()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let java_installations = self.settings.java_installations.clone();
        let overridden_labels = o.overridden_fields();
        let auto_mb = qelvo_core::settings::default_auto_memory_mb(
            qelvo_core::settings::total_system_memory_mb(),
        );
        let total_mb = qelvo_core::settings::total_system_memory_mb();

        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

        // ---- Header ----
        let head = raw_tile(
            "manage-gs-head",
            div()
                .flex()
                .flex_col()
                .gap(rem(theme::SP8))
                .w_full()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(rem(2.))
                        .child(ui::styled(
                            LABEL_MEDIUM,
                            ColorRole::ON_SURFACE_VARIANT,
                            t!("manage.currently_inherited_global_preset"),
                        ))
                        .child(ui::styled(BODY_LARGE, ColorRole::ON_SURFACE, preset_name)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(rem(2.))
                        .child(ui::styled(
                            LABEL_MEDIUM,
                            ColorRole::ON_SURFACE_VARIANT,
                            t!("manage.instance_overrides"),
                        ))
                        .child(ui::styled(
                            BODY_MEDIUM,
                            ColorRole::ON_SURFACE_VARIANT,
                            if overridden_labels.is_empty() {
                                t!("common.none")
                            } else {
                                overridden_labels.join(&t!("common.list_separator"))
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(
                            MaterialButton::new("manage-gs-global")
                                .variant(ButtonVariant::Tonal)
                                .button_size(ButtonSize::Small)
                                .child(t!("instances.global_settings"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.navigate(Page::Settings(SettingsTab::GlobalGame), cx);
                                })),
                        )
                        .child(ui::secondary(t!("manage.override_hint")))
                        .child(ui::secondary(t!("settings.auto_save_hint"))),
                ),
        );
        column = column.child(section_group(t!("manage.instance_overrides"), vec![head]));

        // ---- Java ----
        let java_open = self.ui.settings_open.as_deref() == Some("manage-gs-java");
        let java_value = match &resolved.java_selection {
            JavaSelection::Auto => t!("manage.java_auto"),
            JavaSelection::Manual(path) => java_installations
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
        let mut java_options = vec![SettingOption::new(
            t!("manage.java_auto"),
            matches!(resolved.java_selection, JavaSelection::Auto),
            cx.listener(|this, _, _, cx| {
                if let Some(inst) = this.selected_instance().cloned() {
                    if let Ok(target) = this.store.instance_mut(&inst.id) {
                        target.overrides.java_selection = Some(JavaSelection::Auto);
                    }
                    this.ui.settings_open = None;
                    this.save_store(cx);
                    cx.notify();
                }
            }),
        )];
        for java in &java_installations {
            let path = java.path.clone();
            let selected =
                matches!(&resolved.java_selection, JavaSelection::Manual(p) if p == &java.path);
            let label = t!(
                "settings.java_chip",
                major = (java.major_version),
                vendor = (java.vendor)
            );
            java_options.push(SettingOption::new(
                label,
                selected,
                cx.listener(move |this, _, _, cx| {
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            target.overrides.java_selection =
                                Some(JavaSelection::Manual(path.clone()));
                        }
                        this.ui.settings_open = None;
                        this.save_store(cx);
                        cx.notify();
                    }
                }),
            ));
        }
        let java_extra = self.override_toggle_button(
            "manage-gs-java-override",
            o.java_selection.is_some(),
            "java_selection",
            cx,
        );
        column = column.child(section_group(
            t!("manage.java"),
            vec![dropdown_row_with_extra(
                "manage-gs-java",
                Some("coffee"),
                t!("manage.java"),
                None,
                java_value,
                java_open,
                cx.listener(|this, open: &bool, _, cx| {
                    set_settings_open(&mut this.ui.settings_open, "manage-gs-java", *open);
                    cx.notify();
                }),
                java_options,
                Some(java_extra),
            )],
        ));

        // ---- Memory ----
        let memory_manual = matches!(resolved.memory, MemorySetting::Manual(_));
        let manual_mb = match resolved.memory {
            MemorySetting::Manual(mb) => mb,
            MemorySetting::Auto => 0,
        };
        let mem_open = self.ui.settings_open.as_deref() == Some("manage-gs-mem-mode");
        let mem_options = vec![
            SettingOption::new(
                t!("manage.memory_auto"),
                !memory_manual,
                cx.listener(|this, _, _, cx| {
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            target.overrides.memory = Some(MemorySetting::Auto);
                        }
                        this.ui.settings_open = None;
                        this.save_store(cx);
                        cx.notify();
                    }
                }),
            ),
            SettingOption::new(
                t!("manage.memory_manual"),
                memory_manual,
                cx.listener(move |this, _, window, cx| {
                    let text = this.inputs.text("game_memory_mb", cx);
                    let value = text.trim().parse::<u32>().unwrap_or_else(|_| {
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
                        this.ui.settings_open = None;
                        this.save_store(cx);
                        cx.notify();
                    }
                }),
            ),
        ];
        let mem_extra = self.override_toggle_button(
            "manage-gs-memory-override",
            o.memory.is_some(),
            "memory",
            cx,
        );
        let mut mem_tiles = vec![dropdown_row_with_extra(
            "manage-gs-mem-mode",
            Some("memory"),
            t!("manage.memory"),
            Some(t!(
                "manage.automatic_memory_is_about_mib_mib",
                arg0 = (auto_mb),
                arg1 = (total_mb)
            )),
            if memory_manual {
                t!("manage.memory_manual")
            } else {
                t!("manage.memory_auto")
            },
            mem_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "manage-gs-mem-mode", *open);
                cx.notify();
            }),
            mem_options,
            Some(mem_extra),
        )];
        if memory_manual {
            let size_open = self.ui.settings_open.as_deref() == Some("manage-gs-mem-size");
            mem_tiles.push(expandable_row(
                "manage-gs-mem-size",
                None,
                t!("manage.memory_mb"),
                None,
                Some(format!("{manual_mb} MiB")),
                size_open,
                cx.listener(|this, _, _, cx| {
                    toggle_settings_open(&mut this.ui.settings_open, "manage-gs-mem-size");
                    cx.notify();
                }),
                div().w(px(160.)).max_w_full().child(text_field(
                    "manage-gs-mem-field",
                    self.inputs.entity("game_memory_mb"),
                    t!("manage.memory_mb"),
                )),
            ));
        }
        column = column.child(section_group(t!("manage.memory"), mem_tiles));

        // ---- Window, visibility & language ----
        let mode_open = self.ui.settings_open.as_deref() == Some("manage-gs-wmode");
        let base_window = resolved.window.clone();
        let mut mode_options = Vec::new();
        for mode in [
            WindowMode::Windowed,
            WindowMode::Borderless,
            WindowMode::Fullscreen,
        ] {
            let base = base_window.clone();
            mode_options.push(SettingOption::new(
                window_mode_label(mode),
                resolved.window.mode == mode,
                cx.listener(move |this, _, window, cx| {
                    let mut width = base.width;
                    let mut height = base.height;
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            let mut w = target
                                .overrides
                                .window
                                .clone()
                                .unwrap_or_else(|| base.clone());
                            w.mode = mode;
                            width = w.width;
                            height = w.height;
                            target.overrides.window = Some(w);
                        }
                        this.inputs
                            .set("game_window_w", width.to_string(), window, cx);
                        this.inputs
                            .set("game_window_h", height.to_string(), window, cx);
                        this.ui.settings_open = None;
                        this.save_store(cx);
                        cx.notify();
                    }
                }),
            ));
        }
        let window_extra = self.override_toggle_button(
            "manage-gs-window-override",
            o.window.is_some(),
            "window",
            cx,
        );
        let size_open = self.ui.settings_open.as_deref() == Some("manage-gs-wsize");
        let vis_open = self.ui.settings_open.as_deref() == Some("manage-gs-vis");
        let mut vis_options = Vec::new();
        for vis in [
            LauncherVisibility::KeepOpen,
            LauncherVisibility::Minimize,
            LauncherVisibility::Hide,
            LauncherVisibility::Close,
        ] {
            vis_options.push(SettingOption::new(
                visibility_label(vis),
                resolved.launcher_visibility == vis,
                cx.listener(move |this, _, _, cx| {
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            target.overrides.launcher_visibility = Some(vis);
                        }
                        this.ui.settings_open = None;
                        this.save_store(cx);
                        cx.notify();
                    }
                }),
            ));
        }
        let vis_extra = self.override_toggle_button(
            "manage-gs-vis-override",
            o.launcher_visibility.is_some(),
            "launcher_visibility",
            cx,
        );
        let lang_open = self.ui.settings_open.as_deref() == Some("manage-gs-lang");
        let lang_extra = self.override_toggle_button(
            "manage-gs-lang-override",
            o.language.is_some(),
            "language",
            cx,
        );
        column = column.child(section_group(
            t!("manage.window"),
            vec![
                dropdown_row_with_extra(
                    "manage-gs-wmode",
                    Some("aspect_ratio"),
                    t!("game_settings.window_type"),
                    None,
                    window_mode_label(resolved.window.mode),
                    mode_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(&mut this.ui.settings_open, "manage-gs-wmode", *open);
                        cx.notify();
                    }),
                    mode_options,
                    Some(window_extra),
                ),
                expandable_row(
                    "manage-gs-wsize",
                    None,
                    t!("manage.window_size"),
                    None,
                    Some(format!(
                        "{}×{}",
                        resolved.window.width, resolved.window.height
                    )),
                    size_open,
                    cx.listener(|this, _, _, cx| {
                        toggle_settings_open(&mut this.ui.settings_open, "manage-gs-wsize");
                        cx.notify();
                    }),
                    div()
                        .flex()
                        .items_end()
                        .gap(rem(theme::SP8))
                        .flex_wrap()
                        .child(div().w(px(120.)).child(text_field(
                            "manage-gs-w",
                            self.inputs.entity("game_window_w"),
                            t!("manage.width"),
                        )))
                        .child(div().w(px(120.)).child(text_field(
                            "manage-gs-h",
                            self.inputs.entity("game_window_h"),
                            t!("manage.high"),
                        ))),
                ),
                dropdown_row_with_extra(
                    "manage-gs-vis",
                    Some("visibility"),
                    t!("manage.visibility"),
                    None,
                    visibility_label(resolved.launcher_visibility),
                    vis_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(&mut this.ui.settings_open, "manage-gs-vis", *open);
                        cx.notify();
                    }),
                    vis_options,
                    Some(vis_extra),
                ),
                expandable_row_with_extra(
                    "manage-gs-lang",
                    Some("language"),
                    t!("manage.language"),
                    None,
                    Some(resolved.language.clone()),
                    lang_open,
                    cx.listener(|this, _, _, cx| {
                        toggle_settings_open(&mut this.ui.settings_open, "manage-gs-lang");
                        cx.notify();
                    }),
                    div().w(px(220.)).max_w_full().child(text_field(
                        "manage-gs-lang-field",
                        self.inputs.entity("game_language"),
                        t!("manage.language"),
                    )),
                    Some(lang_extra),
                ),
            ],
        ));

        // ---- Launch behavior ----
        macro_rules! bool_row {
            ($field:ident, $label:expr, $id:expr) => {{
                let checked = resolved.$field;
                let overridden = o.$field.is_some();
                let toggle = self.override_toggle_button(
                    concat!($id, "-override"),
                    overridden,
                    stringify!($field),
                    cx,
                );
                let label = $label;
                ItemRow::new($id, label.clone())
                    .trailing(
                        div()
                            .flex()
                            .items_center()
                            .gap(rem(6.))
                            .child(toggle)
                            .child(
                                MaterialSwitch::new(
                                    ElementId::Name(concat!($id, "-switch").into()),
                                    label,
                                )
                                .show_label(false)
                                .checked(checked)
                                .on_change(cx.listener(
                                    move |this, value: &bool, _, cx| {
                                        if let Some(inst) = this.selected_instance().cloned() {
                                            if let Ok(target) = this.store.instance_mut(&inst.id) {
                                                target.overrides.$field = Some(*value);
                                            }
                                            this.save_store(cx);
                                            cx.notify();
                                        }
                                    },
                                )),
                            ),
                    )
                    .into_tile()
            }};
        }
        let behavior_rows = vec![
            bool_row!(show_game_log, t!("manage.show_log"), "manage-gs-show-log"),
            bool_row!(debug_log, t!("manage.debug_log"), "manage-gs-debug-log"),
            bool_row!(
                integrity_check,
                t!("manage.integrity"),
                "manage-gs-integrity"
            ),
            bool_row!(
                allow_auto_agent,
                t!("settings.game.allow_auto_agent"),
                "manage-gs-auto-agent"
            ),
            bool_row!(
                disable_auto_game_options,
                t!("settings.game.disable_auto_game_options"),
                "manage-gs-auto-options"
            ),
            bool_row!(
                not_use_javaw,
                t!("settings.game.not_use_javaw"),
                "manage-gs-no-javaw"
            ),
            bool_row!(
                no_jvm_args,
                t!("settings.game.no_jvm_args"),
                "manage-gs-no-jvm-args"
            ),
            bool_row!(
                no_optimizing_jvm_args,
                t!("settings.game.no_optimizing_jvm_args"),
                "manage-gs-no-opt-jvm-args"
            ),
            bool_row!(
                not_check_jvm,
                t!("settings.game.not_check_jvm"),
                "manage-gs-no-check-jvm"
            ),
        ];
        column = column.child(section_group(t!("manage.startup_behavior"), behavior_rows));

        // ---- Advanced ----
        macro_rules! text_override_row {
            ($key:expr, $id:expr, $input:expr, $label:expr, $field:expr, $flag:expr, $icon:expr, $summary:expr, $support:expr $(, $browse:expr)?) => {{
                let open = self.ui.settings_open.as_deref() == Some($key);
                let extra =
                    self.override_toggle_button(concat!($id, "-override"), $flag, $field, cx);
                let label_value = $label;
                let field_label = label_value.clone();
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
                expandable_row_with_extra(
                    $id,
                    $icon,
                    label_value,
                    $support,
                    $summary,
                    open,
                    cx.listener(move |this, _, _, cx| {
                        toggle_settings_open(&mut this.ui.settings_open, $key);
                        cx.notify();
                    }),
                    control,
                    Some(extra),
                )
            }};
        }
        let mut advanced_tiles = Vec::new();
        advanced_tiles.push(text_override_row!(
            "manage-gs-runpath",
            "manage-gs-runpath-field",
            "game_run_path",
            t!("manage.run_path"),
            "run_path",
            o.run_path.is_some(),
            Some("folder"),
            resolved.run_path.as_ref().map(|p| p.display().to_string()),
            None,
            BrowseRequest::folder()
        ));
        advanced_tiles.push(text_override_row!(
            "manage-gs-gameargs",
            "manage-gs-gameargs-field",
            "game_args",
            t!("manage.game_args"),
            "game_args",
            o.game_args.is_some(),
            Some("terminal"),
            None::<String>,
            Some(t!("settings.game.game_args_support"))
        ));
        advanced_tiles.push(text_override_row!(
            "manage-gs-jvmargs",
            "manage-gs-jvmargs-field",
            "game_jvm_args",
            t!("manage.jvm_args"),
            "jvm_args",
            o.jvm_args.is_some(),
            None,
            None::<String>,
            Some(t!("settings.game.jvm_args_support"))
        ));
        advanced_tiles.push(text_override_row!(
            "manage-gs-env",
            "manage-gs-env-field",
            "game_env",
            t!("manage.env"),
            "env",
            o.env.is_some(),
            None,
            None::<String>,
            Some(t!("settings.game.env_support"))
        ));
        advanced_tiles.push(text_override_row!(
            "manage-gs-pre",
            "manage-gs-pre-field",
            "game_pre_cmd",
            t!("manage.pre_cmd"),
            "pre_launch_command",
            o.pre_launch_command.is_some(),
            None,
            None::<String>,
            Some(t!("settings.game.pre_cmd_support"))
        ));
        advanced_tiles.push(text_override_row!(
            "manage-gs-post",
            "manage-gs-post-field",
            "game_post_cmd",
            t!("manage.post_cmd"),
            "post_exit_command",
            o.post_exit_command.is_some(),
            None,
            None::<String>,
            Some(t!("settings.game.post_cmd_support"))
        ));
        advanced_tiles.push(text_override_row!(
            "manage-gs-wrapper",
            "manage-gs-wrapper-field",
            "game_wrapper",
            t!("manage.wrapper_cmd"),
            "wrapper_command",
            o.wrapper_command.is_some(),
            None,
            None::<String>,
            Some(t!("settings.game.wrapper_cmd_support"))
        ));
        advanced_tiles.push(text_override_row!(
            "manage-gs-quick",
            "manage-gs-quick-field",
            "game_quick_play",
            t!("manage.quick_play"),
            "quick_play",
            o.quick_play.is_some(),
            Some("play_arrow"),
            Some(t!("game_settings.quick_play_hint").to_string()),
            None
        ));

        let pri_open = self.ui.settings_open.as_deref() == Some("manage-gs-priority");
        let mut pri_options = Vec::new();
        for p in [
            ProcessPriority::Low,
            ProcessPriority::BelowNormal,
            ProcessPriority::Normal,
            ProcessPriority::AboveNormal,
            ProcessPriority::High,
        ] {
            pri_options.push(SettingOption::new(
                priority_label(p),
                resolved.process_priority == p,
                cx.listener(move |this, _, _, cx| {
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            target.overrides.process_priority = Some(p);
                        }
                        this.ui.settings_open = None;
                        this.save_store(cx);
                        cx.notify();
                    }
                }),
            ));
        }
        let pri_extra = self.override_toggle_button(
            "manage-gs-prio-override",
            o.process_priority.is_some(),
            "process_priority",
            cx,
        );
        advanced_tiles.push(dropdown_row_with_extra(
            "manage-gs-priority",
            Some("speed"),
            t!("manage.priority"),
            Some(priority_description(resolved.process_priority)),
            priority_label(resolved.process_priority),
            pri_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "manage-gs-priority", *open);
                cx.notify();
            }),
            pri_options,
            Some(pri_extra),
        ));

        let limits_overridden = o.min_memory_mb.is_some() || o.metaspace_mb.is_some();
        let limits_open = self.ui.settings_open.as_deref() == Some("manage-gs-extra-memory");
        let limits_extra = self.override_toggle_button(
            "manage-gs-limits-override",
            limits_overridden,
            "memory_limits",
            cx,
        );
        advanced_tiles.push(expandable_row_with_extra(
            "manage-gs-extra-memory",
            None,
            t!("settings.game.memory_limits"),
            Some(t!("settings.game.memory_limits_support")),
            None,
            limits_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "manage-gs-extra-memory");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .child(div().w(px(190.)).child(text_field(
                    "manage-gs-min-memory",
                    self.inputs.entity("game_min_memory"),
                    t!("settings.game.min_memory"),
                )))
                .child(div().w(px(190.)).child(text_field(
                    "manage-gs-metaspace",
                    self.inputs.entity("game_metaspace"),
                    t!("settings.game.metaspace"),
                ))),
            Some(limits_extra),
        ));

        advanced_tiles.push(bool_row!(
            use_custom_natives_dir,
            t!("settings.game.use_custom_natives_dir"),
            "manage-gs-custom-natives"
        ));
        if resolved.use_custom_natives_dir {
            advanced_tiles.push(text_override_row!(
                "manage-gs-natives-dir",
                "manage-gs-natives-dir-field",
                "game_natives_dir",
                t!("settings.game.natives_directory"),
                "natives_directory",
                o.natives_directory.is_some(),
                None,
                resolved
                    .natives_directory
                    .as_ref()
                    .map(|p| p.display().to_string()),
                None,
                BrowseRequest::folder()
            ));
        }
        advanced_tiles.push(bool_row!(
            not_patch_natives,
            t!("settings.game.not_patch_natives"),
            "manage-gs-not-patch-natives"
        ));
        advanced_tiles.push(bool_row!(
            use_native_glfw,
            t!("settings.game.use_native_glfw"),
            "manage-gs-native-glfw"
        ));
        advanced_tiles.push(bool_row!(
            use_native_openal,
            t!("settings.game.use_native_openal"),
            "manage-gs-native-openal"
        ));
        column = column.child(section_group(t!("manage.advanced"), advanced_tiles));

        // ---- Graphics ----
        let api_open = self.ui.settings_open.as_deref() == Some("manage-gs-api");
        let base_graphics = resolved.graphics.clone();
        let mut api_options = Vec::new();
        for api in [GraphicsApi::Auto, GraphicsApi::OpenGl, GraphicsApi::Vulkan] {
            let base = base_graphics.clone();
            api_options.push(SettingOption::new(
                graphics_label(api),
                resolved.graphics.api == api,
                cx.listener(move |this, _, window, cx| {
                    let mut renderer = base.renderer.clone();
                    if let Some(inst) = this.selected_instance().cloned() {
                        if let Ok(target) = this.store.instance_mut(&inst.id) {
                            let mut g = target
                                .overrides
                                .graphics
                                .clone()
                                .unwrap_or_else(|| base.clone());
                            g.api = api;
                            renderer = g.renderer.clone();
                            target.overrides.graphics = Some(g);
                        }
                        this.inputs.set("game_renderer", renderer, window, cx);
                        this.ui.settings_open = None;
                        this.save_store(cx);
                        cx.notify();
                    }
                }),
            ));
        }
        let gfx_extra = self.override_toggle_button(
            "manage-gs-graphics-override",
            o.graphics.is_some(),
            "graphics",
            cx,
        );
        let renderer_open = self.ui.settings_open.as_deref() == Some("manage-gs-renderer");
        let prefer_gpu = resolved.graphics.prefer_high_performance_gpu;
        let gfx_base_for_gpu = resolved.graphics.clone();
        column = column.child(section_group(
            t!("manage.graphics"),
            vec![
                dropdown_row_with_extra(
                    "manage-gs-api",
                    Some("sports_esports"),
                    t!("manage.graphics_api"),
                    Some(graphics_api_description(resolved.graphics.api)),
                    graphics_label(resolved.graphics.api),
                    api_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(&mut this.ui.settings_open, "manage-gs-api", *open);
                        cx.notify();
                    }),
                    api_options,
                    Some(gfx_extra),
                ),
                expandable_row(
                    "manage-gs-renderer",
                    None,
                    t!("manage.renderer"),
                    None,
                    (!resolved.graphics.renderer.is_empty())
                        .then(|| resolved.graphics.renderer.clone()),
                    renderer_open,
                    cx.listener(|this, _, _, cx| {
                        toggle_settings_open(&mut this.ui.settings_open, "manage-gs-renderer");
                        cx.notify();
                    }),
                    div().w(px(260.)).max_w_full().child(text_field(
                        "manage-gs-renderer-field",
                        self.inputs.entity("game_renderer"),
                        t!("manage.renderer"),
                    )),
                ),
                ItemRow::new("manage-gs-gpu", t!("manage.high_perf_gpu"))
                    .trailing(
                        MaterialSwitch::new("manage-gs-gpu-switch", t!("manage.high_perf_gpu"))
                            .show_label(false)
                            .checked(prefer_gpu)
                            .on_change(cx.listener(move |this, value: &bool, _, cx| {
                                if let Some(inst) = this.selected_instance().cloned() {
                                    if let Ok(target) = this.store.instance_mut(&inst.id) {
                                        let mut g = target
                                            .overrides
                                            .graphics
                                            .clone()
                                            .unwrap_or_else(|| gfx_base_for_gpu.clone());
                                        g.prefer_high_performance_gpu = *value;
                                        target.overrides.graphics = Some(g);
                                    }
                                    this.save_store(cx);
                                    cx.notify();
                                }
                            })),
                    )
                    .into_tile(),
            ],
        ));
        column = column.child(ui::secondary(t!("manage.graphics_unsupported")));

        let handle = self.scroll_handle("manage");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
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
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
            return;
        };
        let kind = self.ui.loader_kind;
        if kind == LoaderKind::Vanilla {
            self.set_status(t!("manage.select_a_loader_to_install"), true, cx);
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
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
            return;
        };
        let kind = self.ui.loader_kind;
        let Some(version) = self.ui.selected_loader_version.clone() else {
            self.set_status(t!("manage.fetch_and_select_a_loader_version"), true, cx);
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
            self.set_status(t!("common.error_detail", error = (e)), true, cx);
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
        let title = t!("manage.install", arg0 = (kind.label()), arg1 = (version));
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
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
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
        let loader_arg = Some(component.loader.id().to_string());
        let cancel = CancellationToken::new();
        let title = t!("manage.install_companion_2", arg0 = (component.name));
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
            self.set_status(
                t!("manage.enter_an_existing_local_installer_path"),
                true,
                cx,
            );
            return;
        }
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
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
                        self.set_status(t!("manage.no_available_java_to_run_the"), true, cx);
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
                let output = command.current_dir(&game_dir).output().map_err(|e| {
                    anyhow::anyhow!("{}", t!("manage.failed_to_start_local_installer", e = (e)))
                })?;
                if !output.status.success() {
                    anyhow::bail!(
                        "{}",
                        t!(
                            "manage.local_installer_returned_failure_status",
                            arg0 = (output.status)
                        )
                    );
                }
                Ok(t!("manage.local_installer_finished_refresh_the_instance").to_string())
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn render_auto_install(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(instance) = self.selected_instance().cloned() else {
            return self.manage_empty(cx, &t!("manage.no_instance_selected_create_or_select"));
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
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();
        column = column.child(ui::warning_box(
            "manage-ai-warning",
            t!("manage.install_warning"),
        ));

        let overview_rows = vec![
            ItemRow::new("manage-ai-overview-instance", t!("home.instance"))
                .supporting(instance.name.clone()),
            ItemRow::new("manage-ai-overview-version", t!("manage.minecraft_version"))
                .supporting(mc_version.clone()),
            ItemRow::new(
                "manage-ai-overview-loader",
                t!("manage.currently_installed_loader"),
            )
            .supporting(current_loader.unwrap_or_else(|| t!("manage.none_vanilla"))),
        ];
        column = column.child(section_rows(t!("manage.instance_overview"), overview_rows));

        // Loader kind selection.
        let kind_open = self.ui.settings_open.as_deref() == Some("manage-ai-kind");
        let kind_value = kind.label();
        let mut kind_options = Vec::new();
        for k in LOADER_KINDS {
            kind_options.push(SettingOption::new(
                k.label(),
                kind == k,
                cx.listener(move |this, _, _, cx| {
                    this.ui.settings_open = None;
                    this.set_loader_kind(k, cx);
                    cx.notify();
                }),
            ));
        }
        let mut kind_tiles = vec![dropdown_row(
            "manage-ai-kind",
            Some("extension"),
            t!("manage.loader_kind"),
            None,
            kind_value,
            kind_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "manage-ai-kind", *open);
                cx.notify();
            }),
            kind_options,
        )];
        kind_tiles.push(raw_tile(
            "manage-ai-fetch-tile",
            div()
                .flex()
                .items_center()
                .gap(rem(8.))
                .flex_wrap()
                .child(
                    MaterialButton::new("manage-ai-fetch")
                        .variant(ButtonVariant::Filled)
                        .button_size(ButtonSize::Small)
                        .icon(crate::app::symbol("refresh"))
                        .disabled(self.ui.loader_loading)
                        .child(t!("manage.fetch_versions"))
                        .on_click(cx.listener(|this, _, _, cx| this.fetch_loader_versions(cx))),
                )
                .when(self.ui.loader_loading, |d| {
                    d.child(ui::secondary(t!("common.loading")))
                }),
        ));
        column = column.child(section_group(t!("manage.loader_kind"), kind_tiles));

        // Version list.
        let versions_open = self.ui.settings_open.as_deref() == Some("manage-ai-version");
        let selected_version = self.ui.selected_loader_version.clone();
        let version_value = selected_version.clone().unwrap_or_else(|| {
            if self.ui.loader_loading {
                t!("common.loading")
            } else {
                t!("manage.install_state_empty")
            }
        });
        let mut version_options = Vec::new();
        for available in self.ui.loader_versions.iter().take(30) {
            let version = available.version.clone();
            let selected = selected_version.as_deref() == Some(version.as_str());
            let label = if available.stable {
                version.clone()
            } else {
                t!("manage.beta", version = (version))
            };
            version_options.push(SettingOption::new(
                label,
                selected,
                cx.listener(move |this, _, _, cx| {
                    this.ui.selected_loader_version = Some(version.clone());
                    this.ui.settings_open = None;
                    cx.notify();
                }),
            ));
        }
        let mut version_tiles = Vec::new();
        if let Some(status) = &self.ui.loader_status {
            version_tiles.push(raw_tile(
                "manage-ai-status-tile",
                ui::error_box("manage-ai-status", status.clone()),
            ));
        }
        version_tiles.push(dropdown_row(
            "manage-ai-version",
            Some("download"),
            t!("manage.loader_version"),
            None,
            version_value,
            versions_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "manage-ai-version", *open);
                cx.notify();
            }),
            version_options,
        ));
        version_tiles.push(raw_tile(
            "manage-ai-install-tile",
            MaterialButton::new("manage-ai-install")
                .variant(ButtonVariant::Filled)
                .button_size(ButtonSize::Small)
                .icon(crate::app::symbol("download"))
                .disabled(self.ui.loader_loading || self.ui.selected_loader_version.is_none())
                .child(t!("manage.install_loader"))
                .on_click(cx.listener(|this, _, _, cx| this.install_selected_loader(cx))),
        ));
        column = column.child(section_group(t!("manage.loader_version"), version_tiles));

        // Companion components.
        let companions = companion_components(kind, &mc_version);
        let mut comp_tiles = Vec::new();
        if companions.is_empty() {
            comp_tiles.push(raw_tile(
                "manage-ai-companions-empty",
                ui::secondary(t!("manage.the_current_loader_has_no_companions")),
            ));
        }
        for (i, component) in companions.into_iter().enumerate() {
            let clone = component.clone();
            comp_tiles.push(
                ItemRow::new(("manage-ai-companion", i), component.name.clone())
                    .supporting(component.description.clone())
                    .trailing(
                        MaterialButton::new(("manage-ai-companion-install", i))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t!("manage.install_companion"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.install_companion(clone.clone(), cx);
                            })),
                    )
                    .into_tile(),
            );
        }
        column = column.child(section_group(t!("manage.companions"), comp_tiles));

        // Local installer.
        column = column.child(section_group(
            t!("manage.local_installer"),
            vec![raw_tile(
                "manage-ai-local",
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(theme::SP8))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(div().flex_1().min_w(px(240.)).child(text_field(
                                "manage-ai-local-field",
                                self.inputs.entity("local_installer_path"),
                                t!("manage.local_installer_ph"),
                            )))
                            .child(browse_button_for(
                                "manage-ai-local-browse",
                                "local_installer_path",
                                BrowseRequest::file().filter(
                                    t!("common.browse_filter_installer"),
                                    &["jar", "zip", "msi", "exe", "dmg", "AppImage"],
                                ),
                                cx,
                            ))
                            .child(
                                MaterialButton::new("manage-ai-local-install")
                                    .variant(ButtonVariant::Tonal)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("manage.install_local"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.install_local_installer(cx)
                                    })),
                            ),
                    )
                    .child(ui::secondary(t!(
                        "manage.local_installers_are_untrusted_only_the"
                    ))),
            )],
        ));

        let handle = self.scroll_handle("manage");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("manage", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Worlds tab (link to the dedicated Worlds page)
    // ------------------------------------------------------------------

    fn render_manage_worlds(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(instance) = self.selected_instance().cloned() else {
            return self.manage_empty(cx, &t!("manage.no_instance_selected_create_or_select"));
        };
        let saves = self.instance_game_dir(&instance).join("saves");
        let worlds = self.worlds.len();
        let saves_display = saves.display().to_string();
        let saves_for_click = saves.clone();
        let mut world_tiles = vec![
            ItemRow::new("manage-worlds-saves", t!("folders.saves"))
                .supporting(saves_display)
                .leading(leading_icon("folder", false))
                .into_tile(),
            ItemRow::new("manage-worlds-count", t!("manage.worlds_found"))
                .supporting(t!("manage.worlds_2", worlds = (worlds)))
                .leading(leading_icon("public", false))
                .into_tile(),
        ];
        let actions = raw_tile(
            "manage-worlds-card",
            div()
                .flex()
                .flex_col()
                .gap(rem(theme::SP8))
                .w_full()
                .child(
                    div()
                        .flex()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(
                            MaterialButton::new("manage-worlds-open")
                                .variant(ButtonVariant::Filled)
                                .button_size(ButtonSize::Small)
                                .icon(crate::app::symbol("public"))
                                .child(t!("manage.worlds_open_manage"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_world_detail();
                                    this.navigate(Page::Worlds(WorldTab::Info), cx);
                                })),
                        )
                        .child(
                            MaterialButton::new("manage-worlds-folder")
                                .variant(ButtonVariant::Tonal)
                                .button_size(ButtonSize::Small)
                                .icon(crate::app::symbol("folder_open"))
                                .child(t!("manage.open_folder"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let _ = std::fs::create_dir_all(&saves_for_click);
                                    this.open_path_task(saves_for_click.clone(), cx);
                                })),
                        ),
                )
                .child(ui::secondary(if worlds == 0 {
                    t!("manage.worlds_empty")
                } else {
                    t!("manage.click_world_management_to_open_the")
                })),
        );
        world_tiles.push(actions);
        let column = div()
            .flex()
            .flex_col()
            .gap(rem(theme::GROUP_GAP))
            .w_full()
            .child(section_group(t!("manage.worlds"), world_tiles));
        let handle = self.scroll_handle("manage");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("manage", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Schematics
    // ------------------------------------------------------------------

    fn create_schematic_folder(&mut self, cx: &mut Context<Self>) {
        let name = self.inputs.text("schem_folder", cx).trim().to_string();
        if name.is_empty() {
            self.set_status(t!("manage.enter_a_folder_name"), true, cx);
            return;
        }
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
            return;
        };
        let root = self.instance_game_dir(&instance).join("schematics");
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "schem_folder".into(),
            task: Box::new(move || {
                let path = qelvo_core::content::create_schematic_folder(&root, &name)?;
                Ok(t!(
                    "manage.created_schematic_folder",
                    arg0 = (path.display())
                ))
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
            return self.manage_empty(cx, &t!("manage.no_instance_selected_create_or_select"));
        };
        let game_dir = self.instance_game_dir(&instance);
        let root = game_dir.join("schematics");
        let schematics: Vec<SchematicEntry> = self.schematics.clone();
        let selected = self.ui.selected_schematic.clone();
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

        let root_for_open = root.clone();
        column = column.child(section_group(
            t!("manage.schematics"),
            vec![raw_tile(
                "manage-schem-tools",
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(theme::SP8))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(div().w(px(240.)).child(text_field(
                                "manage-schem-folder",
                                self.inputs.entity("schem_folder"),
                                t!("instances.folder_name"),
                            )))
                            .child(
                                MaterialButton::new("manage-schem-create-folder")
                                    .variant(ButtonVariant::Tonal)
                                    .button_size(ButtonSize::Small)
                                    .icon(crate::app::symbol("create_new_folder"))
                                    .child(t!("manage.schematics_new_folder"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.create_schematic_folder(cx)
                                    })),
                            )
                            .child(
                                MaterialButton::new("manage-schem-open")
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .icon(crate::app::symbol("folder_open"))
                                    .child(t!("manage.open_folder"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let _ = std::fs::create_dir_all(&root_for_open);
                                        this.open_path_task(root_for_open.clone(), cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new("manage-schem-refresh")
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .icon(crate::app::symbol("refresh"))
                                    .child(t!("common.refresh"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_instance_data(cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(ui::secondary(t!(
                        "manage.drag_schem_nbt_litematic_files_onto"
                    ))),
            )],
        ));

        let mut schem_tiles = Vec::new();
        if schematics.is_empty() {
            schem_tiles.push(raw_tile(
                "manage-schem-empty",
                ui::empty_state("manage-schem-empty", t!("manage.schematics_empty")),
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
                    parts.push(t!("manage.block_types", palette = (palette)));
                }
                parts.join(" · ")
            } else {
                t!("manage.unable_to_parse_structure_info").to_string()
            };
            let supporting = format!(
                "{}{} · {} · {}",
                if entry.relative_dir.is_empty() {
                    t!("manage.root_directory").to_string()
                } else {
                    entry.relative_dir.clone()
                },
                "",
                ui::format_bytes(entry.size),
                info_text
            );
            let path_sel = path.clone();
            let path_move = path.clone();
            let path_del = path.clone();
            let path_nbt = path.clone();
            let name_for_select = entry.name.clone();
            schem_tiles.push(
                ItemRow::new(("manage-schem-row", index), entry.name.clone())
                    .supporting(supporting)
                    .leading(leading_icon("folder", is_selected))
                    .selected(is_selected)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ui.selected_schematic = Some(name_for_select.clone());
                        cx.notify();
                    }))
                    .trailing(
                        div()
                            .flex()
                            .items_center()
                            .gap(rem(4.))
                            .child(
                                MaterialButton::new(("manage-schem-move", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("manage.schematics_move"))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Some(entry) = this
                                            .schematics
                                            .iter()
                                            .find(|s| s.path == path_move)
                                            .cloned()
                                        {
                                            this.ui.selected_schematic = Some(entry.name.clone());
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
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                MaterialButton::new(("manage-schem-nbt", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("manage.nbt_info"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_path_task(path_nbt.clone(), cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("manage-schem-delete", index))
                                    .variant(ButtonVariant::Text)
                                    .tone(ButtonTone::Danger)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("common.delete"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.modal = Some(Modal::Confirm {
                                            title: t!("manage.delete_schematic_2"),
                                            body: t!(
                                                "manage.delete_schematic",
                                                arg0 = (path_del
                                                    .file_name()
                                                    .map(|n| n.to_string_lossy().into_owned())
                                                    .unwrap_or_default())
                                            ),
                                            confirm_label: t!("common.delete").to_string(),
                                            danger: true,
                                            action: ConfirmAction::DeleteSchematic {
                                                path: path_del.clone(),
                                            },
                                        });
                                        cx.notify();
                                    })),
                            ),
                    )
                    .into_tile(),
            );
            let _ = path_sel;
        }
        column = column.child(section_group(
            t!("manage.schematic_list", arg0 = (schematics.len())),
            schem_tiles,
        ));

        if let Some(name) = &selected
            && let Some(entry) = schematics.iter().find(|s| &s.name == name)
        {
            let detail_rows = vec![
                ItemRow::new("manage-schem-detail-name", t!("worlds.name"))
                    .supporting(entry.name.clone()),
                ItemRow::new("manage-schem-detail-path", t!("manage.path"))
                    .supporting(entry.path.display().to_string()),
                ItemRow::new("manage-schem-detail-format", t!("download.format"))
                    .supporting(entry.info.format.clone()),
                ItemRow::new("manage-schem-detail-size", t!("manage.size")).supporting(
                    entry
                        .info
                        .dimensions
                        .map(|(x, y, z)| format!("{x} × {y} × {z}"))
                        .unwrap_or_else(|| t!("manage.unknown")),
                ),
                ItemRow::new("manage-schem-detail-palette", t!("manage.palette")).supporting(
                    entry
                        .info
                        .palette_size
                        .map(|n| t!("manage.types", n = (n)))
                        .unwrap_or_else(|| t!("manage.unknown")),
                ),
            ];
            column = column.child(section_rows(t!("schematics.info"), detail_rows));
        }

        let handle = self.scroll_handle("manage");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .id("manage-schem-drop")
            .size_full()
            .flex()
            .flex_col()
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
                        t!(
                            "manage.imported_schematics_some_failed",
                            ok = (ok),
                            err = (err)
                        ),
                        ok == 0,
                        cx,
                    );
                } else {
                    this.set_status(t!("manage.imported_schematics", ok = (ok)), false, cx);
                }
                cx.notify();
            }))
            .child(scroll_page("manage", handle, content))
            .into_any_element()
    }
}
