//! Shared layout helpers built on gpui-kit-material tokens and components.
//! All sizes come from `crate::theme` (UI_SPEC §1–§3); no page-local sizes.

use crate::t;
use crate::theme::*;
use gpui_kit::gpui::{prelude::*, *};
use gpui_kit_material::prelude::*;

/// A text element styled by a theme type role.
pub fn styled(role: TypeSpec, color_role: ColorRole, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(rem(role.size))
        .line_height(rem(role.line_height))
        .font_weight(role.weight)
        .text_color(color(color_role))
        .child(text.into())
}

pub fn label(text: impl Into<SharedString>) -> Div {
    styled(BODY_LARGE, ColorRole::ON_SURFACE, text)
}

pub fn secondary(text: impl Into<SharedString>) -> Div {
    styled(BODY_SMALL, ColorRole::ON_SURFACE_VARIANT, text)
}

pub fn error_box(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Div {
    notice_banner(id, NoticeKind::Danger, message)
}

pub fn success_box(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Div {
    notice_banner(id, NoticeKind::Info, message)
}

pub fn info_box(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Div {
    notice_banner(id, NoticeKind::Info, message)
}

pub fn warning_box(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Div {
    notice_banner(id, NoticeKind::Warning, message)
}

/// One banner per page at most (UI_SPEC §4); callers keep that discipline.
pub fn banner(id: impl Into<ElementId>, kind: NoticeKind, message: impl Into<SharedString>) -> Div {
    notice_banner(id, kind, message)
}

pub fn empty_state(_id: impl Into<ElementId>, text: impl Into<SharedString>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(rem(SP8))
        .p(rem(SP32))
        .w_full()
        .rounded(px(RADIUS_CARD_PX))
        .bg(color(ColorRole::SURFACE_CONTAINER_LOW))
        .child(
            gpui_kit_material::icons::Icon::from(crate::app::symbol("inbox"))
                .size(px(48.))
                .color(color(ColorRole::ON_SURFACE_VARIANT)),
        )
        .child(styled(
            BODY_MEDIUM,
            ColorRole::ON_SURFACE_VARIANT,
            text.into(),
        ))
        .into_any_element()
}

pub fn divider() -> Div {
    div()
        .w_full()
        .h(px(1.))
        .bg(color(ColorRole::OUTLINE_VARIANT))
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} {}", b / GB, t!("ui.unit_gb"))
    } else if b >= MB {
        format!("{:.1} {}", b / MB, t!("ui.unit_mb"))
    } else if b >= KB {
        format!("{:.1} {}", b / KB, t!("ui.unit_kb"))
    } else {
        format!("{bytes} {}", t!("ui.unit_b"))
    }
}

/// `271427062` -> `270M` / localized equivalent (UI_SPEC §0 P2-20), `15000` -> `15K`.
pub fn format_count(count: u64) -> String {
    const WAN: u64 = 10_000;
    const YI: u64 = 100_000_000;
    if count >= YI {
        trim_one_decimal(count as f64 / YI as f64, &t!("ui.100m"))
    } else if count >= WAN {
        trim_one_decimal(count as f64 / WAN as f64, &t!("ui.10k"))
    } else {
        count.to_string()
    }
}

fn trim_one_decimal(value: f64, unit: &str) -> String {
    let text = format!("{value:.1}");
    let text = text.strip_suffix(".0").unwrap_or(&text);
    format!("{text} {unit}")
}

/// Days since epoch -> (year, month, day), Howard Hinnant's algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { y + 1 } else { y }, month, day)
}

/// Epoch millis -> `2026-12-17` (never an ISO timestamp, UI_SPEC §0 P2-20).
pub fn format_date_millis(millis: i64) -> String {
    let days = millis.div_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Localized relative day ("3 days ago", "yesterday", "today"), falling back to a plain date after 30 days.
pub fn format_relative_millis(millis: i64, now_millis: i64) -> String {
    let days = (now_millis - millis).div_euclid(86_400_000);
    match days {
        i64::MIN..=0 => t!("ui.today").to_string(),
        1 => t!("ui.yesterday").to_string(),
        2..=30 => t!("ui.days_ago", days = (days)),
        _ => format_date_millis(millis),
    }
}

/// Shorten an ISO timestamp to its date part for display.
pub fn format_date_text(text: &str) -> String {
    match text.split('T').next() {
        Some(date) if date.len() == 10 && date.chars().nth(4) == Some('-') => date.to_string(),
        _ => text.to_string(),
    }
}

/// Strip Markdown/HTML markup down to plain text (UI_SPEC §0 P0-8): the UI
/// never shows markup source. Links keep their text; images keep alt text.
pub fn strip_markup_to_text(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let bytes: Vec<char> = source.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        // HTML comment.
        if c == '<' && bytes.get(i + 1) == Some(&'!') && bytes.get(i + 2) == Some(&'-') {
            i += 2;
            while i + 2 < bytes.len()
                && !(bytes[i] == '-' && bytes[i + 1] == '-' && bytes[i + 2] == '>')
            {
                i += 1;
            }
            i = (i + 3).min(bytes.len());
            continue;
        }
        // HTML tag.
        if c == '<' {
            let mut j = i + 1;
            let mut quote: Option<char> = None;
            while j < bytes.len() {
                let ch = bytes[j];
                match quote {
                    Some(q) if ch == q => quote = None,
                    Some(_) => {}
                    None if ch == '"' || ch == '\'' => quote = Some(ch),
                    None if ch == '>' => break,
                    None => {}
                }
                j += 1;
            }
            if j < bytes.len() {
                out.push(' ');
                i = j + 1;
                continue;
            }
        }
        // Markdown image: keep alt text.
        if c == '!'
            && bytes.get(i + 1) == Some(&'[')
            && let Some((alt, next)) = parse_link(&bytes, i + 1)
        {
            if !alt.trim().is_empty() {
                out.push_str(&alt);
                out.push(' ');
            }
            i = next;
            continue;
        }
        // Markdown link: keep link text.
        if c == '['
            && let Some((text, next)) = parse_link(&bytes, i)
        {
            out.push_str(&text);
            i = next;
            continue;
        }
        out.push(c);
        i += 1;
    }
    let decoded = decode_entities(&out);
    let mut lines: Vec<String> = Vec::new();
    for raw in decoded.lines() {
        let mut line = raw.trim().to_string();
        for marker in ["**", "__", "~~"] {
            line = line.replace(marker, "");
        }
        while let Some(stripped) = line.strip_prefix('#') {
            line = stripped.trim_start().to_string();
        }
        if let Some(stripped) = line.strip_prefix("> ") {
            line = stripped.to_string();
        }
        if line == "---" || line == "***" {
            line.clear();
        }
        line = line.replace('`', "");
        line = line.replace("**", "").replace("__", "");
        lines.push(line);
    }
    let mut cleaned = String::new();
    let mut blank = false;
    for line in lines {
        if line.is_empty() {
            if !cleaned.is_empty() && !blank {
                cleaned.push('\n');
            }
            blank = true;
        } else {
            if !cleaned.is_empty() && !cleaned.ends_with('\n') {
                cleaned.push('\n');
            }
            cleaned.push_str(&line);
            cleaned.push('\n');
            blank = false;
        }
    }
    cleaned.trim().to_string()
}

/// Parse `[text](url)` starting at `open` (the `[`); returns text and the
/// index just past `)`.
fn parse_link(bytes: &[char], open: usize) -> Option<(String, usize)> {
    let mut depth = 0usize;
    let mut j = open;
    while j < bytes.len() {
        match bytes[j] {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        j += 1;
    }
    if j >= bytes.len() || bytes.get(j + 1) != Some(&'(') {
        return None;
    }
    let text: String = bytes[open + 1..j].iter().collect();
    let mut k = j + 2;
    let mut parens = 1usize;
    while k < bytes.len() && parens > 0 {
        match bytes[k] {
            '(' => parens += 1,
            ')' => parens -= 1,
            _ => {}
        }
        if parens > 0 {
            k += 1;
        }
    }
    if parens != 0 {
        return None;
    }
    Some((text, k + 1))
}

fn decode_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}
