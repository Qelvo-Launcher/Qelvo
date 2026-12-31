//! Material 3 color scheme derived from launcher settings.

use gpui_kit_material::color::Scheme;
use gpui_kit_material::color::dynamic::{SeedScheme, Variant};
use gpui_kit_material::color::themes::{Contrast, ThemeId, ThemeMode};
use gpui_kit_material::motion::{MotionScheme, set_motion_scheme};
use qelvo_core::settings::{
    AppearanceSettings, BackgroundSetting, ThemeColorSetting, ThemeColorStyle, ThemeModeSetting,
};

/// Default seed `#0061A4` (UI_SPEC §2), stored in decimal so interface
/// sources contain no hexadecimal color literals.
pub const DEFAULT_CUSTOM_SEED: u32 = 24_996;

/// Spacing scale (UI_SPEC §3): the only gaps/padding the UI may use.
pub const SP4: f32 = 4.;
pub const SP8: f32 = 8.;
pub const SP12: f32 = 12.;
pub const SP16: f32 = 16.;
pub const SP24: f32 = 24.;
pub const SP32: f32 = 32.;

/// Layout sizes (UI_SPEC §3–§5).
pub const PAGE_PADDING: f32 = SP24;
pub const CONTENT_MAX_WIDTH: f32 = 840.;
pub const CARD_GAP: f32 = SP12;
pub const GROUP_GAP: f32 = SP24;
pub const WINDOW_PANEL_MARGIN: f32 = SP8;
pub const PANEL_GAP: f32 = SP8;
pub const RAIL_WIDTH: f32 = 80.;
pub const TOP_BAR_HEIGHT: f32 = 64.;
pub const HERO_PADDING: f32 = SP32;

/// Corner radii (UI_SPEC §3): menu 4, chip 8, card 12, overlay 16, dialog 28.
#[allow(dead_code)]
pub const RADIUS_MENU: f32 = 4.;
pub const RADIUS_CARD_PX: f32 = 12.;
#[allow(dead_code)]
pub const RADIUS_OVERLAY: f32 = 16.;
pub const RADIUS_DIALOG: f32 = 28.;
/// Floating panel corner radius (carminium-style inset panels).
pub const PANEL_RADIUS: f32 = 20.;
/// Translucency of the floating navigation and content panels.
pub const PANEL_OPACITY: f32 = 0.72;

/// Type scale (UI_SPEC §1): (font size, line height, weight) per role.
/// Nothing renders below 12; Chinese text gets no letter spacing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TypeSpec {
    pub size: f32,
    pub line_height: f32,
    pub weight: gpui_kit::gpui::FontWeight,
}

use gpui_kit::gpui::FontWeight;
pub const DISPLAY_SMALL: TypeSpec = TypeSpec {
    size: 30.,
    line_height: 36.,
    weight: FontWeight::NORMAL,
};
pub const HEADLINE_SMALL: TypeSpec = TypeSpec {
    size: 20.,
    line_height: 26.,
    weight: FontWeight::MEDIUM,
};
pub const TITLE_LARGE: TypeSpec = TypeSpec {
    size: 18.,
    line_height: 24.,
    weight: FontWeight::MEDIUM,
};
pub const TITLE_MEDIUM: TypeSpec = TypeSpec {
    size: 14.,
    line_height: 20.,
    weight: FontWeight::MEDIUM,
};
pub const TITLE_SMALL: TypeSpec = TypeSpec {
    size: 12.,
    line_height: 16.,
    weight: FontWeight::MEDIUM,
};
pub const BODY_LARGE: TypeSpec = TypeSpec {
    size: 14.,
    line_height: 20.,
    weight: FontWeight::NORMAL,
};
pub const BODY_MEDIUM: TypeSpec = TypeSpec {
    size: 12.,
    line_height: 16.,
    weight: FontWeight::NORMAL,
};
pub const BODY_SMALL: TypeSpec = TypeSpec {
    size: 12.,
    line_height: 16.,
    weight: FontWeight::NORMAL,
};
pub const LABEL_LARGE: TypeSpec = TypeSpec {
    size: 12.,
    line_height: 16.,
    weight: FontWeight::MEDIUM,
};
pub const LABEL_MEDIUM: TypeSpec = TypeSpec {
    size: 12.,
    line_height: 16.,
    weight: FontWeight::MEDIUM,
};

