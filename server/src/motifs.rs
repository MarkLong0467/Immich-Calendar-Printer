//! Background motif patterns, drawn as SVG.
//! Produces an SVG the Typst template places behind the calendar grid.

use std::f64::consts::PI;
use std::fmt::Write;

const TAU: f64 = PI * 2.0;

pub struct Theme {
    pub key: &'static str,
    pub label: &'static str,
    pub bg: &'static str,
    pub items: &'static [(&'static str, &'static [&'static str])],
}

pub const THEMES: &[Theme] = &[
    Theme { key: "flowers", label: "Flowers", bg: "#fff5f6", items: &[("flower", &["#f4a7b9", "#ffd166"]), ("flower", &["#c9b6e4", "#ffd166"]), ("daisy", &["#ffffff", "#f4c430"]), ("leaf", &["#b5dbae", "#86b884"])] },
    Theme { key: "blossom", label: "Blossom", bg: "#fff6f8", items: &[("flower", &["#ffc8dd", "#f48fb1"]), ("flower", &["#fde2e4", "#f9a8b8"]), ("dot", &["#ffd9e4"])] },
    Theme { key: "daisies", label: "Daisies", bg: "#f3f8ec", items: &[("daisy", &["#ffffff", "#f4c430"]), ("daisy", &["#fffbe6", "#e9b824"]), ("leaf", &["#c5e1a5", "#9ccc65"])] },
    Theme { key: "leaves", label: "Leaves", bg: "#f3f8f0", items: &[("leaf", &["#a8d5a2", "#7fb77e"]), ("leaf", &["#cfe3b4", "#9cbf73"]), ("leaf", &["#8fc1a9", "#6a9f86"])] },
    Theme { key: "autumn", label: "Autumn", bg: "#fcf5ec", items: &[("leaf", &["#e76f51", "#c4553a"]), ("leaf", &["#f4a261", "#d4843f"]), ("leaf", &["#e9c46a", "#c9a227"])] },
    Theme { key: "summer", label: "Summer", bg: "#fffaf0", items: &[("flower", &["#ffb703", "#fb8500"]), ("dot", &["#8ecae6"]), ("star", &["#ffd166"]), ("flower", &["#ff8fab", "#ffd166"])] },
    Theme { key: "dots", label: "Polka dots", bg: "#fdf7ef", items: &[("dot", &["#f6bd60"]), ("dot", &["#f28482"]), ("dot", &["#84a59d"])] },
    Theme { key: "stars", label: "Stars", bg: "#f4f2fc", items: &[("star", &["#c8b6ff"]), ("star", &["#ffd6a5"]), ("dot", &["#bde0fe"])] },
    Theme { key: "hearts", label: "Hearts", bg: "#fff3f6", items: &[("heart", &["#ffb3c6"]), ("heart", &["#ff8fab"]), ("dot", &["#ffe5ec"])] },
    Theme { key: "snow", label: "Snowflakes", bg: "#eff5fb", items: &[("snow", &["#a9c9e8"]), ("snow", &["#c9dcf0"]), ("dot", &["#dce9f6"])] },
    Theme { key: "holly", label: "Holly", bg: "#f6f8f3", items: &[("holly", &["#5c946e", "#c1121f", "#3f7552"]), ("snow", &["#c6d6e2"]), ("star", &["#e9c46a"])] },
];

pub const SEASON: [&str; 12] = ["snow", "hearts", "daisies", "blossom", "flowers", "flowers", "summer", "summer", "leaves", "autumn", "autumn", "holly"];

/// Theme keys the app accepts, beyond the motif themes.
pub fn valid_theme(k: &str) -> bool {
    k == "plain" || k == "seasonal" || k == "custom" || THEMES.iter().any(|t| t.key == k)
}

/// The motif theme used for a month (1-12), or None for plain/custom.
pub fn theme_for(theme: &str, month: u32) -> Option<&'static Theme> {
    let key = if theme == "seasonal" { SEASON[(month as usize - 1) % 12] } else { theme };
    THEMES.iter().find(|t| t.key == key)
}

/// mulberry32: the same seed always draws the same pattern.
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B79F5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

fn f(v: f64) -> String {
    format!("{:.2}", v)
}

