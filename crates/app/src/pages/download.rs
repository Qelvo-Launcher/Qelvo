//! Download centre: vanilla game versions, modpacks, Modrinth/CurseForge
//! content search and the project detail page.

use crate::app::AppView;
use crate::i18n as t;
use crate::nav::*;
use crate::pages::manage::choice_chip;
use crate::pages::{scroll_page, text_field};
use crate::runtime::Command;
use crate::state::{DownloadJob, JobState, ProjectDetailState, ProjectSource};
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::curseforge::{ClassId, CurseForgeMod};
use qelvo_core::download::CancellationToken;
use qelvo_core::manifest::{VersionKindFilter, VersionSummary};
use qelvo_core::modrinth::{ModrinthClient, ProjectType, SearchQuery, SortIndex};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn project_type_for_tab(tab: DownloadTab) -> ProjectType {
    match tab {
        DownloadTab::Game | DownloadTab::Modpack => ProjectType::Modpack,
        DownloadTab::Mod => ProjectType::Mod,
        DownloadTab::ResourcePack => ProjectType::ResourcePack,
        DownloadTab::Shader => ProjectType::Shader,
        DownloadTab::World => ProjectType::World,
    }
}

fn class_id_for_tab(tab: DownloadTab) -> ClassId {
    match tab {
        DownloadTab::Game | DownloadTab::Modpack => ClassId::Modpacks,
        DownloadTab::Mod => ClassId::Mods,
        DownloadTab::ResourcePack => ClassId::ResourcePacks,
        DownloadTab::Shader => ClassId::Shaders,
        DownloadTab::World => ClassId::Worlds,
    }
}

fn target_subdir(project_type: ProjectType) -> &'static str {
    match project_type {
        ProjectType::Mod => "mods",
        ProjectType::Modpack => "",
        ProjectType::ResourcePack => "resourcepacks",
        ProjectType::Shader => "shaderpacks",
        ProjectType::World => "saves",
        ProjectType::Datapack => "datapacks",
    }
}

fn version_type_label(kind: &str) -> &'static str {
    match kind {
        "release" => "正式版",
        "snapshot" => "快照",
        "old_beta" => "旧测试版",
        "old_alpha" => "旧 alpha",
        "installed" => "本地已安装",
        _ => "版本",
    }
}

impl AppView {
    pub fn render_download(
        &mut self,
        tab: DownloadTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match tab {
            DownloadTab::Game => self.render_download_game(cx),
            DownloadTab::Modpack => self.render_download_modpack(window, cx),
            _ => self.render_download_search(tab, window, cx),
        }
    }

    // ------------------------------------------------------------------
    // Game versions
    // ------------------------------------------------------------------