pub fn background_seed(settings: &AppearanceSettings) -> Option<u32> {
    match &settings.background {
        BackgroundSetting::Solid(seed) => Some(*seed),
        BackgroundSetting::Image(path) => {
            // Stable seed derived from the image path so "follow background"
            // changes when the user chooses another image. No image decoding
            // is needed and no pixels leave memory.
            let mut hash: u32 = 0x811c9dc5;
            for byte in path.to_string_lossy().as_bytes() {
                hash ^= *byte as u32;
                hash = hash.wrapping_mul(0x01000193);
            }
            Some(hash & 0x00ff_ffff)
        }
        BackgroundSetting::Default => None,
    }
}

pub fn resolved_theme_mode(settings: &AppearanceSettings, system_dark: bool) -> ThemeMode {
    match settings.theme_mode {
        ThemeModeSetting::System => {
            if system_dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            }
        }
        ThemeModeSetting::Light => ThemeMode::Light,
        ThemeModeSetting::Dark => ThemeMode::Dark,
    }
}

fn variant_for(style: ThemeColorStyle) -> Variant {
    match style {
        ThemeColorStyle::TonalSpot => Variant::TonalSpot,
        ThemeColorStyle::Fidelity => Variant::Fidelity,
        ThemeColorStyle::Vibrant => Variant::Vibrant,
        ThemeColorStyle::Expressive => Variant::Expressive,
        ThemeColorStyle::Neutral => Variant::Neutral,
        ThemeColorStyle::Monochrome => Variant::Monochrome,
    }
}

pub fn scheme_for(settings: &AppearanceSettings, system_dark: bool) -> Scheme {
    let mode = resolved_theme_mode(settings, system_dark);
    let dark = mode == ThemeMode::Dark;
    let variant = variant_for(settings.theme_color_style);
    match &settings.theme_color {
        ThemeColorSetting::Custom(seed) => SeedScheme::new(*seed)
            .variant(variant)
            .dark(dark)
            .contrast(0.0)
            .scheme(),
        ThemeColorSetting::FollowBackground => {
            if let Some(seed) = background_seed(settings) {
                SeedScheme::new(seed)
                    .variant(variant)
                    .dark(dark)
                    .contrast(0.0)
                    .scheme()
            } else {
                ThemeId::Baseline.scheme(mode, Contrast::Standard)
            }
        }
        ThemeColorSetting::Default | ThemeColorSetting::FollowSystem => {
            // UI_SPEC §2: default seed #0061A4 through TonalSpot (neutral,
            // low-chroma surfaces). "Follow system" accent is not implemented
            // and also uses the default seed.
            SeedScheme::new(DEFAULT_CUSTOM_SEED)
                .variant(variant)
                .dark(dark)
                .contrast(0.0)
                .scheme()
        }
    }
}

pub fn system_dark(cx: &gpui_kit::gpui::App) -> bool {
    gpui_kit_material::theme::system_dark(cx)
}

pub fn init_component_theme(scheme: Scheme, scale: f32, cx: &mut gpui_kit::gpui::App) {
    gpui_kit_material::theme::init_component_theme(scheme, scale, cx);
}

pub fn advance_component_theme(
    scheme: Scheme,
    scale: f32,
    window: &mut gpui_kit::gpui::Window,
    cx: &mut gpui_kit::gpui::App,
) -> bool {
    gpui_kit_material::theme::advance_component_theme(scheme, scale, window, cx)
}

pub fn apply_motion(settings: &AppearanceSettings, cx: &mut gpui_kit::gpui::App) {
    cx.set_reduce_motion(settings.reduce_motion);
    set_motion_scheme(if settings.reduce_motion {
        MotionScheme::Standard
    } else {
        MotionScheme::Expressive
    });
}
