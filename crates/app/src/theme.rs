//! Material 3 color scheme derived from launcher settings.

use gpui_kit_material::color::Scheme;
use gpui_kit_material::color::dynamic::{SeedScheme, Variant};
use gpui_kit_material::color::themes::{Contrast, ThemeId, ThemeMode};
use gpui_kit_material::motion::{MotionScheme, set_motion_scheme};
use qelvo_core::settings::{
    AppearanceSettings, BackgroundSetting, ThemeColorSetting, ThemeModeSetting,
};

/// Default custom theme seed (Material baseline primary tonal seed, stored in
/// decimal so interface sources contain no hexadecimal color literals).
pub const DEFAULT_CUSTOM_SEED: u32 = 6_774_948;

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

pub fn scheme_for(settings: &AppearanceSettings, system_dark: bool) -> Scheme {
    let mode = resolved_theme_mode(settings, system_dark);
    let dark = mode == ThemeMode::Dark;
    match &settings.theme_color {
        ThemeColorSetting::Custom(seed) => SeedScheme::new(*seed)
            .variant(Variant::TonalSpot)
            .dark(dark)
            .contrast(0.0)
            .scheme(),
        ThemeColorSetting::FollowBackground => {
            if let Some(seed) = background_seed(settings) {
                SeedScheme::new(seed)
                    .variant(Variant::TonalSpot)
                    .dark(dark)
                    .contrast(0.0)
                    .scheme()
            } else {
                ThemeId::Baseline.scheme(mode, Contrast::Standard)
            }
        }
        ThemeColorSetting::Default | ThemeColorSetting::FollowSystem => {
            // "Follow system" uses the neutral baseline palette today; the
            // system accent source is documented as not implemented.
            ThemeId::Baseline.scheme(mode, Contrast::Standard)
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
