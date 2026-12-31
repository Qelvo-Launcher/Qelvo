//! Page modules: one module per top-level page, plus shared layout helpers.

mod accounts;
mod download;
mod gallery;
mod home;
mod instances;
pub(crate) mod manage;
mod manage_content;
mod multiplayer;
mod overlays;
mod settings;
mod settings_game;
mod tasks;
mod worlds;

use crate::app::AppView;
use crate::t;
use crate::theme::*;
use crate::ui;
use gpui_base::input::InputState;
use gpui_kit::component::input::Input;
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;

/// A vertically scrolling page body with a stable scroll handle so navigation
/// back to the page restores the previous position.
pub fn scroll_page(id: &'static str, handle: ScrollHandle, child: impl IntoElement) -> AnyElement {
    div()
        .id(id)
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&handle)
        .child(child)
        .into_any_element()
}

/// Standard padded page column, capped at a comfortable reading width.
pub fn page_column(
    cx: &mut Context<AppView>,
    full_width: bool,
    child: impl IntoElement,
) -> AnyElement {
    let inner = div()
        .flex()
        .flex_col()
        .gap(rem(CARD_GAP))
        .w_full()
        .when(!full_width, |d| d.max_w(px(CONTENT_MAX_WIDTH)))
        .child(child);
    let outer = div()
        .w_full()
        .min_h_full()
        .flex()
        .justify_center()
        .p(rem(PAGE_PADDING))
        .child(inner);
    let _ = cx;
    outer.into_any_element()
}

/// Compact Material 3 Expressive text field: a tonal, rounded field whose
/// height (36dp) is sized to the body type scale instead of the 48dp/56dp
/// Material defaults. The label acts as an inline placeholder when empty.
#[derive(gpui_kit::gpui::IntoElement)]
pub struct CompactTextField {
    id: ElementId,
    state: Entity<InputState>,
    label: SharedString,
}

impl RenderOnce for CompactTextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let empty = self.state.read(cx).value().is_empty();
        let focus = self.state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let border = if focused {
            color(ColorRole::PRIMARY)
        } else {
            color(ColorRole::OUTLINE_VARIANT)
        };
        let bg = if focused {
            ColorRole::SURFACE_CONTAINER_HIGH
        } else {
            ColorRole::SURFACE_CONTAINER_LOW
        };
        let label = self.label.clone();
        div()
            .id(self.id)
            .relative()
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .h(px(36.))
            .px(px(12.))
            .rounded(px(12.))
            .bg(color(bg))
            .border_2()
            .border_color(border)
            .cursor_text()
            .hover(|d| d.bg(color(ColorRole::SURFACE_CONTAINER_HIGH)))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                focus.focus(window, cx);
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .w_full()
                    .min_w_0()
                    .h(px(20.))
                    .when(empty, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .right_0()
                                .h(px(20.))
                                .flex()
                                .items_center()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(ui::styled(
                                    BODY_LARGE,
                                    ColorRole::ON_SURFACE_VARIANT,
                                    label,
                                )),
                        )
                    })
                    .child(
                        div().relative().w_full().min_w_0().child(
                            Input::new(&self.state)
                                .appearance(false)
                                .with_size(Size::XSmall)
                                .p_0()
                                .w_full()
                                .h(px(20.))
                                .text_size(rem(BODY_LARGE.size))
                                .line_height(rem(BODY_LARGE.line_height))
                                .text_color(color(ColorRole::ON_SURFACE)),
                        ),
                    ),
            )
    }
}

pub fn text_field(
    id: &'static str,
    state: &Entity<InputState>,
    label: impl Into<SharedString>,
) -> CompactTextField {
    CompactTextField {
        id: ElementId::Name(id.into()),
        state: state.clone(),
        label: label.into(),
    }
}

/// What kind of system path picker to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowseKind {
    File,
    Folder,
    Save,
}

/// A file/folder/save picker request that can be built on the UI thread and
/// executed on a background thread without blocking the GPUI render loop.
#[derive(Clone)]
pub struct BrowseRequest {
    kind: BrowseKind,
    title: String,
    filters: Vec<(String, Vec<String>)>,
    start_dir: Option<std::path::PathBuf>,
    file_name: Option<String>,
}

impl BrowseRequest {
    fn new(kind: BrowseKind, title: impl Into<String>) -> Self {
        Self {
            kind,
            title: title.into(),
            filters: Vec::new(),
            start_dir: None,
            file_name: None,
        }
    }

    pub fn file() -> Self {
        Self::new(BrowseKind::File, t!("common.browse_file_title"))
    }

    pub fn folder() -> Self {
        Self::new(BrowseKind::Folder, t!("common.browse_folder_title"))
    }

    pub fn save() -> Self {
        Self::new(BrowseKind::Save, t!("common.browse_save_title"))
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn filter(mut self, name: impl Into<String>, extensions: &[&str]) -> Self {
        self.filters.push((
            name.into(),
            extensions.iter().map(|ext| (*ext).to_string()).collect(),
        ));
        self
    }

    pub fn with_current(mut self, current: &str) -> Self {
        let current = current.trim();
        if current.is_empty() {
            return self;
        }
        let path = std::path::Path::new(current);
        if path.is_dir() {
            self.start_dir = Some(path.to_path_buf());
        } else {
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty() && parent.is_dir())
            {
                self.start_dir = Some(parent.to_path_buf());
            }
            if let Some(name) = path.file_name() {
                self.file_name = Some(name.to_string_lossy().into_owned());
            }
        }
        self
    }

    pub fn pick(self) -> Option<std::path::PathBuf> {
        let mut dialog = rfd::FileDialog::new();
        if !self.title.is_empty() {
            dialog = dialog.set_title(self.title);
        }
        if let Some(dir) = self.start_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(name) = self.file_name {
            dialog = dialog.set_file_name(name);
        }
        for (name, extensions) in self.filters {
            dialog = dialog.add_filter(name, &extensions);
        }
        match self.kind {
            BrowseKind::File => dialog.pick_file(),
            BrowseKind::Folder => dialog.pick_folder(),
            BrowseKind::Save => dialog.save_file(),
        }
    }
}

/// The standard "Browse..." button placed beside a path field.
pub fn browse_button(
    id: impl Into<ElementId>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> MaterialButton {
    MaterialButton::new(id)
        .variant(ButtonVariant::Tonal)
        .button_size(ButtonSize::Small)
        .icon(crate::app::symbol("folder_open"))
        .child(t!("common.browse"))
        .on_click(on_click)
}

/// A "Browse..." button bound to one of the registered path inputs.
pub fn browse_button_for(
    id: impl Into<ElementId>,
    key: &'static str,
    request: BrowseRequest,
    cx: &mut Context<AppView>,
) -> MaterialButton {
    browse_button(
        id,
        cx.listener(move |this, _, window, cx| {
            this.browse_input(key, request.clone(), window, cx);
        }),
    )
}

impl AppView {
    /// Open a system picker off the UI thread and write the chosen path back
    /// into one of the registered text inputs.
    pub fn browse_input(
        &mut self,
        key: &'static str,
        request: BrowseRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.inputs.text(key, cx);
        let request = request.with_current(&current);
        let task = cx.background_spawn(async move { request.pick() });
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = task.await else {
                return;
            };
            let value = path.to_string_lossy().into_owned();
            let _ = this.update_in(cx, |this, window, cx| {
                this.inputs.set(key, value, window, cx);
                this.on_settings_input_committed(key, window, cx);
                cx.notify();
            });
        })
        .detach();
    }
}