    fn install_game_version(&mut self, version: VersionSummary, cx: &mut Context<Self>) {
        if version.url.is_empty() && !version.version_type.eq("installed") {
            self.set_status(
                "该版本来自离线缓存，没有下载地址；已安装版本无需重复安装。",
                true,
                cx,
            );
            return;
        }
        if version.url.is_empty() {
            self.set_status("该版本已经安装到本地", false, cx);
            return;
        }
        let paths = self.paths.clone();
        let http = self.http();
        let options = self.download_options();
        let version_id = version.id.clone();
        let version_retry = version.clone();
        let paths_retry = paths.clone();
        let http_retry = http.clone();
        let options_retry = options.clone();
        let retry: Box<dyn Fn(u64, CancellationToken) -> Command> =
            Box::new(move |new_id, cancel| Command::InstallVersion {
                id: new_id,
                version: version_retry.clone(),
                paths: paths_retry.clone(),
                http: http_retry.clone(),
                options: options_retry.clone(),
                cancel,
            });
        let cancel = CancellationToken::new();
        let id = self.start_job(
            format!("安装游戏 {}", version_id),
            cancel.clone(),
            Some(retry),
            Some(version_id.clone()),
            cx,
        );
        self.pending_refreshes += 1;
        self.runtime.send(Command::InstallVersion {
            id,
            version,
            paths,
            http,
            options,
            cancel,
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn render_download_game(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.ui.installed_versions = self.installed_version_ids();
        let installed: BTreeSet<String> = self.ui.installed_versions.iter().cloned().collect();
        let query = self.inputs.text("download_search", cx);
        let filter = self.version_filter;
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::DOWNLOAD_GAME,
            Some("从 Mojang 官方版本清单选择并安装游戏；所有文件按官方 SHA-1 校验。"),
        ));

        let mut toolbar = ui::card("download-game-toolbar")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        let mut filter_chips: Vec<AnyElement> = Vec::new();
        for (i, kind) in VersionKindFilter::ALL.into_iter().enumerate() {
            filter_chips.push(
                FilterChip::new(("download-game-filter", i), kind.label())
                    .selected(filter == kind)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        this.version_filter = kind;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        toolbar = toolbar
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().w(px(260.)).child(text_field(
                        "download-game-search",
                        self.inputs.entity("download_search"),
                        t::DOWNLOAD_SEARCH_GAME_PH,
                    )))
                    .child(
                        MaterialButton::new("download-game-load")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("cloud_download"))
                            .disabled(self.manifest_loading)
                            .child(t::DOWNLOAD_LOAD_GAME_LIST)
                            .on_click(cx.listener(|this, _, _, cx| this.load_manifest(cx))),
                    )
                    .when(self.manifest_loading, |d| {
                        d.child(ui::secondary(t::LOADING_MANIFEST))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(6.))
                    .flex_wrap()
                    .children(filter_chips),
            );
        if let Some(status) = &self.manifest_status {
            toolbar = toolbar.child(if status.error {
                ui::error_box("download-game-error", status.text.clone())
            } else {
                ui::info_box("download-game-info", status.text.clone())
            });
        }
        if self.manifest.is_none() && !self.ui.installed_versions.is_empty() {
            self.manifest = Some(qelvo_core::manifest::VersionManifest::installed_only(
                &self.ui.installed_versions,
            ));
            toolbar = toolbar.child(ui::warning_box(
                "download-game-cache",
                "尚未加载网络清单：当前只显示本地已安装版本。",
            ));
        }
        column = column.child(toolbar);

        let mut list_card = ui::card("download-game-list")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(6.));
        if let Some(manifest) = &self.manifest {
            let versions = manifest.filter(&query, filter, &installed);
            if versions.is_empty() {
                list_card = list_card.child(ui::empty_state(
                    "download-game-empty",
                    t::DOWNLOAD_GAME_EMPTY,
                ));
            }
            for (index, version) in versions.into_iter().take(80).enumerate() {
                let is_installed = installed.contains(&version.id);
                let v = version.clone();
                let mut row = div()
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
                            .min_w(px(200.))
                            .child(ui::label(version.id.clone()))
                            .child(ui::secondary(format!(
                                "{} · {}{}",
                                version_type_label(&version.version_type),
                                if version.release_time.is_empty() {
                                    "时间未知".to_string()
                                } else {
                                    version.release_time.clone()
                                },
                                if is_installed { " · 已安装" } else { "" }
                            ))),
                    );
                if is_installed {
                    row = row.child(
                        FilterChip::new(("download-game-installed", index), t::DOWNLOAD_INSTALLED)
                            .selected(true),
                    );
                } else if version.url.is_empty() {
                    row = row.child(ui::secondary("离线缓存不可安装"));
                } else {
                    row = row.child(
                        MaterialButton::new(("download-game-install", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .icon(crate::app::symbol("download"))
                            .child(t::DOWNLOAD_INSTALL)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.install_game_version(v.clone(), cx);
                            })),
                    );
                }
                list_card = list_card.child(row);
            }
        } else {
            list_card = list_card.child(ui::empty_state(
                "download-game-empty",
                t::DOWNLOAD_GAME_EMPTY,
            ));
        }
        column = column.child(list_card);

        let handle = self.scroll_handle("download");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("download", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Modpack import
    // ------------------------------------------------------------------

    fn install_modpack(&mut self, cx: &mut Context<Self>) {
        let Some(info) = self.ui.modpack.info.clone() else {
            self.set_status("请先检查整合包文件或链接", true, cx);
            return;
        };
        let archive = PathBuf::from(self.ui.modpack.path.trim());
        if !archive.is_file() {
            self.set_status("整合包文件不存在，请重新检查", true, cx);
            return;
        }
        let target_dir = self
            .selected_instance()
            .map(|instance| self.instance_game_dir(instance))
            .unwrap_or_else(|| self.paths.default_game_dir.clone());
        let id = self.next_job_id();
        let cancel = CancellationToken::new();
        self.jobs.insert(
            0,
            DownloadJob {
                id,
                title: format!("安装整合包：{}", info.name),
                progress: Default::default(),
                state: JobState::Running,
                cancel: cancel.clone(),
                target_instance: self.selected_instance().map(|i| i.id.clone()),
                retry: None,
            },
        );
        self.job_panel_open = true;
        self.ui.modpack.installing = true;
        self.pending_refreshes += 1;
        self.runtime.send(Command::InstallModpack {
            id,
            archive,
            info,
            target_dir,
            curse_api_key: self.ui.curse_api_key.clone(),
            http: self.http(),
            options: self.download_options(),
            cancel,
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn render_download_modpack(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::DOWNLOAD_MODPACK,
            Some("导入本地整合包或 https 链接；导入前会检查格式并拒绝路径穿越与符号链接。"),
        ));
        let target_name = self
            .selected_instance()
            .map(|i| i.name.clone())
            .unwrap_or_else(|| "默认游戏目录".into());
        let mut import_card = ui::card("download-modpack-import")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::DOWNLOAD_IMPORT_MODPACK))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().flex_1().min_w(px(240.)).child(text_field(
                        "download-modpack-path",
                        self.inputs.entity("update_path"),
                        t::DOWNLOAD_IMPORT_MODPACK_PH,
                    )))
                    .child(
                        MaterialButton::new("download-modpack-inspect")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("inventory"))
                            .child(t::DOWNLOAD_IMPORT_BUTTON)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.inspect_modpack_from_input(window, cx);
                            })),
                    ),
            )
            .child(ui::secondary(t::DOWNLOAD_IMPORT_HINT))
            .child(ui::secondary(format!(
                "导入目标：{target_name}（可在“实例列表”中选择目标实例）"
            )));

        if !self.ui.modpack.status.is_empty() {
            import_card = import_card.child(ui::success_box(
                "download-modpack-status",
                self.ui.modpack.status.clone(),
            ));
        }
        if let Some(info) = &self.ui.modpack.info {
            import_card = import_card
                .child(ui::divider())
                .child(ui::stat_row("格式", info.format.label()))
                .child(ui::stat_row("名称", info.name.clone()))
                .child(ui::stat_row("版本", info.version.clone()))
                .child(ui::stat_row("Minecraft", info.mc_version.clone()))
                .child(ui::stat_row(
                    "加载器",
                    info.loader
                        .as_ref()
                        .map(|l| format!("{} {}", l.kind.label(), l.version))
                        .unwrap_or_else(|| "原版".into()),
                ))
                .child(ui::stat_row("文件数", format!("{} 个", info.files.len())))
                .when(!info.description.is_empty(), |d| {
                    d.child(ui::secondary(info.description.clone()))
                })
                .child(
                    MaterialButton::new("download-modpack-install")
                        .variant(ButtonVariant::Filled)
                        .icon(crate::app::symbol("download"))
                        .disabled(self.ui.modpack.installing)
                        .child(if self.ui.modpack.installing {
                            t::LOADING.to_string()
                        } else {
                            "安装整合包".to_string()
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.install_modpack(cx))),
                );
        }
        column = column.child(import_card);

        let handle = self.scroll_handle("download");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("download", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Content search (Modrinth / CurseForge)
    // ------------------------------------------------------------------

    fn run_search(&mut self, tab: DownloadTab, cx: &mut Context<Self>) {
        let query = self.inputs.text("download_search", cx).trim().to_string();
        if query.is_empty() {
            self.set_status("请输入搜索关键词", true, cx);
            return;
        }
        // Chinese characters are supported by neither source's project-name
        // index without an extra licensed mapping; show the blocked notice.
        if query
            .chars()
            .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
        {
            self.set_status(t::MODRINTH_ZH_BLOCKED, true, cx);
            return;
        }
        let game_version = self
            .inputs
            .text("search_game_version", cx)
            .trim()
            .to_string();
        let category = self.inputs.text("search_category", cx).trim().to_string();
        let sort_index = self.search.sort;
        self.search.error = None;
        self.search.status = None;
        self.search.query_sent = query.clone();
        self.search.request_id = self.search.request_id.wrapping_add(1);
        let request_id = self.search.request_id;
        if self.search.source == "curseforge" {
            let Some(api_key) = self.ui.curse_api_key.clone() else {
                self.search.error = Some(t::CURSEFORGE_BLOCKED.to_string());
                self.search.loading = false;
                cx.notify();
                return;
            };
            self.search.loading = true;
            self.search.hits.clear();
            let index = self.search.page.saturating_mul(20);
            let category_id = category.trim().parse::<u32>().ok();
            let sort_field = match sort_index {
                1 => 6,
                4 => 3,
                _ => 2,
            };
            self.pending_refreshes += 1;
            self.runtime.send(Command::CurseForgeSearch {
                request_id,
                query,
                class_id: class_id_for_tab(tab),
                game_version: (!game_version.is_empty()).then(|| game_version.clone()),
                category_id,
                sort_field,
                index,
                api_key: Some(api_key),
                http: self.http(),
            });
        } else {
            self.search.loading = true;
            self.search.curse_hits.clear();
            let mut q = SearchQuery::new(project_type_for_tab(tab));
            q.query = query;
            q.page = self.search.page;
            q.game_version = (!game_version.is_empty()).then_some(game_version);
            q.category = (!category.is_empty()).then_some(category);
            q.sort = match sort_index {
                1 => SortIndex::Downloads,
                2 => SortIndex::Follows,
                3 => SortIndex::Newest,
                4 => SortIndex::Updated,
                _ => SortIndex::Relevance,
            };
            self.pending_refreshes += 1;
            self.runtime.send(Command::ModrinthSearch {
                request_id,
                query: q,
                http: self.http(),
            });
        }
        self.kick_poll(cx);
        cx.notify();
    }

    fn open_modrinth_project(
        &mut self,
        project_id: String,
        project_type: ProjectType,
        cx: &mut Context<Self>,
    ) {
        let request_id = self.next_job_id();
        self.detail = Some(ProjectDetailState {
            request_id,
            source: ProjectSource::Modrinth,
            project: None,
            versions: Vec::new(),
            selected_version: 0,
            loading: true,
            error: None,
            curse_mod: None,
            curse_files: Vec::new(),
            project_type,
            selected_file: 0,
        });
        self.ui.detail_section = 0;
        self.pending_refreshes += 1;
        self.runtime.send(Command::ModrinthProject {
            request_id,
            id: project_id,
            http: self.http(),
        });
        self.navigate(Page::ProjectDetail, cx);
        self.kick_poll(cx);
        cx.notify();
    }

    fn open_curse_project(
        &mut self,
        project: CurseForgeMod,
        project_type: ProjectType,
        cx: &mut Context<Self>,
    ) {
        let request_id = self.next_job_id();
        let mod_id = project.id;
        self.detail = Some(ProjectDetailState {
            request_id,
            source: ProjectSource::CurseForge,
            project: None,
            versions: Vec::new(),
            selected_version: 0,
            loading: true,
            error: None,
            curse_mod: Some(project),
            curse_files: Vec::new(),
            project_type,
            selected_file: 0,
        });
        self.ui.detail_section = 1;
        self.pending_refreshes += 1;
        self.runtime.send(Command::CurseForgeFiles {
            request_id,
            mod_id,
            game_version: None,
            api_key: self.ui.curse_api_key.clone(),
            http: self.http(),
        });
        self.navigate(Page::ProjectDetail, cx);
        self.kick_poll(cx);
        cx.notify();
    }

    fn render_download_search(
        &mut self,
        tab: DownloadTab,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = match tab {
            DownloadTab::Mod => t::DOWNLOAD_MOD,
            DownloadTab::ResourcePack => t::DOWNLOAD_RESOURCEPACK,
            DownloadTab::Shader => t::DOWNLOAD_SHADER,
            DownloadTab::World => t::DOWNLOAD_WORLD,
            _ => t::DOWNLOAD_TITLE,
        };
        let source = self.search.source.clone();
        let is_curse = source == "curseforge";

        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            title,
            Some("从 Modrinth 或 CurseForge 搜索并安装内容；下载文件按官方提供的哈希校验。"),
        ));
        column = column.child(ui::info_box(
            "download-zh-notice",
            t::DOWNLOAD_MODRINTH_SEARCH_BLOCKED,
        ));

        let mut toolbar = ui::card("download-search-toolbar")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        let source_row = div()
            .flex()
            .items_center()
            .gap(rem(8.))
            .flex_wrap()
            .child(ui::label(t::DOWNLOAD_SOURCE))
            .child(
                FilterChip::new("download-source-modrinth", t::DOWNLOAD_SOURCE_MODRINTH)
                    .selected(!is_curse)
                    .on_toggle(cx.listener(|this, _, _, cx| {
                        this.search.source = "modrinth".into();
                        this.search.page = 0;
                        this.search.error = None;
                        cx.notify();
                    })),
            )
            .child(
                FilterChip::new("download-source-curseforge", t::DOWNLOAD_SOURCE_CURSEFORGE)
                    .selected(is_curse)
                    .on_toggle(cx.listener(|this, _, _, cx| {
                        this.search.source = "curseforge".into();
                        this.search.page = 0;
                        this.search.error = None;
                        cx.notify();
                    })),
            );
        toolbar = toolbar
            .child(source_row)
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().flex_1().min_w(px(240.)).child(text_field(
                        "download-search-field",
                        self.inputs.entity("download_search"),
                        t::DOWNLOAD_SEARCH_CONTENT_PH,
                    )))
                    .child(
                        MaterialButton::new("download-search-go")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("search"))
                            .disabled(self.search.loading)
                            .child(t::SEARCH)
                            .on_click(cx.listener(move |this, _, _, cx| this.run_search(tab, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().w(px(170.)).child(text_field(
                        "download-search-game-version",
                        self.inputs.entity("search_game_version"),
                        "游戏版本（如 1.21.1）",
                    )))
                    .child(div().w(px(180.)).child(text_field(
                        "download-search-category",
                        self.inputs.entity("search_category"),
                        if is_curse {
                            "CurseForge 类别 ID（可选）"
                        } else {
                            "Modrinth 类别（如 optimization）"
                        },
                    ))),
            );
        let mut sort_row = div()
            .flex()
            .items_center()
            .gap(rem(6.))
            .flex_wrap()
            .child(ui::label("排序"));
        for (index, label) in ["相关度", "下载量", "关注", "最新发布", "最近更新"]
            .into_iter()
            .enumerate()
        {
            sort_row = sort_row.child(
                FilterChip::new(("download-sort", index), label)
                    .selected(self.search.sort == index as u8)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        this.search.sort = index as u8;
                        this.search.page = 0;
                        cx.notify();
                    })),
            );
        }
        toolbar = toolbar.child(sort_row);
        if is_curse {
            toolbar = toolbar.child(ui::secondary(
                "CurseForge：游戏版本与类别 ID 用于筛选，排序映射为官方热度/下载量/最近更新字段；无 Key 时受阻。",
            ));
        } else {
            toolbar = toolbar.child(ui::secondary(
                "Modrinth：按游戏版本、类别与排序组合筛选；分页每页 20 项。",
            ));
        }
        if is_curse && self.ui.curse_api_key.is_none() {
            toolbar = toolbar.child(ui::warning_box(
                "download-curse-no-key",
                t::CURSEFORGE_BLOCKED,
            ));
        }
        if is_curse && self.ui.curse_api_key.is_some() {
            toolbar = toolbar.child(ui::secondary("已检测到 CurseForge API Key。"));
        }
        if let Some(error) = &self.search.error {
            toolbar = toolbar.child(ui::error_box("download-search-error", error.clone()));
        }
        if self.search.loading {
            toolbar = toolbar.child(ui::secondary(if is_curse {
                "正在搜索 CurseForge…".to_string()
            } else {
                t::DOWNLOAD_LOADING_RESULTS.to_string()
            }));
        }
        column = column.child(toolbar);

        let mut results = ui::card("download-search-results")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.));
        if !self.search.loading
            && self.search.hits.is_empty()
            && self.search.curse_hits.is_empty()
            && self.search.error.is_none()
        {
            results = results.child(ui::empty_state(
                "download-search-empty",
                t::DOWNLOAD_SEARCH_HINT,
            ));
        }
        if is_curse {
            for (index, item) in self.search.curse_hits.clone().into_iter().enumerate() {
                let project_type = project_type_for_tab(tab);
                let item_for_click = item.clone();
                let categories = item
                    .categories
                    .iter()
                    .map(|c| c.name.clone())
                    .collect::<Vec<_>>()
                    .join("、");
                results = results.child(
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
                                .min_w(px(220.))
                                .child(ui::label(item.name.clone()))
                                .child(ui::secondary(item.summary.clone()))
                                .child(ui::secondary(format!(
                                    "下载 {} · {}{}",
                                    item.download_count,
                                    if categories.is_empty() {
                                        "未分类".to_string()
                                    } else {
                                        categories
                                    },
                                    if item.date_modified.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {}", item.date_modified)
                                    }
                                ))),
                        )
                        .child(
                            MaterialButton::new(("download-curse-open", index))
                                .variant(ButtonVariant::Tonal)
                                .button_size(ButtonSize::Small)
                                .child(t::DOWNLOAD_DETAILS)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_curse_project(
                                        item_for_click.clone(),
                                        project_type,
                                        cx,
                                    );
                                })),
                        ),
                );
            }
        } else {
            for (index, hit) in self.search.hits.clone().into_iter().enumerate() {
                let project_id = hit.project_id.clone();
                let project_type = project_type_for_tab(tab);
                results = results.child(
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
                                .min_w(px(220.))
                                .child(ui::label(hit.title.clone()))
                                .child(ui::secondary(hit.description.clone()))
                                .child(ui::secondary(format!(
                                    "{} · 下载 {} · 关注 {}{}",
                                    if hit.author.is_empty() {
                                        "未知作者".to_string()
                                    } else {
                                        hit.author.clone()
                                    },
                                    hit.downloads,
                                    hit.follows,
                                    if hit.date_modified.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {}", hit.date_modified)
                                    }
                                ))),
                        )
                        .child(
                            MaterialButton::new(("download-hit-open", index))
                                .variant(ButtonVariant::Tonal)
                                .button_size(ButtonSize::Small)
                                .child(t::DOWNLOAD_DETAILS)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_modrinth_project(
                                        project_id.clone(),
                                        project_type,
                                        cx,
                                    );
                                })),
                        ),
                );
            }
        }
        // Pagination.
        let has_results = if is_curse {
            !self.search.curse_hits.is_empty()
        } else {
            !self.search.hits.is_empty()
        };
        if has_results || self.search.page > 0 {
            let total_pages = if is_curse {
                None
            } else if self.search.total_hits > 0 {
                Some((self.search.total_hits - 1) / 20 + 1)
            } else {
                None
            };
            let next_enabled = if is_curse {
                self.search.curse_hits.len() >= 20
            } else {
                total_pages.is_none_or(|p| self.search.page + 1 < p)
            };
            results = results.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        MaterialButton::new("download-page-prev")
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .disabled(self.search.page == 0 || self.search.loading)
                            .child(t::DOWNLOAD_PREV_PAGE)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.search.page = this.search.page.saturating_sub(1);
                                this.run_search(tab, cx);
                            })),
                    )
                    .child(ui::secondary(match total_pages {
                        Some(total) => format!(
                            "{} {} / {}（共 {} 项）",
                            t::DOWNLOAD_PAGE,
                            self.search.page + 1,
                            total,
                            self.search.total_hits
                        ),
                        None => format!("{} {}", t::DOWNLOAD_PAGE, self.search.page + 1),
                    }))
                    .child(
                        MaterialButton::new("download-page-next")
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .disabled(!next_enabled || self.search.loading)
                            .child(t::DOWNLOAD_NEXT_PAGE)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.search.page = this.search.page.saturating_add(1);
                                this.run_search(tab, cx);
                            })),
                    ),
            );
        }
        column = column.child(results);

        let handle = self.scroll_handle("download");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("download", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Project detail page
    // ------------------------------------------------------------------

    pub fn install_detail_selected(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.as_ref() else {
            self.set_status("没有可安装的项目", true, cx);
            return;
        };
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status("请先在“实例列表”中选择一个目标实例", true, cx);
            return;
        };
        let game_dir = self.instance_game_dir(&instance);
        let target_dir = {
            let sub = target_subdir(detail.project_type);
            if sub.is_empty() {
                game_dir.clone()
            } else {
                game_dir.join(sub)
            }
        };
        if let Err(e) = std::fs::create_dir_all(&target_dir) {
            self.set_status(format!("无法创建目标目录：{e}"), true, cx);
            return;
        }
        match detail.source {
            ProjectSource::Modrinth => {
                let versions = detail.versions.clone();
                let Some(version) = versions.get(detail.selected_version).cloned() else {
                    self.set_status("请先选择一个版本", true, cx);
                    return;
                };
                let project_type = detail.project_type;
                let http = self.http();
                let options = self.download_options();
                let versions_retry = versions.clone();
                let target_retry = target_dir.clone();
                let http_retry = http.clone();
                let options_retry = options.clone();
                let version_retry = version.clone();
                let retry: Box<dyn Fn(u64, CancellationToken) -> Command> =
                    Box::new(move |new_id, cancel| {
                        let _ = &version_retry;
                        Command::InstallModrinth {
                            id: new_id,
                            versions: versions_retry.clone(),
                            project_type,
                            target_dir: target_retry.clone(),
                            http: http_retry.clone(),
                            options: options_retry.clone(),
                            cancel,
                        }
                    });
                let cancel = CancellationToken::new();
                let title = format!("安装 {}", version.name.clone());
                let id = self.start_job(
                    title,
                    cancel.clone(),
                    Some(retry),
                    Some(instance.id.clone()),
                    cx,
                );
                self.pending_refreshes += 1;
                self.runtime.send(Command::InstallModrinth {
                    id,
                    versions: vec![version],
                    project_type,
                    target_dir,
                    http,
                    options,
                    cancel,
                });
                self.kick_poll(cx);
                cx.notify();
            }
            ProjectSource::CurseForge => {
                let files = detail.curse_files.clone();
                let Some(file) = files.get(detail.selected_file).cloned() else {
                    self.set_status("请先选择一个文件", true, cx);
                    return;
                };
                let Some(api_key) = self.ui.curse_api_key.clone() else {
                    self.set_status(t::CURSEFORGE_BLOCKED, true, cx);
                    return;
                };
                let mod_id = detail
                    .curse_mod
                    .as_ref()
                    .map(|m| m.id)
                    .unwrap_or(file.mod_id);
                let file_id = file.id;
                let http = self.http();
                let options = self.download_options();
                let target_retry = target_dir.clone();
                let http_retry = http.clone();
                let options_retry = options.clone();
                let api_retry = Some(api_key.clone());
                let retry: Box<dyn Fn(u64, CancellationToken) -> Command> =
                    Box::new(move |new_id, cancel| Command::InstallCurseForge {
                        id: new_id,
                        mod_id,
                        file_id,
                        target_dir: target_retry.clone(),
                        api_key: api_retry.clone(),
                        http: http_retry.clone(),
                        options: options_retry.clone(),
                        cancel,
                    });
                let cancel = CancellationToken::new();
                let title = format!("安装 CurseForge 文件 {}", file.file_name);
                let id = self.start_job(
                    title,
                    cancel.clone(),
                    Some(retry),
                    Some(instance.id.clone()),
                    cx,
                );
                self.pending_refreshes += 1;
                self.runtime.send(Command::InstallCurseForge {
                    id,
                    mod_id,
                    file_id,
                    target_dir,
                    api_key: Some(api_key),
                    http,
                    options,
                    cancel,
                });
                self.kick_poll(cx);
                cx.notify();
            }
        }
    }

    pub fn render_project_detail(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(detail) = self.detail.as_ref() else {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .p(rem(24.))
                .child(ui::empty_state(
                    "detail-empty",
                    "没有项目详情，请从下载中心选择项目。",
                ))
                .into_any_element();
        };
        let source = match detail.source {
            ProjectSource::Modrinth => t::DOWNLOAD_SOURCE_MODRINTH,
            ProjectSource::CurseForge => t::DOWNLOAD_SOURCE_CURSEFORGE,
        };
        let project_title = detail
            .project
            .as_ref()
            .map(|p| p.title.clone())
            .or_else(|| detail.curse_mod.as_ref().map(|m| m.name.clone()))
            .unwrap_or_else(|| t::DOWNLOAD_DETAILS.to_string());
        let loading = detail.loading;
        let error = detail.error.clone();
        let section = self.ui.detail_section;
        let project_type = detail.project_type;

        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(rem(8.))
                .flex_wrap()
                .child(ui::page_header(
                    project_title.clone(),
                    Some(&format!("{} · {}", t::DOWNLOAD_SOURCE_LABEL, source)),
                ))
                .child(
                    MaterialButton::new("detail-back")
                        .variant(ButtonVariant::Tonal)
                        .icon(crate::app::symbol("arrow_back"))
                        .child(t::DOWNLOAD_BACK)
                        .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                ),
        );
        let mut tabs = div().flex().items_center().gap(rem(6.)).flex_wrap();
        tabs = tabs
            .child(
                FilterChip::new("detail-tab-info", t::DOWNLOAD_DESCRIPTION)
                    .selected(section == 0)
                    .on_toggle(cx.listener(|this, _, _, cx| {
                        this.ui.detail_section = 0;
                        cx.notify();
                    })),
            )
            .child(
                FilterChip::new("detail-tab-versions", t::DOWNLOAD_VERSION)
                    .selected(section == 1)
                    .on_toggle(cx.listener(|this, _, _, cx| {
                        this.ui.detail_section = 1;
                        cx.notify();
                    })),
            );
        column = column.child(tabs);
        if loading {
            column = column.child(ui::info_box("detail-loading", t::LOADING));
        }
        if let Some(err) = error {
            column = column.child(ui::error_box("detail-error", err));
        }

        if section == 0 {
            let detail = self.detail.as_ref().expect("checked above");
            let mut info = ui::card("detail-info-card")
                .p(rem(16.))
                .flex()
                .flex_col()
                .gap(rem(6.));
            match detail.source {
                ProjectSource::Modrinth => {
                    if let Some(project) = &detail.project {
                        info = info
                            .child(ui::section_title(t::DOWNLOAD_DESCRIPTION))
                            .when(!project.description.is_empty(), |d| {
                                d.child(ui::label(project.description.clone()))
                            })
                            .when(!project.body.is_empty(), |d| {
                                d.child(ui::secondary(project.body.clone()))
                            })
                            .child(ui::divider())
                            .child(ui::stat_row("项目 ID", project.id.clone()))
                            .child(ui::stat_row("Slug", project.slug.clone()))
                            .child(ui::stat_row(
                                "分类",
                                if project.categories.is_empty() {
                                    "未分类".into()
                                } else {
                                    project.categories.join("、")
                                },
                            ))
                            .child(ui::stat_row("下载量", project.downloads.to_string()))
                            .child(ui::stat_row("关注数", project.followers.to_string()))
                            .child(ui::stat_row(
                                "支持加载器",
                                if project.loaders.is_empty() {
                                    "未标注".into()
                                } else {
                                    project.loaders.join("、")
                                },
                            ))
                            .child(ui::stat_row(
                                "支持版本",
                                if project.game_versions.is_empty() {
                                    "未标注".into()
                                } else {
                                    project.game_versions.join("、")
                                },
                            ));
                        if let Some(url) = &project.source_url {
                            info = info.child(ui::secondary(format!("源码：{url}")));
                        }
                    } else {
                        info = info.child(ui::secondary("正在读取项目信息…"));
                    }
                }
                ProjectSource::CurseForge => {
                    if let Some(project) = &detail.curse_mod {
                        let categories = project
                            .categories
                            .iter()
                            .map(|c| c.name.clone())
                            .collect::<Vec<_>>()
                            .join("、");
                        info = info
                            .child(ui::section_title(t::DOWNLOAD_DESCRIPTION))
                            .child(ui::label(project.name.clone()))
                            .child(ui::secondary(project.summary.clone()))
                            .child(ui::divider())
                            .child(ui::stat_row("项目 ID", project.id.to_string()))
                            .child(ui::stat_row("Slug", project.slug.clone()))
                            .child(ui::stat_row(
                                "分类",
                                if categories.is_empty() {
                                    "未分类".into()
                                } else {
                                    categories
                                },
                            ))
                            .child(ui::stat_row("下载量", project.download_count.to_string()))
                            .child(ui::stat_row("修改时间", project.date_modified.clone()));
                        if let Some(link) =
                            project.links.as_ref().filter(|l| !l.website_url.is_empty())
                        {
                            info = info.child(ui::secondary(format!("网站：{}", link.website_url)));
                        }
                    } else {
                        info = info.child(ui::secondary("正在读取项目信息…"));
                    }
                }
            }
            column = column.child(info);
        } else {
            let detail = self.detail.as_ref().expect("checked above");
            let gv_filter = self
                .inputs
                .text("detail_game_version", cx)
                .trim()
                .to_string();
            let loader_filter = self.inputs.text("detail_loader", cx).trim().to_lowercase();
            let mut versions_card = ui::card("detail-versions-card")
                .p(rem(16.))
                .flex()
                .flex_col()
                .gap(rem(8.))
                .child(ui::section_title(t::DOWNLOAD_VERSION))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(div().w(px(180.)).child(text_field(
                            "detail-filter-gv",
                            self.inputs.entity("detail_game_version"),
                            t::DOWNLOAD_GAME_VERSION,
                        )))
                        .child(div().w(px(180.)).child(text_field(
                            "detail-filter-loader",
                            self.inputs.entity("detail_loader"),
                            t::DOWNLOAD_LOADER,
                        ))),
                );
            match detail.source {
                ProjectSource::Modrinth => {
                    let filtered = ModrinthClient::filter_versions(
                        detail.versions.clone(),
                        if gv_filter.is_empty() {
                            None
                        } else {
                            Some(&gv_filter)
                        },
                        if loader_filter.is_empty() {
                            None
                        } else {
                            Some(&loader_filter)
                        },
                        detail.project_type,
                    );
                    if filtered.is_empty() {
                        versions_card = versions_card.child(ui::empty_state(
                            "detail-versions-empty",
                            t::DOWNLOAD_NO_VERSIONS,
                        ));
                    }
                    let selected_id = detail
                        .versions
                        .get(detail.selected_version)
                        .map(|v| v.id.clone());
                    for (index, version) in filtered.into_iter().enumerate() {
                        let selected = selected_id.as_deref() == Some(version.id.as_str());
                        let id = version.id.clone();
                        versions_card = versions_card.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(rem(8.))
                                .flex_wrap()
                                .p(rem(8.))
                                .rounded(RADIUS_CARD)
                                .bg(color(ColorRole::SURFACE_CONTAINER))
                                .when(selected, |d| {
                                    d.border_1().border_color(color(ColorRole::PRIMARY))
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w(px(220.))
                                        .child(ui::label(format!(
                                            "{} · {}",
                                            version.version_number,
                                            if version.name.is_empty() {
                                                &version.id
                                            } else {
                                                &version.name
                                            }
                                        )))
                                        .child(ui::secondary(format!(
                                            "{} · {} · {}",
                                            if version.version_type.is_empty() {
                                                "版本"
                                            } else {
                                                &version.version_type
                                            },
                                            version.game_versions.join("、"),
                                            version.loaders.join("、")
                                        )))
                                        .when(!version.date_published.is_empty(), |d| {
                                            d.child(ui::secondary(version.date_published.clone()))
                                        }),
                                )
                                .child(
                                    choice_chip(
                                        ("detail-version-select", index),
                                        if selected { "已选择" } else { t::SELECT },
                                        selected,
                                    )
                                    .on_toggle(cx.listener(
                                        move |this, _, _, cx| {
                                            if let Some(d) = this.detail.as_mut()
                                                && let Some(v) =
                                                    d.versions.iter().position(|x| x.id == id)
                                            {
                                                d.selected_version = v;
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                        );
                    }
                }
                ProjectSource::CurseForge => {
                    let files: Vec<(usize, _)> = detail
                        .curse_files
                        .iter()
                        .enumerate()
                        .filter(|(_, file)| {
                            gv_filter.is_empty()
                                || file.game_versions.is_empty()
                                || file.game_versions.iter().any(|v| v == &gv_filter)
                        })
                        .map(|(i, f)| (i, f.clone()))
                        .collect();
                    if files.is_empty() {
                        versions_card = versions_card.child(ui::empty_state(
                            "detail-files-empty",
                            t::DOWNLOAD_NO_VERSIONS,
                        ));
                    }
                    for (index, file) in files.into_iter().enumerate() {
                        let (file_id, file) = file;
                        let selected = detail.selected_file == file_id;
                        let sha = qelvo_core::curseforge::sha1_hash(&file)
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| "无 SHA-1（将拒绝下载）".into());
                        versions_card = versions_card.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(rem(8.))
                                .flex_wrap()
                                .p(rem(8.))
                                .rounded(RADIUS_CARD)
                                .bg(color(ColorRole::SURFACE_CONTAINER))
                                .when(selected, |d| {
                                    d.border_1().border_color(color(ColorRole::PRIMARY))
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w(px(220.))
                                        .child(ui::label(file.display_name.clone()))
                                        .child(ui::secondary(format!(
                                            "{} · {} · {}",
                                            file.file_name,
                                            ui::format_bytes(file.file_length),
                                            if file.file_date.is_empty() {
                                                "日期未知".to_string()
                                            } else {
                                                file.file_date.clone()
                                            }
                                        )))
                                        .child(ui::secondary(format!(
                                            "{} · SHA-1 {sha}",
                                            match file.release_type {
                                                1 => "正式版",
                                                2 => "测试版",
                                                3 => "Alpha",
                                                _ => "未知类型",
                                            }
                                        ))),
                                )
                                .child(
                                    choice_chip(
                                        ("detail-file-select", index),
                                        if selected { "已选择" } else { t::SELECT },
                                        selected,
                                    )
                                    .on_toggle(cx.listener(
                                        move |this, _, _, cx| {
                                            if let Some(d) = this.detail.as_mut() {
                                                d.selected_file = file_id;
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                        );
                    }
                }
            }
            versions_card = versions_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        MaterialButton::new("detail-install-button")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("download"))
                            .disabled(loading)
                            .child(t::DOWNLOAD_INSTALL_SELECTED)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.install_detail_selected(window, cx);
                            })),
                    )
                    .child(ui::secondary(format!(
                        "目标：{} · 类型：{}",
                        self.selected_instance()
                            .map(|i| i.name.clone())
                            .unwrap_or_else(|| "未选择实例".into()),
                        project_type.label()
                    ))),
            );
            column = column.child(versions_card);
        }

        let handle = self.scroll_handle("download_detail");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("download_detail", handle, content))
            .into_any_element()
    }
}
