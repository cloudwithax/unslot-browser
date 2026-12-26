//! The few shapes `slot-ui` has no face for: rounded boxes, the bar's icons and
//! single lines of text.

use slot_ui::{UndoFace, text};
use std::sync::OnceLock;

/// The icons of the bar, cut from Symbols Nerd Font (see `assets/icons/LICENSE`).
const ICONS_TTF: &[u8] = include_bytes!("../../assets/icons/icons.ttf");

pub(super) const BACK: char = '\u{f0141}';
pub(super) const FORWARD: char = '\u{f0142}';
pub(super) const LOCK: char = '\u{f033e}';
pub(super) const FIND: char = '\u{f0349}';
pub(super) const RELOAD: char = '\u{f0450}';
pub(super) const STAR: char = '\u{f04ce}';
pub(super) const STAR_OUTLINE: char = '\u{f04d2}';
pub(super) const MENU: char = '\u{f035c}';
pub(super) const WEB: char = '\u{f059f}';

/// A box of `fill` with corners of `radius`, and a rim `ring` wide in a colour
/// of its own.
pub(super) fn rounded(
    w: f32,
    h: f32,
    radius: f32,
    fill: [u8; 4],
    ring: Option<(f32, [u8; 4])>,
) -> UndoFace {
    let (w, h) = (w.round().max(1.0), h.round().max(1.0));
    let r = radius.min(w / 2.0).min(h / 2.0);
    let mut rgba = Vec::with_capacity((w * h * 4.0) as usize);
    for y in 0..h as u32 {
        for x in 0..w as u32 {
            // How far the pixel is past the edge; negative inside.
            let qx = (x as f32 + 0.5 - w / 2.0).abs() - (w / 2.0 - r);
            let qy = (y as f32 + 0.5 - h / 2.0).abs() - (h / 2.0 - r);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            let mut px = fill.map(f32::from);
            if let Some((width, ink)) = ring {
                let t = (d + width + 0.5).clamp(0.0, 1.0);
                let ink = ink.map(f32::from);
                let alpha = px[3] * (1.0 - t) + ink[3] * t;
                for c in 0..3 {
                    let mixed = px[c] * px[3] * (1.0 - t) + ink[c] * ink[3] * t;
                    px[c] = if alpha > 0.0 { mixed / alpha } else { ink[c] };
                }
                px[3] = alpha;
            }
            px[3] *= cover;
            rgba.extend(px.map(|c| c.round() as u8));
        }
    }
    UndoFace {
        rgba,
        w: w as u32,
        h: h as u32,
    }
}

/// `icon` in the middle of a square `side` wide.
pub(super) fn icon(icon: char, side: f32, ink: [u8; 3]) -> UndoFace {
    static FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    let n = side.round() as usize;
    let mut rgba: Vec<u8> = [ink[0], ink[1], ink[2], 0].repeat(n * n);
    let font = FONT.get_or_init(|| fontdue::Font::from_bytes(ICONS_TTF, Default::default()).ok());
    if let Some(font) = font {
        let (m, cover) = font.rasterize(icon, side);
        let (left, top) = (
            n.saturating_sub(m.width) / 2,
            n.saturating_sub(m.height) / 2,
        );
        for y in 0..m.height.min(n) {
            for x in 0..m.width.min(n) {
                rgba[((top + y) * n + left + x) * 4 + 3] = cover[y * m.width + x];
            }
        }
    }
    UndoFace {
        rgba,
        w: n as u32,
        h: n as u32,
    }
}

pub(super) fn width(line: &str, px: f32) -> f32 {
    text::label_font().map_or(0.0, |font| text::line_width(font, line, px, 0.0))
}

/// `line` cut to what fits in `room`.
pub(super) fn fitted(line: &str, px: f32, room: f32) -> String {
    if width(line, px) <= room {
        return line.to_string();
    }
    let mut cut: String = line.to_string();
    while cut.pop().is_some() {
        let short = format!("{}…", cut.trim_end());
        if width(&short, px) <= room {
            return short;
        }
    }
    String::new()
}

/// The part of `chars` around `cursor` that fits in `room`, and how far in the
/// cursor stands.
pub(super) fn around(chars: &[char], cursor: usize, px: f32, room: f32) -> (String, f32) {
    let run = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let from = (0..cursor)
        .find(|&from| width(&run(from, cursor), px) <= room)
        .unwrap_or(cursor);
    let to = (cursor..=chars.len())
        .rev()
        .find(|&to| width(&run(from, to), px) <= room)
        .unwrap_or(cursor);
    (run(from, to), width(&run(from, cursor), px))
}

/// `line` as written, a pixel clear of its left edge.
pub(super) fn line(line: &str, px: f32, ink: [u8; 3]) -> UndoFace {
    let (w, h) = (width(line, px).ceil() as u32 + 2, (px * 1.5).round() as u32);
    let mut rgba = vec![0; (w * h * 4) as usize];
    let layout = text::Layout {
        lines: vec![line.to_string()],
        px,
        tracking: 0.0,
    };
    text::draw_left(&mut rgba, w, h, &layout, 1.0, ink);
    UndoFace { rgba, w, h }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_box_is_clear_at_its_corners_and_rimmed_at_its_edge() {
        let (fill, rim) = ([10, 20, 30, 255], [200, 0, 0, 255]);
        let face = rounded(20.0, 10.0, 5.0, fill, Some((1.0, rim)));
        let at = |x: usize, y: usize| &face.rgba[(y * 20 + x) * 4..][..4];
        assert_eq!(at(0, 0)[3], 0);
        assert_eq!(at(10, 0), rim);
        assert_eq!(at(10, 5), fill);
    }

    #[test]
    fn a_long_line_is_cut_to_its_room() {
        assert_eq!(fitted("short", 16.0, 200.0), "short");
        let cut = fitted("a rather long line of text", 16.0, 80.0);
        assert!(cut.ends_with('…') && width(&cut, 16.0) <= 80.0);
    }

    #[test]
    fn the_cursor_stays_in_view() {
        let text: Vec<char> = "a rather long line of text".chars().collect();
        for cursor in 0..=text.len() {
            let (seen, at) = around(&text, cursor, 16.0, 80.0);
            assert!(at <= 80.0 && width(&seen, 16.0) <= 80.0 && !seen.is_empty());
        }
        assert_eq!(around(&text[..3], 3, 16.0, 200.0).0, "a r");
    }

    #[test]
    fn every_icon_is_in_the_font() {
        for c in [
            BACK,
            FORWARD,
            LOCK,
            FIND,
            RELOAD,
            STAR,
            STAR_OUTLINE,
            MENU,
            WEB,
        ] {
            let face = icon(c, 24.0, [255; 3]);
            assert!(face.rgba.iter().skip(3).step_by(4).any(|a| *a > 0), "{c:?}");
        }
    }
}
