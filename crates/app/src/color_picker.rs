//! HSV color helpers and painting for the color picker dialog.

use gpui_kit::gpui::*;

/// Preset seeds offered in the color picker. The first entry matches
/// [`crate::theme::DEFAULT_CUSTOM_SEED`].
pub const PRESET_COLORS: &[u32] = &[
    0x0061A4, 0x5C6BC0, 0x283593, 0x43A047, 0x00897B, 0xE67E22, 0xF4511E, 0xB71C1C, 0x9C27B0,
    0xD81B60, 0x795548, 0x607D8B,
];

/// Convert a `0xRRGGBB` seed into hue, saturation and value in `0..=1`.
pub fn rgb_to_hsv(seed: u32) -> (f32, f32, f32) {
    let r = ((seed >> 16) & 0xff) as f32 / 255.0;
    let g = ((seed >> 8) & 0xff) as f32 / 255.0;
    let b = (seed & 0xff) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta <= f32::EPSILON {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / delta + 2.0) / 6.0
    } else {
        ((r - g) / delta + 4.0) / 6.0
    };
    let s = if max <= f32::EPSILON {
        0.0
    } else {
        delta / max
    };
    (h.clamp(0.0, 1.0), s.clamp(0.0, 1.0), max.clamp(0.0, 1.0))
}

