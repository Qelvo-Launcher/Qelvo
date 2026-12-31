//! Multiplayer (playit / Terracotta) is intentionally blocked until the
//! owner confirms the third-party program's source, license and risk. This
//! page only explains the situation; it never downloads or executes
//! third-party software.

use crate::app::AppView;
use crate::components::{ItemRow, leading_icon, section_rows};
use crate::pages::scroll_page;
use crate::t;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;

impl AppView {
    pub fn render_multiplayer(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = vec![
            ItemRow::new(
                "multiplayer-source",
                t!("multiplayer.1_source_the_exact_third_party"),
            )
            .leading(leading_icon("public", false)),
            ItemRow::new(
                "multiplayer-license",
                t!("multiplayer.2_license_whether_redistribution_is_permitted"),
            )
            .leading(leading_icon("info", false)),
            ItemRow::new(
                "multiplayer-risks",
                t!("multiplayer.3_risks_the_tunnel_relies_on"),
            )
            .leading(leading_icon("warning", false)),
            ItemRow::new(
                "multiplayer-security",
                t!("multiplayer.4_security_requirements_if_enabled_later"),
            )
            .leading(leading_icon("lock", false)),
        ];
        let column = div()
            .flex()
            .flex_col()
            .gap(rem(16.))
            .w_full()
            .child(ui::warning_box(
                "multiplayer-blocked",
                t!("diagnostics.terracotta_blocked"),
            ))
            .child(section_rows(
                t!("multiplayer.items_requiring_project_owner_confirmation"),
                rows,
            ))
            .child(ui::secondary(t!(
                "multiplayer.until_an_explicit_decision_is_made"
            )))
            .child(
                MaterialButton::new("multiplayer-back")
                    .variant(ButtonVariant::Tonal)
                    .icon(crate::app::symbol("arrow_back"))
                    .child(t!("common.back"))
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            );
        let handle = self.scroll_handle("multiplayer");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("multiplayer", handle, content))
            .into_any_element()
    }
}
