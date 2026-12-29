//! Multiplayer (playit / "陶瓦") is intentionally blocked until the owner
//! confirms the third-party program's source, license and risk. This page only
//! explains the situation; it never downloads or executes third-party software.

use crate::app::AppView;
use crate::i18n as t;
use crate::pages::scroll_page;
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
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::MULTIPLAYER_TITLE,
            Some(t::MULTIPLAYER_DESC),
        ));
        column = column.child(ui::warning_box(
            "multiplayer-blocked",
            t::TERRACOTTA_BLOCKED,
        ));
        column = column.child(
            ui::card("multiplayer-decision")
                .p(rem(16.))
                .flex()
                .flex_col()
                .gap(rem(8.))
                .child(ui::section_title("需要项目所有者确认的事项"))
                .child(ui::label("1. 来源：第三方联机程序的具体项目、版本与官方发布渠道。"))
                .child(ui::label("2. 许可证：是否允许再分发、是否与 MIT 许可兼容、是否需要附带许可证文本。"))
                .child(ui::label("3. 风险：隧道依赖第三方服务器，可能暴露本机网络端口；需要明确告知用户并默认关闭。"))
                .child(ui::label("4. 安全要求：若将来启用，必须固定 HTTPS 官方下载、校验哈希、展示明文同意，且绝不静默安装或运行。"))
                .child(ui::secondary("在获得明确答复之前，本启动器不会下载、捆绑或执行任何陶瓦相关程序。"))
                .child(
                    MaterialButton::new("multiplayer-back")
                        .variant(ButtonVariant::Tonal)
                        .icon(crate::app::symbol("arrow_back"))
                        .child(t::BACK)
                        .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                ),
        );
        let handle = self.scroll_handle("multiplayer");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("multiplayer", handle, content))
            .into_any_element()
    }
}