/// Convert hue, saturation and value in `0..=1` into RGB components in `0..=1`.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let h = if h.is_finite() {
        h.rem_euclid(1.0)
    } else {
        0.0
    };
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let hp = h * 6.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (hp.floor() as i32).rem_euclid(6) {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

/// Convert hue, saturation and value into a `0xRRGGBB` seed.
pub fn hsv_to_seed(h: f32, s: f32, v: f32) -> u32 {
    let (r, g, b) = hsv_to_rgb(h, s, v);
    let channel = |x: f32| ((x.clamp(0.0, 1.0) * 255.0).round() as u32) & 0xff;
    (channel(r) << 16) | (channel(g) << 8) | channel(b)
}

pub fn format_hex(seed: u32) -> String {
    format!("#{:06X}", seed & 0x00ff_ffff)
}

pub fn hue_color(h: f32) -> Hsla {
    let h = if h.is_finite() {
        h.rem_euclid(1.0)
    } else {
        0.0
    };
    hsla(h, 1.0, 0.5, 1.0)
}

fn paint_rounded_quad(
    bounds: Bounds<Pixels>,
    corners: impl Into<Corners<Pixels>>,
    background: impl Into<Background>,
    window: &mut Window,
) {
    window.paint_quad(quad(
        bounds,
        corners,
        background,
        Edges::default(),
        transparent_black(),
        BorderStyle::Solid,
    ));
}

/// Paint the saturation (horizontal) / value (vertical) picker surface.
pub fn paint_sv_square(bounds: Bounds<Pixels>, hue: f32, window: &mut Window) {
    let corners = px(14.);
    paint_rounded_quad(bounds, corners, hue_color(hue), window);
    let white_to_clear = linear_gradient(
        90.0,
        linear_color_stop(hsla(0.0, 0.0, 1.0, 1.0), 0.0),
        linear_color_stop(hsla(0.0, 0.0, 1.0, 0.0), 1.0),
    );
    paint_rounded_quad(bounds, corners, white_to_clear, window);
    let clear_to_black = linear_gradient(
        180.0,
        linear_color_stop(hsla(0.0, 0.0, 0.0, 0.0), 0.0),
        linear_color_stop(hsla(0.0, 0.0, 0.0, 1.0), 1.0),
    );
    paint_rounded_quad(bounds, corners, clear_to_black, window);
}

/// Paint the horizontal hue bar as six smooth two-stop gradient segments with
/// rounded outer ends.
pub fn paint_hue_bar(bounds: Bounds<Pixels>, window: &mut Window) {
    const SEGMENTS: usize = 6;
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let radius = px(height / 2.0);
    let total = bounds.origin.x + bounds.size.width;
    let mut x = bounds.origin.x;
    for index in 0..SEGMENTS {
        let next = if index + 1 == SEGMENTS {
            total
        } else {
            bounds.origin.x + px(width * (index + 1) as f32 / SEGMENTS as f32)
        };
        let segment = Bounds::new(
            point(x, bounds.origin.y),
            size(next - x, bounds.size.height),
        );
        let first = index == 0;
        let last = index + 1 == SEGMENTS;
        let corners = Corners {
            top_left: if first { radius } else { px(0.) },
            bottom_left: if first { radius } else { px(0.) },
            top_right: if last { radius } else { px(0.) },
            bottom_right: if last { radius } else { px(0.) },
        };
        let from = hue_color(index as f32 / SEGMENTS as f32);
        let to = hue_color((index + 1) as f32 / SEGMENTS as f32);
        paint_rounded_quad(
            segment,
            corners,
            linear_gradient(
                90.0,
                linear_color_stop(from, 0.0),
                linear_color_stop(to, 1.0),
            ),
            window,
        );
        x = next;
    }
}

fn paint_dot(center: Point<Pixels>, diameter: f32, color: Hsla, window: &mut Window) {
    let bounds = Bounds::new(
        point(center.x - px(diameter / 2.0), center.y - px(diameter / 2.0)),
        size(px(diameter), px(diameter)),
    );
    paint_rounded_quad(bounds, px(diameter / 2.0), color, window);
}

/// Paint the selection handle on the saturation/value square.
pub fn paint_sv_handle(bounds: Bounds<Pixels>, s: f32, v: f32, seed: u32, window: &mut Window) {
    let center = point(
        bounds.origin.x + px(f32::from(bounds.size.width) * s.clamp(0.0, 1.0)),
        bounds.origin.y + px(f32::from(bounds.size.height) * (1.0 - v.clamp(0.0, 1.0))),
    );
    paint_dot(center, 26.0, hsla(0.0, 0.0, 0.0, 0.28), window);
    paint_dot(center, 22.0, hsla(0.0, 0.0, 1.0, 1.0), window);
    paint_dot(center, 14.0, Hsla::from(rgb(seed & 0x00ff_ffff)), window);
}

/// Paint the selection handle on the hue bar.
pub fn paint_hue_handle(bounds: Bounds<Pixels>, h: f32, window: &mut Window) {
    let center = point(
        bounds.origin.x + px(f32::from(bounds.size.width) * h.rem_euclid(1.0)),
        bounds.center().y,
    );
    paint_dot(center, 30.0, hsla(0.0, 0.0, 0.0, 0.28), window);
    paint_dot(center, 26.0, hsla(0.0, 0.0, 1.0, 1.0), window);
    paint_dot(center, 16.0, hue_color(h), window);
}

#[cfg(test)]
mod tests {
    use super::{PRESET_COLORS, format_hex, hsv_to_seed, rgb_to_hsv};

    #[test]
    fn hsv_round_trips_presets() {
        for &seed in PRESET_COLORS {
            let (h, s, v) = rgb_to_hsv(seed);
            assert_eq!(hsv_to_seed(h, s, v), seed, "seed {seed:#08x}");
        }
    }

    #[test]
    fn primary_and_grayscale_colors_convert() {
        assert_eq!(hsv_to_seed(0.0, 1.0, 1.0), 0xff0000);
        assert_eq!(hsv_to_seed(1.0 / 3.0, 1.0, 1.0), 0x00ff00);
        assert_eq!(hsv_to_seed(2.0 / 3.0, 1.0, 1.0), 0x0000ff);
        assert_eq!(hsv_to_seed(0.4, 0.0, 0.0), 0x000000);
        assert_eq!(hsv_to_seed(0.4, 0.0, 1.0), 0xffffff);
        let (h, s, v) = rgb_to_hsv(0x808080);
        assert_eq!((h, s, v), (0.0, 0.0, 128.0 / 255.0));
    }

    #[test]
    fn hue_wraps_into_unit_range() {
        assert_eq!(hsv_to_seed(-2.0 / 3.0, 1.0, 1.0), 0x00ff00);
        assert_eq!(hsv_to_seed(4.0 / 3.0, 1.0, 1.0), 0x00ff00);
        assert_eq!(hsv_to_seed(-1.0 / 3.0, 1.0, 1.0), 0x0000ff);
        assert_eq!(format_hex(0x336699), "#336699");
    }
}
