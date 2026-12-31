//! Download centre: vanilla game versions, modpacks, Modrinth/CurseForge
//! content search and the project detail page.

use crate::app::AppView;
use crate::components::{
    ItemRow, chip_tile, chips_tile, form_tile, leading_icon, raw_tile, section_group,
    section_tiles, text_tile,
};
use crate::nav::*;
use crate::pages::{BrowseRequest, browse_button_for, scroll_page, text_field};
use crate::runtime::Command;
use crate::state::{DownloadJob, JobState, ProjectDetailState, ProjectSource};
use crate::t;
use crate::theme;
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

/// Open a project page in the system browser (same helper pattern as the
/// login device-code dialog in `overlays`).
fn open_external_url(path: &str) -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", "", path]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    cmd.stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.spawn()?;
    Ok(path.to_string())
}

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

fn version_type_label(kind: &str) -> String {
    match kind {
        "release" => t!("download.filter_release"),
        "snapshot" => t!("download.filter_snapshot"),
        "old_beta" => t!("download.old_beta"),
        "old_alpha" => t!("download.old_alpha"),
        "installed" => t!("download.installed_locally"),
        _ => t!("download.version"),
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
            self.set_status(t!("download.this_version_comes_from_the_offline"), true, cx);
            return;
        }
        if version.url.is_empty() {
            self.set_status(
                t!("download.this_version_is_already_installed_locally"),
                false,
                cx,
            );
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
            t!("download.install_game", arg0 = (version_id)),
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
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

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
        let search_control = div()
            .flex()
            .items_end()
            .gap(rem(theme::SP8))
            .flex_wrap()
            .child(div().w(px(280.)).max_w_full().child(text_field(
                "download-game-search",
                self.inputs.entity("download_search"),
                t!("download.search_game_ph"),
            )))
            .child(
                MaterialButton::new("download-game-load")
                    .variant(ButtonVariant::Filled)
                    .icon(crate::app::symbol("cloud_download"))
                    .disabled(self.manifest_loading)
                    .child(t!("download.load_game_list"))
                    .on_click(cx.listener(|this, _, _, cx| this.load_manifest(cx))),
            )
            .when(self.manifest_loading, |d| {
                d.child(ui::secondary(t!("status.loading_manifest")))
            });
        column = column.child(section_group(
            t!("download.game"),
            vec![
                form_tile(
                    "download-game-search-tile",
                    t!("common.search"),
                    Some(t!("download.game_source_mojang")),
                    search_control,
                ),
                chip_tile("download-game-filter-tile", filter_chips),
            ],
        ));

        if let Some(status) = &self.manifest_status {
            column = column.child(if status.error {
                ui::error_box("download-game-error", status.text.clone())
            } else {
                ui::info_box("download-game-info", status.text.clone())
            });
        }
        if self.manifest.is_none() && !self.ui.installed_versions.is_empty() {
            self.manifest = Some(qelvo_core::manifest::VersionManifest::installed_only(
                &self.ui.installed_versions,
            ));
            column = column.child(ui::warning_box(
                "download-game-cache",
                t!("download.network_manifest_not_loaded_yet_showing"),
            ));
        }

        let mut rows: Vec<ItemRow> = Vec::new();
        if let Some(manifest) = &self.manifest {
            let versions = manifest.filter(&query, filter, &installed);
            if versions.is_empty() {
                rows.push(
                    ItemRow::new("download-game-empty", t!("download.game_empty"))
                        .leading(leading_icon("sports_esports", false)),
                );
            }
            for (index, version) in versions.into_iter().take(80).enumerate() {
                let is_installed = installed.contains(&version.id);
                let v = version.clone();
                let meta = t!(
                    "download.version_meta",
                    kind = (version_type_label(&version.version_type)),
                    date = (if version.release_time.is_empty() {
                        t!("download.unknown_time")
                    } else {
                        ui::format_date_text(&version.release_time)
                    }),
                    installed = (if is_installed {
                        t!("download.installed")
                    } else {
                        String::new()
                    })
                );
                let trailing: AnyElement = if is_installed {
                    FilterChip::new(
                        ("download-game-installed", index),
                        t!("download.filter_installed"),
                    )
                    .selected(true)
                    .into_any_element()
                } else if version.url.is_empty() {
                    ui::secondary(t!("download.offline_cache_entries_cannot_be_installed"))
                        .into_any_element()
                } else {
                    MaterialButton::new(("download-game-install", index))
                        .variant(ButtonVariant::Tonal)
                        .button_size(ButtonSize::Small)
                        .icon(crate::app::symbol("download"))
                        .child(t!("download.install"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_game_version(v.clone(), cx);
                        }))
                        .into_any_element()
                };
                rows.push(
                    ItemRow::new(
                        ElementId::Name(format!("download-game-row-{index}").into()),
                        version.id.clone(),
                    )
                    .supporting(meta)
                    .leading(leading_icon("sports_esports", is_installed))
                    .selected(is_installed)
                    .trailing(trailing),
                );
            }
        } else {
            rows.push(
                ItemRow::new("download-game-empty", t!("download.game_empty"))
                    .leading(leading_icon("sports_esports", false)),
            );
        }
        column = column.child(section_group(
            t!("download.version"),
            rows.into_iter().map(ItemRow::into_tile).collect(),
        ));

        let handle = self.scroll_handle("download");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("download", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Modpack import
    // ------------------------------------------------------------------

    fn install_modpack(&mut self, cx: &mut Context<Self>) {
        let Some(info) = self.ui.modpack.info.clone() else {
            self.set_status(t!("download.check_the_modpack_file_or_url"), true, cx);
            return;
        };
        let archive = PathBuf::from(self.ui.modpack.path.trim());
        if !archive.is_file() {
            self.set_status(t!("download.the_modpack_file_does_not_exist"), true, cx);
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
                title: t!("download.install_modpack", arg0 = (info.name)),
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
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();
        let target_name = self
            .selected_instance()
            .map(|i| i.name.clone())
            .unwrap_or_else(|| t!("download.default_game_directory"));
        let import_tile = form_tile(
            "download-modpack-import-tile",
            t!("download.import_modpack"),
            Some(t!("download.import_hint")),
            div()
                .flex()
                .flex_col()
                .gap(rem(theme::SP8))
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(rem(theme::SP8))
                        .flex_wrap()
                        .child(div().flex_1().min_w(px(240.)).child(text_field(
                            "download-modpack-path",
                            self.inputs.entity("update_path"),
                            t!("download.import_modpack_ph"),
                        )))
                        .child(browse_button_for(
                            "download-modpack-browse",
                            "update_path",
                            BrowseRequest::file()
                                .filter(t!("common.browse_filter_modpack"), &["zip", "mrpack"]),
                            cx,
                        ))
                        .child(
                            MaterialButton::new("download-modpack-inspect")
                                .variant(ButtonVariant::Filled)
                                .icon(crate::app::symbol("inventory"))
                                .child(t!("download.import_button"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.inspect_modpack_from_input(window, cx);
                                })),
                        ),
                )
                .child(ui::secondary(t!(
                    "download.import_target_select_a_target_instance",
                    target_name = (target_name)
                ))),
        );
        column = column.child(section_group(
            t!("download.import_modpack"),
            vec![import_tile],
        ));

        if !self.ui.modpack.status.is_empty() {
            column = column.child(ui::success_box(
                "download-modpack-status",
                self.ui.modpack.status.clone(),
            ));
        }
        if let Some(info) = &self.ui.modpack.info {
            let mut detail_rows: Vec<ItemRow> = vec![
                ItemRow::new("download-modpack-format", info.format.label())
                    .overline(t!("download.format")),
                ItemRow::new("download-modpack-name", info.name.clone())
                    .overline(t!("worlds.name")),
                ItemRow::new("download-modpack-version", info.version.clone())
                    .overline(t!("download.version")),
                ItemRow::new("download-modpack-mc", info.mc_version.clone()).overline("Minecraft"),
                ItemRow::new(
                    "download-modpack-loader",
                    info.loader
                        .as_ref()
                        .map(|l| {
                            t!(
                                "instances.loader_version",
                                kind = (l.kind.label()),
                                version = (l.version)
                            )
                        })
                        .unwrap_or_else(|| t!("download.vanilla")),
                )
                .overline(t!("manage.loader_kind")),
                ItemRow::new(
                    "download-modpack-files",
                    t!("download.text", arg0 = (info.files.len())),
                )
                .overline(t!("download.file_count")),
            ];
            if !info.description.is_empty() {
                detail_rows.insert(
                    0,
                    ItemRow::new("download-modpack-desc", info.description.clone())
                        .overline(t!("download.description")),
                );
            }
            let mut tiles: Vec<crate::components::SegmentTile> =
                detail_rows.into_iter().map(ItemRow::into_tile).collect();
            tiles.push(raw_tile(
                "download-modpack-install-tile",
                div().flex().items_center().justify_end().child(
                    MaterialButton::new("download-modpack-install")
                        .variant(ButtonVariant::Filled)
                        .icon(crate::app::symbol("download"))
                        .disabled(self.ui.modpack.installing)
                        .child(if self.ui.modpack.installing {
                            t!("common.loading").to_string()
                        } else {
                            t!("download.install_modpack_2").to_string()
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.install_modpack(cx))),
                ),
            ));
            column = column.child(section_tiles(t!("download.modpack"), tiles));
        }

        let handle = self.scroll_handle("download");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("download", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Content search (Modrinth / CurseForge)
    // ------------------------------------------------------------------

    fn run_search(&mut self, tab: DownloadTab, cx: &mut Context<Self>) {
        let query = self.inputs.text("download_search", cx).trim().to_string();
        if query.is_empty() {
            self.set_status(t!("download.enter_search_keywords"), true, cx);
            return;
        }
        // Chinese characters are supported by neither source's project-name
        // index without an extra licensed mapping; show the blocked notice.
        if query
            .chars()
            .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
        {
            self.set_status(t!("diagnostics.modrinth_zh_blocked"), true, cx);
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
                self.search.error = Some(t!("diagnostics.curseforge_blocked").to_string());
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
        let source = self.search.source.clone();
        let is_curse = source == "curseforge";

        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();
        column = column.child(ui::info_box(
            "download-zh-notice",
            t!("download.modrinth_search_blocked"),
        ));

        let mut source_chips: Vec<AnyElement> = Vec::new();
        source_chips.push(
            FilterChip::new("download-source-modrinth", t!("download.source_modrinth"))
                .selected(!is_curse)
                .on_toggle(cx.listener(|this, _, _, cx| {
                    this.search.source = "modrinth".into();
                    this.search.page = 0;
                    this.search.error = None;
                    cx.notify();
                }))
                .into_any_element(),
        );
        source_chips.push(
            FilterChip::new(
                "download-source-curseforge",
                t!("download.source_curseforge"),
            )
            .selected(is_curse)
            .on_toggle(cx.listener(|this, _, _, cx| {
                this.search.source = "curseforge".into();
                this.search.page = 0;
                this.search.error = None;
                cx.notify();
            }))
            .into_any_element(),
        );

        let mut sort_chips: Vec<AnyElement> = Vec::new();
        for (index, label) in [
            t!("download.relevance"),
            t!("download.downloads"),
            t!("download.followers"),
            t!("download.newest"),
            t!("download.recently_updated"),
        ]
        .into_iter()
        .enumerate()
        {
            sort_chips.push(
                FilterChip::new(("download-sort", index), label)
                    .selected(self.search.sort == index as u8)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        this.search.sort = index as u8;
                        this.search.page = 0;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }

        let query_control = div()
            .flex()
            .flex_col()
            .gap(rem(theme::SP12))
            .w_full()
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(theme::SP8))
                    .flex_wrap()
                    .child(div().flex_1().min_w(px(240.)).child(text_field(
                        "download-search-field",
                        self.inputs.entity("download_search"),
                        t!("download.search_content_ph"),
                    )))
                    .child(
                        MaterialButton::new("download-search-go")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("search"))
                            .disabled(self.search.loading)
                            .child(t!("common.search"))
                            .on_click(cx.listener(move |this, _, _, cx| this.run_search(tab, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(theme::SP8))
                    .flex_wrap()
                    .child(div().w(px(180.)).max_w_full().child(text_field(
                        "download-search-game-version",
                        self.inputs.entity("search_game_version"),
                        t!("worlds.version"),
                    )))
                    .child(div().w(px(190.)).max_w_full().child(text_field(
                        "download-search-category",
                        self.inputs.entity("search_category"),
                        if is_curse {
                            t!("download.category_id")
                        } else {
                            t!("download.category")
                        },
                    ))),
            );
        let mut tiles = vec![
            form_tile(
                "download-search-query-tile",
                t!("download.search_content"),
                Some(if is_curse {
                    t!("download.curseforge_game_version_and_category_id")
                } else {
                    t!("download.modrinth_combines_game_version_category_and")
                }),
                query_control,
            ),
            chips_tile(
                "download-search-source-tile",
                t!("download.source"),
                None,
                source_chips,
            ),
            chips_tile(
                "download-search-sort-tile",
                t!("download.sort"),
                None,
                sort_chips,
            ),
        ];
        if is_curse && self.ui.curse_api_key.is_none() {
            tiles.push(raw_tile(
                "download-curse-no-key-tile",
                ui::warning_box(
                    "download-curse-no-key",
                    t!("diagnostics.curseforge_blocked"),
                ),
            ));
        }
        if is_curse && self.ui.curse_api_key.is_some() {
            tiles.push(text_tile(
                "download-curse-key-tile",
                t!("download.source_curseforge"),
                t!("download.curseforge_api_key_detected"),
            ));
        }
        if let Some(error) = &self.search.error {
            tiles.push(raw_tile(
                "download-search-error-tile",
                ui::error_box("download-search-error", error.clone()),
            ));
        }
        if self.search.loading {
            tiles.push(raw_tile(
                "download-search-loading-tile",
                ui::secondary(if is_curse {
                    t!("download.searching_curseforge").to_string()
                } else {
                    t!("download.loading_results").to_string()
                }),
            ));
        }
        column = column.child(section_tiles(t!("common.search"), tiles));

        let mut result_rows: Vec<ItemRow> = Vec::new();
        if !self.search.loading
            && self.search.hits.is_empty()
            && self.search.curse_hits.is_empty()
            && self.search.error.is_none()
        {
            result_rows.push(
                ItemRow::new("download-search-empty", t!("download.search_hint"))
                    .leading(leading_icon("search", false)),
            );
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
                    .join(&t!("common.list_separator"));
                let meta = t!(
                    "download.download",
                    arg0 = (item.download_count),
                    arg1 = (if categories.is_empty() {
                        t!("download.uncategorized")
                    } else {
                        categories
                    }),
                    arg2 = (if item.date_modified.is_empty() {
                        String::new()
                    } else {
                        t!("common.value_suffix", value = (item.date_modified))
                    })
                );
                result_rows.push(
                    ItemRow::new(
                        ElementId::Name(format!("download-curse-row-{index}").into()),
                        item.name.clone(),
                    )
                    .supporting(item.summary.clone())
                    .meta(meta)
                    .leading(leading_icon("inventory", false))
                    .trailing(
                        MaterialButton::new(("download-curse-open", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t!("download.details"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_curse_project(item_for_click.clone(), project_type, cx);
                            })),
                    ),
                );
            }
        } else {
            for (index, hit) in self.search.hits.clone().into_iter().enumerate() {
                let project_id = hit.project_id.clone();
                let project_type = project_type_for_tab(tab);
                let meta = t!(
                    "download.downloads_followers",
                    arg0 = (if hit.author.is_empty() {
                        t!("download.unknown_author")
                    } else {
                        hit.author.clone()
                    }),
                    arg1 = (hit.downloads),
                    arg2 = (hit.follows),
                    arg3 = (if hit.date_modified.is_empty() {
                        String::new()
                    } else {
                        t!("common.value_suffix", value = (hit.date_modified))
                    })
                );
                result_rows.push(
                    ItemRow::new(
                        ElementId::Name(format!("download-hit-row-{index}").into()),
                        hit.title.clone(),
                    )
                    .supporting(hit.description.clone())
                    .meta(meta)
                    .leading(leading_icon("inventory", false))
                    .trailing(
                        MaterialButton::new(("download-hit-open", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t!("download.details"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_modrinth_project(project_id.clone(), project_type, cx);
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
        let mut result_tiles: Vec<crate::components::SegmentTile> =
            result_rows.into_iter().map(ItemRow::into_tile).collect();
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
            result_tiles.push(raw_tile(
                "download-search-pagination-tile",
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(theme::SP8))
                    .flex_wrap()
                    .w_full()
                    .child(
                        MaterialButton::new("download-page-prev")
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .disabled(self.search.page == 0 || self.search.loading)
                            .child(t!("download.prev_page"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.search.page = this.search.page.saturating_sub(1);
                                this.run_search(tab, cx);
                            })),
                    )
                    .child(ui::secondary(match total_pages {
                        Some(total) => t!(
                            "download.items_total",
                            arg0 = (t!("download.page")),
                            arg1 = (self.search.page + 1),
                            arg2 = (total),
                            arg3 = (self.search.total_hits)
                        ),
                        None => t!(
                            "download.page_number",
                            page = (t!("download.page")),
                            number = (self.search.page + 1)
                        ),
                    }))
                    .child(
                        MaterialButton::new("download-page-next")
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .disabled(!next_enabled || self.search.loading)
                            .child(t!("download.next_page"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.search.page = this.search.page.saturating_add(1);
                                this.run_search(tab, cx);
                            })),
                    ),
            ));
        }
        column = column.child(section_tiles(t!("download.results"), result_tiles));

        let handle = self.scroll_handle("download");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("download", handle, content))
            .into_any_element()
    }

    // ------------------------------------------------------------------
    // Project detail page
    // ------------------------------------------------------------------

    pub fn install_detail_selected(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = self.detail.as_ref() else {
            self.set_status(t!("download.no_installable_items"), true, cx);
            return;
        };
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status(
                t!("download.select_a_target_instance_in_instances"),
                true,
                cx,
            );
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
            self.set_status(
                t!("download.failed_to_create_target_directory", e = (e)),
                true,
                cx,
            );
            return;
        }
        match detail.source {
            ProjectSource::Modrinth => {
                let versions = detail.versions.clone();
                let Some(version) = versions.get(detail.selected_version).cloned() else {
                    self.set_status(t!("download.select_a_version_first"), true, cx);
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
                let title = t!("download.install_2", arg0 = (version.name.clone()));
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
                    self.set_status(t!("download.select_a_file_first"), true, cx);
                    return;
                };
                let Some(api_key) = self.ui.curse_api_key.clone() else {
                    self.set_status(t!("diagnostics.curseforge_blocked"), true, cx);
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
                let title = t!("download.install_curseforge_file", arg0 = (file.file_name));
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
                    t!("download.no_project_details_select_a_project"),
                ))
                .into_any_element();
        };
        let project_title = detail
            .project
            .as_ref()
            .map(|p| p.title.clone())
            .or_else(|| detail.curse_mod.as_ref().map(|m| m.name.clone()))
            .unwrap_or_else(|| t!("download.details").to_string());
        let loading = detail.loading;
        let error = detail.error.clone();
        let section = self.ui.detail_section;
        let project_type = detail.project_type;

        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(rem(theme::SP8))
            .flex_wrap()
            .w_full()
            .child(div().flex().flex_col().gap(rem(4.)).child(ui::styled(
                crate::theme::HEADLINE_SMALL,
                ColorRole::ON_SURFACE,
                project_title.clone(),
            )))
            .child(
                MaterialButton::new("detail-back")
                    .variant(ButtonVariant::Tonal)
                    .icon(crate::app::symbol("arrow_back"))
                    .child(t!("download.back"))
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            );
        let mut tabs = div().flex().items_center().gap(rem(theme::SP8)).flex_wrap();
        tabs = tabs
            .child(
                FilterChip::new("detail-tab-info", t!("download.description"))
                    .selected(section == 0)
                    .on_toggle(cx.listener(|this, _, _, cx| {
                        this.ui.detail_section = 0;
                        cx.notify();
                    })),
            )
            .child(
                FilterChip::new("detail-tab-versions", t!("download.version"))
                    .selected(section == 1)
                    .on_toggle(cx.listener(|this, _, _, cx| {
                        this.ui.detail_section = 1;
                        cx.notify();
                    })),
            );
        column = column.child(section_tiles(
            t!("download.details"),
            vec![
                raw_tile("detail-header-tile", header),
                raw_tile("detail-tabs-tile", tabs),
            ],
        ));
        if loading {
            column = column.child(ui::info_box("detail-loading", t!("common.loading")));
        }
        if let Some(err) = error {
            column = column.child(ui::error_box("detail-error", err));
        }

        if section == 0 {
            let detail = self.detail.as_ref().expect("checked above");
            let mut rows: Vec<ItemRow> = Vec::new();
            let mut extra_tiles: Vec<crate::components::SegmentTile> = Vec::new();
            match detail.source {
                ProjectSource::Modrinth => {
                    if let Some(project) = &detail.project {
                        if !project.description.is_empty() {
                            extra_tiles.push(text_tile(
                                "detail-description-tile",
                                t!("download.description"),
                                project.description.clone(),
                            ));
                        }
                        if !project.body.is_empty() {
                            extra_tiles.push(text_tile(
                                "detail-body-tile",
                                t!("download.details"),
                                ui::strip_markup_to_text(&project.body),
                            ));
                        }
                        rows.push(
                            ItemRow::new("detail-project-id", project.id.clone())
                                .overline(t!("download.project_id")),
                        );
                        rows.push(
                            ItemRow::new("detail-slug", project.slug.clone())
                                .overline(t!("download.slug")),
                        );
                        rows.push(
                            ItemRow::new(
                                "detail-categories",
                                if project.categories.is_empty() {
                                    t!("download.uncategorized")
                                } else {
                                    project.categories.join(&t!("common.list_separator"))
                                },
                            )
                            .overline(t!("download.categories")),
                        );
                        rows.push(
                            ItemRow::new("detail-downloads", ui::format_count(project.downloads))
                                .overline(t!("download.downloads")),
                        );
                        rows.push(
                            ItemRow::new("detail-followers", project.followers.to_string())
                                .overline(t!("download.followers_2")),
                        );
                        rows.push(
                            ItemRow::new(
                                "detail-loaders",
                                if project.loaders.is_empty() {
                                    t!("download.unspecified")
                                } else {
                                    project.loaders.join(&t!("common.list_separator"))
                                },
                            )
                            .overline(t!("download.supported_loaders")),
                        );
                        rows.push(
                            ItemRow::new(
                                "detail-game-versions",
                                if project.game_versions.is_empty() {
                                    t!("download.unspecified")
                                } else {
                                    project.game_versions.join(&t!("common.list_separator"))
                                },
                            )
                            .overline(t!("download.supported_versions")),
                        );
                        if let Some(url) = &project.source_url {
                            let open_url = url.clone();
                            extra_tiles.push(raw_tile(
                                "detail-open-browser-tile",
                                div().flex().justify_end().child(
                                    MaterialButton::new("detail-open-browser")
                                        .variant(ButtonVariant::Tonal)
                                        .button_size(ButtonSize::Small)
                                        .icon(crate::app::symbol("open_in_new"))
                                        .child(t!("download.open_in_browser"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let url = open_url.clone();
                                            this.runtime.send(Command::RunTask {
                                                tag: "open_url".into(),
                                                task: Box::new(move || open_external_url(&url)),
                                            });
                                            this.kick_poll(cx);
                                        })),
                                ),
                            ));
                        }
                    } else {
                        extra_tiles.push(text_tile(
                            "detail-loading-info",
                            t!("download.details"),
                            t!("download.loading_project_information"),
                        ));
                    }
                }
                ProjectSource::CurseForge => {
                    if let Some(project) = &detail.curse_mod {
                        extra_tiles.push(text_tile(
                            "detail-description-tile",
                            t!("download.description"),
                            format!("{}\n{}", project.name, project.summary),
                        ));
                        let categories = project
                            .categories
                            .iter()
                            .map(|c| c.name.clone())
                            .collect::<Vec<_>>()
                            .join(&t!("common.list_separator"));
                        rows.push(
                            ItemRow::new("detail-project-id", project.id.to_string())
                                .overline(t!("download.project_id")),
                        );
                        rows.push(
                            ItemRow::new("detail-slug", project.slug.clone())
                                .overline(t!("download.slug")),
                        );
                        rows.push(
                            ItemRow::new(
                                "detail-categories",
                                if categories.is_empty() {
                                    t!("download.uncategorized")
                                } else {
                                    categories
                                },
                            )
                            .overline(t!("download.categories")),
                        );
                        rows.push(
                            ItemRow::new(
                                "detail-downloads",
                                ui::format_count(project.download_count),
                            )
                            .overline(t!("download.downloads")),
                        );
                        rows.push(
                            ItemRow::new(
                                "detail-modified",
                                ui::format_date_text(&project.date_modified),
                            )
                            .overline(t!("download.modified_time")),
                        );
                        if let Some(link) =
                            project.links.as_ref().filter(|l| !l.website_url.is_empty())
                        {
                            let open_url = link.website_url.clone();
                            extra_tiles.push(raw_tile(
                                "detail-open-browser-tile",
                                div().flex().justify_end().child(
                                    MaterialButton::new("detail-open-browser-curse")
                                        .variant(ButtonVariant::Tonal)
                                        .button_size(ButtonSize::Small)
                                        .icon(crate::app::symbol("open_in_new"))
                                        .child(t!("download.open_in_browser"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let url = open_url.clone();
                                            this.runtime.send(Command::RunTask {
                                                tag: "open_url".into(),
                                                task: Box::new(move || open_external_url(&url)),
                                            });
                                            this.kick_poll(cx);
                                        })),
                                ),
                            ));
                        }
                    } else {
                        extra_tiles.push(text_tile(
                            "detail-loading-info",
                            t!("download.details"),
                            t!("download.loading_project_information"),
                        ));
                    }
                }
            }
            let mut tiles = extra_tiles;
            tiles.extend(rows.into_iter().map(ItemRow::into_tile));
            column = column.child(section_tiles(t!("download.description"), tiles));
        } else {
            let detail = self.detail.as_ref().expect("checked above");
            let gv_filter = self
                .inputs
                .text("detail_game_version", cx)
                .trim()
                .to_string();
            let loader_filter = self.inputs.text("detail_loader", cx).trim().to_lowercase();
            let filter_tile = form_tile(
                "detail-filters-tile",
                t!("download.version"),
                None,
                div()
                    .flex()
                    .items_end()
                    .gap(rem(theme::SP8))
                    .flex_wrap()
                    .child(div().w(px(180.)).max_w_full().child(text_field(
                        "detail-filter-gv",
                        self.inputs.entity("detail_game_version"),
                        t!("worlds.version"),
                    )))
                    .child(div().w(px(180.)).max_w_full().child(text_field(
                        "detail-filter-loader",
                        self.inputs.entity("detail_loader"),
                        t!("manage.loader_kind"),
                    ))),
            );
            let mut rows: Vec<ItemRow> = Vec::new();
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
                        rows.push(
                            ItemRow::new("detail-versions-empty", t!("download.no_versions"))
                                .leading(leading_icon("history", false)),
                        );
                    }
                    let selected_id = detail
                        .versions
                        .get(detail.selected_version)
                        .map(|v| v.id.clone());
                    for (index, version) in filtered.into_iter().enumerate() {
                        let selected = selected_id.as_deref() == Some(version.id.as_str());
                        let id = version.id.clone();
                        let headline = t!(
                            "download.version_line",
                            number = (version.version_number),
                            name = (if version.name.is_empty() {
                                version.id.clone()
                            } else {
                                version.name.clone()
                            })
                        );
                        let meta = t!(
                            "download.version_detail_line",
                            kind = (if version.version_type.is_empty() {
                                t!("download.version")
                            } else {
                                version.version_type.clone()
                            }),
                            versions = (version.game_versions.join(&t!("common.list_separator"))),
                            loaders = (version.loaders.join(&t!("common.list_separator")))
                        );
                        let mut row = ItemRow::new(
                            ElementId::Name(format!("detail-version-row-{index}").into()),
                            headline,
                        )
                        .supporting(meta)
                        .leading(leading_icon("history", selected))
                        .selected(selected);
                        if !version.date_published.is_empty() {
                            row = row.meta(ui::format_date_text(&version.date_published));
                        }
                        row = row.trailing(
                            FilterChip::new(
                                ("detail-version-select", index),
                                if selected {
                                    t!("download.selected")
                                } else {
                                    t!("common.select")
                                },
                            )
                            .selected(selected)
                            .on_toggle(cx.listener(
                                move |this, _, _, cx| {
                                    if let Some(d) = this.detail.as_mut()
                                        && let Some(v) = d.versions.iter().position(|x| x.id == id)
                                    {
                                        d.selected_version = v;
                                    }
                                    cx.notify();
                                },
                            )),
                        );
                        rows.push(row);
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
                        rows.push(
                            ItemRow::new("detail-files-empty", t!("download.no_versions"))
                                .leading(leading_icon("history", false)),
                        );
                    }
                    for (index, file) in files.into_iter().enumerate() {
                        let (file_id, file) = file;
                        let selected = detail.selected_file == file_id;
                        let sha = qelvo_core::curseforge::sha1_hash(&file)
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| t!("download.no_sha_1_download_will_be"));
                        let meta = t!(
                            "download.file_detail_line",
                            file = (file.file_name),
                            size = (ui::format_bytes(file.file_length)),
                            date = (if file.file_date.is_empty() {
                                t!("download.unknown_date")
                            } else {
                                file.file_date.clone()
                            })
                        );
                        let sha_line = t!(
                            "download.sha_line",
                            kind = (match file.release_type {
                                1 => t!("download.filter_release"),
                                2 => t!("download.beta"),
                                3 => t!("download.filter_alpha"),
                                _ => t!("download.unknown_type"),
                            }),
                            sha = (sha)
                        );
                        rows.push(
                            ItemRow::new(
                                ElementId::Name(format!("detail-file-row-{index}").into()),
                                file.display_name.clone(),
                            )
                            .supporting(meta)
                            .meta(sha_line)
                            .leading(leading_icon("history", selected))
                            .selected(selected)
                            .trailing(
                                FilterChip::new(
                                    ("detail-file-select", index),
                                    if selected {
                                        t!("download.selected")
                                    } else {
                                        t!("common.select")
                                    },
                                )
                                .selected(selected)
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
            let mut tiles = vec![filter_tile];
            tiles.extend(rows.into_iter().map(ItemRow::into_tile));
            tiles.push(raw_tile(
                "detail-install-tile",
                div()
                    .flex()
                    .items_center()
                    .gap(rem(theme::SP8))
                    .flex_wrap()
                    .child(
                        MaterialButton::new("detail-install-button")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("download"))
                            .disabled(loading)
                            .child(t!("download.install_selected"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.install_detail_selected(window, cx);
                            })),
                    )
                    .child(ui::secondary(t!(
                        "download.target_type",
                        arg0 = (self
                            .selected_instance()
                            .map(|i| i.name.clone())
                            .unwrap_or_else(|| t!("download.no_instance_selected"))),
                        arg1 = (project_type.label())
                    ))),
            ));
            column = column.child(section_tiles(t!("download.version"), tiles));
        }

        let handle = self.scroll_handle("download_detail");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("download_detail", handle, content))
            .into_any_element()
    }
}