fn shape(out: &mut String, kind: &str, s: f64, k: &[&str]) {
    match kind {
        "flower" => {
            for i in 0..5 {
                let _ = write!(out, r#"<ellipse transform="rotate({})" cx="0" cy="{}" rx="{}" ry="{}" fill="{}"/>"#, f(i as f64 * 72.0), f(-s * 0.25), f(s * 0.15), f(s * 0.25), k[0]);
            }
            let _ = write!(out, r#"<circle r="{}" fill="{}"/>"#, f(s * 0.11), k[1]);
        }
        "daisy" => {
            for i in 0..11 {
                let _ = write!(out, r#"<ellipse transform="rotate({})" cx="0" cy="{}" rx="{}" ry="{}" fill="{}" stroke="rgba(0,0,0,0.08)" stroke-width="{}"/>"#, f(i as f64 * 360.0 / 11.0), f(-s * 0.27), f(s * 0.065), f(s * 0.2), k[0], f(s * 0.015));
            }
            let _ = write!(out, r#"<circle r="{}" fill="{}"/>"#, f(s * 0.1), k[1]);
        }
        "leaf" => {
            let _ = write!(
                out,
                r#"<path d="M0 {a} Q{b} {c} 0 {d} Q{e} {c} 0 {a}Z" fill="{fill}"/><path d="M0 {g} L0 {h}" stroke="{vein}" stroke-width="{w}" stroke-linecap="round" fill="none"/>"#,
                a = f(-s * 0.5), b = f(s * 0.36), c = f(-s * 0.08), d = f(s * 0.48), e = f(-s * 0.36), fill = k[0], g = f(-s * 0.4), h = f(s * 0.55), vein = k[1], w = f(s * 0.03)
            );
        }
        "heart" => {
            let _ = write!(
                out,
                r#"<path d="M0 {a} C{b} {c} {d} {e} 0 {g} C{h} {e} {i} {c} 0 {a}Z" fill="{fill}"/>"#,
                a = f(s * 0.32), b = f(-s * 0.55), c = f(-s * 0.05), d = f(-s * 0.28), e = f(-s * 0.5), g = f(-s * 0.18), h = f(s * 0.28), i = f(s * 0.55), fill = k[0]
            );
        }
        "snow" => {
            let _ = write!(out, r#"<g stroke="{}" stroke-width="{}" stroke-linecap="round" fill="none">"#, k[0], f(s * 0.045));
            for i in 0..6 {
                let _ = write!(
                    out,
                    r#"<path transform="rotate({})" d="M0 0L0 {a}M0 {b}L{c} {d}M0 {b}L{e} {d}"/>"#,
                    f(i as f64 * 60.0), a = f(-s * 0.45), b = f(-s * 0.27), c = f(s * 0.12), d = f(-s * 0.38), e = f(-s * 0.12)
                );
            }
            out.push_str("</g>");
        }
        "star" => {
            let mut pts = String::new();
            for i in 0..10 {
                let r = if i % 2 == 1 { s * 0.18 } else { s * 0.42 };
                let a = i as f64 * TAU / 10.0 - PI / 2.0;
                let _ = write!(pts, "{},{} ", f(a.cos() * r), f(a.sin() * r));
            }
            let _ = write!(out, r#"<polygon points="{}" fill="{}"/>"#, pts.trim(), k[0]);
        }
        "dot" => {
            let _ = write!(out, r#"<circle r="{}" fill="{}"/>"#, f(s * 0.26), k[0]);
        }
        "holly" => {
            for r in [-0.9f64, 0.9] {
                let _ = write!(out, r#"<g transform="rotate({}) translate(0 {})">"#, f(r.to_degrees()), f(-s * 0.24));
                shape(out, "leaf", s * 0.6, &[k[0], k.get(2).copied().unwrap_or(k[0])]);
                out.push_str("</g>");
            }
            for (x, y) in [(-0.07, 0.02), (0.07, 0.02), (0.0, -0.08)] {
                let _ = write!(out, r#"<circle cx="{}" cy="{}" r="{}" fill="{}"/>"#, f(x * s), f(y * s), f(s * 0.075), k[1]);
            }
        }
        _ => {}
    }
}

/// An SVG of `w` x `h` units (millimetres) filled with the theme's motifs.
/// `base` is the motif size; `alpha` is the motif opacity (soft 0.6, bold 0.95).
pub fn svg(theme: &Theme, w: f64, h: f64, base: f64, seed: u32, alpha: f64) -> String {
    let mut out = String::with_capacity(32_000);
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}"><rect width="{w}" height="{h}" fill="{bg}"/><g opacity="{a}">"#,
        w = f(w), h = f(h), bg = theme.bg, a = f(alpha)
    );
    let mut r = Rng(seed);
    let step = base * 1.15;
    let mut row = 0;
    let mut gy = -step * 0.5;
    while gy < h + step {
        let mut gx = -step + if row % 2 == 1 { step * 0.5 } else { 0.0 };
        while gx < w + step {
            let item = &theme.items[(r.next() * theme.items.len() as f64) as usize % theme.items.len()];
            let s = base * (0.6 + r.next() * 0.6);
            let tx = gx + (r.next() - 0.5) * step * 0.45;
            let ty = gy + (r.next() - 0.5) * step * 0.45;
            let rot = r.next() * 360.0;
            let _ = write!(out, r#"<g transform="translate({} {}) rotate({})">"#, f(tx), f(ty), f(rot));
            shape(&mut out, item.0, s, item.1);
            out.push_str("</g>");
            gx += step;
        }
        gy += step * 0.87;
        row += 1;
    }
    out.push_str("</g></svg>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seasonal_mapping() {
        assert_eq!(theme_for("seasonal", 1).unwrap().key, "snow");
        assert_eq!(theme_for("seasonal", 12).unwrap().key, "holly");
        assert!(theme_for("plain", 3).is_none());
    }
    #[test]
    fn svg_is_deterministic() {
        let t = theme_for("flowers", 1).unwrap();
        let a = svg(t, 210.0, 150.0, 15.0, 42, 0.6);
        assert_eq!(a, svg(t, 210.0, 150.0, 15.0, 42, 0.6));
        assert!(a.starts_with("<svg") && a.ends_with("</svg>"));
    }
}
