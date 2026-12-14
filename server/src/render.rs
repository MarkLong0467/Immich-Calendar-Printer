//! Turns a calendar project into Typst input and compiles it to SVG or PDF.

use crate::events::{days_in_month, Kind, YearEvents};
use crate::motifs;
use chrono::{Datelike, NaiveDate};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::OnceLock;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime};
use typst_layout::PagedDocument;
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DOW: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

static TEMPLATE: &str = include_str!("../assets/calendar.typ");
static FONT_FILES: &[&[u8]] = &[
    include_bytes!("../assets/fonts/Figtree-Regular.ttf"),
    include_bytes!("../assets/fonts/Figtree-Medium.ttf"),
    include_bytes!("../assets/fonts/Figtree-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
    include_bytes!("../assets/fonts/DMSerifDisplay-Regular.ttf"),
    include_bytes!("../assets/fonts/GreatVibes-Regular.ttf"),
];

struct Shared {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| {
        let fonts: Vec<Font> = FONT_FILES.iter().flat_map(|b| Font::iter(Bytes::new(*b))).collect();
        Shared { library: LazyHash::new(Library::builder().build()), book: LazyHash::new(FontBook::from_fonts(&fonts)), fonts }
    })
}

fn fid(path: &str) -> FileId {
    RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).expect("valid path")).intern()
}

struct CalWorld {
    main: FileId,
    source: Source,
    files: HashMap<FileId, Bytes>,
}

impl World for CalWorld {
    fn library(&self) -> &LazyHash<Library> {
        &shared().library
    }
    fn book(&self) -> &LazyHash<FontBook> {
        &shared().book
    }
    fn main(&self) -> FileId {
        self.main
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main {
            Ok(self.source.clone())
        } else {
            Err(FileError::NotSource)
        }
    }
    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main {
            return Ok(Bytes::from_string(self.source.clone()));
        }
        self.files.get(&id).cloned().ok_or_else(|| FileError::NotFound(id.get().vpath().get_without_slash().into()))
    }
    fn font(&self, index: usize) -> Option<Font> {
        shared().fonts.get(index).cloned()
    }
    fn today(&self, _offset: Option<typst::foundations::Duration>) -> Option<Datetime> {
        Datetime::from_ymd(2026, 1, 1)
    }
}

/// A paper size and which way up it hangs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paper {
    /// Portrait width and height in millimetres.
    size: (f64, f64),
    pub landscape: bool,
}

impl Paper {
    pub const A4: Paper = Paper { size: (210.0, 297.0), landscape: false };

    pub fn parse(s: &str) -> Option<Paper> {
        let size = match s {
            "A5" => (148.0, 210.0),
            "A4" => (210.0, 297.0),
            "A3" => (297.0, 420.0),
            _ => return None,
        };
        Some(Paper { size, landscape: false })
    }
    pub fn trim_mm(self) -> (f64, f64) {
        let (w, h) = self.size;
        if self.landscape { (h, w) } else { (w, h) }
    }
}

pub const BLEED_MM: f64 = 3.0;
/// Printers want text at least this far inside the trimmed edge…
pub const SAFE_MM: f64 = 10.0;
/// …and this far from the bound edge, where the wire goes (Doxzoo's guide line sits about 22 mm in).
/// Both can be changed in Settings.
pub const BIND_SAFE_MM: f64 = 22.0;

/// Size in millimetres of the photo area for page 0 (cover) or 1-12 (months).
/// `spread`: two pages a month, so a month's photos get a whole page.
pub fn photo_box(paper: Paper, bleed: bool, page: usize, spread: bool) -> (f64, f64) {
    let (pw, ph) = paper.trim_mm();
    let b = if bleed { BLEED_MM } else { 0.0 };
    let w = pw + 2.0 * b;
    if page == 0 || spread {
        (w, ph + 2.0 * b)
    } else {
        (w, b + ph * 0.5)
    }
}

/// A photo layout: slot rectangles as fractions of the page's photo area.
/// The first slot is the main (largest) photo.
pub struct Layout {
    pub key: &'static str,
    pub label: &'static str,
    pub rects: &'static [[f64; 4]],
}

const T: f64 = 1.0 / 3.0;
pub const LAYOUTS: &[Layout] = &[
    Layout { key: "single", label: "One photo", rects: &[[0.0, 0.0, 1.0, 1.0]] },
    Layout { key: "two-across", label: "Two side by side", rects: &[[0.0, 0.0, 0.5, 1.0], [0.5, 0.0, 0.5, 1.0]] },
    Layout { key: "two-down", label: "Two stacked", rects: &[[0.0, 0.0, 1.0, 0.5], [0.0, 0.5, 1.0, 0.5]] },
    Layout { key: "three-across", label: "Three across", rects: &[[0.0, 0.0, T, 1.0], [T, 0.0, T, 1.0], [2.0 * T, 0.0, T, 1.0]] },
    Layout { key: "big-left", label: "Big left, two small", rects: &[[0.0, 0.0, 2.0 * T, 1.0], [2.0 * T, 0.0, T, 0.5], [2.0 * T, 0.5, T, 0.5]] },
    Layout { key: "big-right", label: "Big right, two small", rects: &[[T, 0.0, 2.0 * T, 1.0], [0.0, 0.0, T, 0.5], [0.0, 0.5, T, 0.5]] },
    Layout { key: "big-top", label: "Big top, two small", rects: &[[0.0, 0.0, 1.0, 0.6], [0.0, 0.6, 0.5, 0.4], [0.5, 0.6, 0.5, 0.4]] },
    Layout { key: "grid-4", label: "Grid of four", rects: &[[0.0, 0.0, 0.5, 0.5], [0.5, 0.0, 0.5, 0.5], [0.0, 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]] },
    Layout { key: "grid-6", label: "Grid of six", rects: &[[0.0, 0.0, T, 0.5], [T, 0.0, T, 0.5], [2.0 * T, 0.0, T, 0.5], [0.0, 0.5, T, 0.5], [T, 0.5, T, 0.5], [2.0 * T, 0.5, T, 0.5]] },
    Layout { key: "strip-left", label: "Big, with a strip on the left", rects: &[[0.3, 0.0, 0.7, 1.0], [0.0, 0.0, 0.3, T], [0.0, T, 0.3, T], [0.0, 2.0 * T, 0.3, T]] },
    Layout { key: "strip-right", label: "Big, with a strip on the right", rects: &[[0.0, 0.0, 0.7, 1.0], [0.7, 0.0, 0.3, T], [0.7, T, 0.3, T], [0.7, 2.0 * T, 0.3, T]] },
    Layout { key: "mosaic-5", label: "Two big, three small", rects: &[[0.0, 0.0, 0.5, 0.58], [0.5, 0.0, 0.5, 0.58], [0.0, 0.58, T, 0.42], [T, 0.58, T, 0.42], [2.0 * T, 0.58, T, 0.42]] },
    Layout { key: "mosaic-6", label: "One big, five small", rects: &[[0.0, 0.0, 2.0 * T, 2.0 * T], [2.0 * T, 0.0, T, T], [2.0 * T, T, T, T], [0.0, 2.0 * T, T, T], [T, 2.0 * T, T, T], [2.0 * T, 2.0 * T, T, T]] },
];

/// How an uploaded design sits on the page (the names Typst uses): fill it and
/// trim the rest, reshape it to fit, or show all of it unchanged.
pub const BACKGROUND_FIT: [&str; 3] = ["cover", "stretch", "contain"];

/// Where a page's heading goes: "standard" is above the grid (on the cover,
/// bottom left with the year); the rest sit on the photos.
pub const TITLE_POS: &[&str] = &["standard", "top-left", "top-right", "bottom-left", "bottom-right", "centre", "label"];
pub const TITLE_STYLE: &[&str] = &["serif", "script", "caps"];

/// The layout for a key, falling back to a single photo.
pub fn layout(key: &str) -> &'static Layout {
    LAYOUTS.iter().find(|l| l.key == key).unwrap_or(&LAYOUTS[0])
}

pub fn valid_layout(key: &str) -> bool {
    LAYOUTS.iter().any(|l| l.key == key)
}

/// The photo area (x, y, w, h) in millimetres from the page's top-left (bleed
/// included). Framed photos sit inside a margin so the background shows round them.
pub fn photo_area(paper: Paper, bleed: bool, page: usize, framed: bool, spread: bool) -> (f64, f64, f64, f64) {
    let (w, h) = photo_box(paper, bleed, page, spread);
    if !framed {
        return (0.0, 0.0, w, h);
    }
    let edge = if bleed { BLEED_MM } else { 0.0 } + paper.trim_mm().0 * 0.05;
    // One-page months: the heading band below gives the bottom its space.
    let bottom = if page == 0 || spread { edge } else { paper.trim_mm().0 * 0.015 };
    (edge, edge, w - 2.0 * edge, h - edge - bottom)
}

/// Size of a page's preview in millimetres. With two pages a month the template
/// shows both, with the wire between them.
pub fn preview_mm(paper: Paper, bleed: bool, page: usize, spread: bool) -> (f64, f64) {
    let (pw, ph) = paper.trim_mm();
    let b = if bleed { 2.0 * BLEED_MM } else { 0.0 };
    let h = ph + b;
    (pw + b, if spread && page > 0 { 2.0 * h + ph * 0.02 } else { h })
}

/// Each slot's rectangle (x, y, w, h) in millimetres from the page's top-left
/// (bleed included), with a gap between neighbouring photos.
pub fn slot_boxes(paper: Paper, bleed: bool, page: usize, layout_key: &str, framed: bool, spread: bool) -> Vec<(f64, f64, f64, f64)> {
    let (ax, ay, aw, ah) = photo_area(paper, bleed, page, framed, spread);
    let gap = paper.trim_mm().0 * 0.01;
    let inner = |f: f64| f > 1e-6 && f < 1.0 - 1e-6;
    layout(layout_key)
        .rects
        .iter()
        .map(|[fx, fy, fw, fh]| {
            let x0 = fx * aw + if inner(*fx) { gap / 2.0 } else { 0.0 };
            let x1 = (fx + fw) * aw - if inner(fx + fw) { gap / 2.0 } else { 0.0 };
            let y0 = fy * ah + if inner(*fy) { gap / 2.0 } else { 0.0 };
            let y1 = (fy + fh) * ah - if inner(fy + fh) { gap / 2.0 } else { 0.0 };
            (ax + x0, ay + y0, x1 - x0, y1 - y0)
        })
        .collect()
}

/// Everything about one page that the renderer needs.
#[derive(Clone, Default)]
pub struct PageInput {
    pub layout: String,
    /// Prepared JPEG bytes per slot.
    pub photos: Vec<Option<Vec<u8>>>,
    /// The page's background: plain, seasonal, a motif key, or custom.
    pub theme: String,
    /// The uploaded design, when theme is "custom".
    pub custom_bg: Option<Vec<u8>>,
    /// How it sits on the page, one of BACKGROUND_FIT.
    pub custom_fit: String,
    pub note: Option<String>,
    /// Photos set in from the edges, with the background round them.
    pub framed: bool,
    /// Heading text; None shows the month name (cover: the calendar's name).
    pub title_text: Option<String>,
    pub title_pos: String,
    pub title_style: String,
    /// "light" (white with a shadow) or "dark", for headings on photos.
    pub title_ink: String,
}

pub struct ProjectInput {
    pub year: i32,
    pub paper: Paper,
    pub bleed: bool,
    pub week_start: u32,
    /// Two pages a month: photos above the binding, dates below.
    pub spread: bool,
    /// Text margins in millimetres: from the trimmed edges, and from the bound edge.
    pub safe_mm: f64,
    pub bind_safe_mm: f64,
    pub title: String,
    pub strength: String,
    pub events: YearEvents,
    /// 13 entries: the cover, then January to December.
    pub pages: Vec<PageInput>,
}

fn kind_colour(k: Kind) -> &'static str {
    match k {
        Kind::Birthday => "#e4572e",
        Kind::Anniversary => "#6a2c91",
        Kind::Event => "#1d7874",
        Kind::Once => "#c08a00",
        Kind::Holiday => "#8a8293",
        Kind::Extra => "#b7a4c6",
    }
}

fn valid_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Shorten a label to fit `max` characters, with an ellipsis.
fn fit(label: &str, max: usize) -> String {
    let n = label.chars().count();
    if n <= max {
        return label.to_string();
    }
    let keep = max.saturating_sub(1).max(1);
    let mut s: String = label.chars().take(keep).collect::<String>().trim_end().to_string();
    s.push('…');
    s
}

struct Built {
    data: Value,
    files: HashMap<FileId, Bytes>,
}

fn build(input: &ProjectInput, pages: &[usize], preview: bool) -> Built {
    let (pw, ph) = input.paper.trim_mm();
    let b = if input.bleed { BLEED_MM } else { 0.0 };
    let mut files: HashMap<FileId, Bytes> = HashMap::new();
    let ws = input.week_start % 7;
    let dow: Vec<&str> = (0..7).map(|i| DOW[((ws + i) % 7) as usize]).collect();

    let mut out_pages = Vec::new();
    let empty = PageInput::default();
    for &pi in pages {
        let page = input.pages.get(pi).unwrap_or(&empty);
        let spread = input.spread;
        let boxes = slot_boxes(input.paper, input.bleed, pi, &page.layout, page.framed, spread);
        let (ax, ay, aw, ah) = photo_area(input.paper, input.bleed, pi, page.framed, spread);
        let pos = if TITLE_POS.contains(&page.title_pos.as_str()) { page.title_pos.as_str() } else { "standard" };
        let custom = page.title_text.clone().filter(|t| !t.trim().is_empty());
        let heading = custom.clone().unwrap_or_else(|| if pi == 0 { input.title.clone() } else { MONTHS[pi - 1].to_string() });
        let title = json!({
            "text": heading, "pos": pos,
            "style": if TITLE_STYLE.contains(&page.title_style.as_str()) { page.title_style.as_str() } else { "serif" },
            "dark": page.title_ink == "dark",
        });
        let area = json!({ "x": ax, "y": ay, "w": aw, "h": ah });
        // Where a heading on the photos may go: the photo area, kept inside the printer's
        // safe lines. The wire goes through the top of each sheet; a two-page month's photo
        // page hangs above it, so its bound edge is the bottom.
        let (safe, bind) = (input.safe_mm, input.bind_safe_mm);
        let (sy0, sy1) = if spread && pi > 0 { (b + safe, b + ph - bind) } else { (b + bind, b + ph - safe) };
        let (tx0, tx1) = (ax.max(b + safe), (ax + aw).min(b + pw - safe));
        let (ty0, ty1) = (ay.max(sy0), (ay + ah).min(sy1));
        let text_box = json!({ "x": tx0, "y": ty0, "w": tx1 - tx0, "h": ty1 - ty0 });
        let many = boxes.len() > 1;
        let slots: Vec<Value> = boxes
            .iter()
            .enumerate()
            .map(|(si, (x, y, w, h))| {
                let photo = page.photos.get(si).and_then(|p| p.as_ref()).map(|bytes| {
                    let path = format!("/img/{pi}-{si}.jpg");
                    files.insert(fid(&path), Bytes::new(bytes.clone()));
                    path
                });
                let hint = match (pi, many) {
                    (0, false) => "Add a cover photo".to_string(),
                    (_, false) => format!("Add a photo for {}", MONTHS[pi - 1]),
                    (_, true) => format!("Photo {}", si + 1),
                };
                json!({ "x": x, "y": y, "w": w, "h": h, "photo": photo, "hint": hint })
            })
            .collect();
        // Framed pages show the background behind the photos too.
        let bg_file = |files: &mut HashMap<FileId, Bytes>, m: u32, h: f64| {
            if page.theme == "custom" {
                return None;
            }
            motifs::theme_for(&page.theme, m).map(|t| {
                let path = format!("/bg/{pi}.svg");
                let alpha = if input.strength == "bold" { 0.95 } else { 0.6 };
                let key_index = motifs::THEMES.iter().position(|x| x.key == t.key).unwrap_or(0) as u32;
                let svg = motifs::svg(t, pw + 2.0 * b, h, pw * 0.075, m * 7919 + key_index, alpha);
                files.insert(fid(&path), Bytes::from_string(svg));
                path
            })
        };
        let custom_bg = match (&page.theme[..], &page.custom_bg) {
            ("custom", Some(bytes)) => {
                let path = format!("/bg/custom-{pi}");
                files.insert(fid(&path), Bytes::new(bytes.clone()));
                Some(path)
            }
            _ => None,
        };
        if pi == 0 {
            let bg = if page.framed { bg_file(&mut files, 1, ph + 2.0 * b) } else { None };
            out_pages.push(json!({ "kind": "cover", "slots": slots, "gaps": many, "framed": page.framed, "area": area, "title": title, "text_box": text_box,
                "bg": bg, "custom_bg": if page.framed { custom_bg } else { None }, "custom_fit": page.custom_fit }));
            continue;
        }
        let m = pi as u32;
        let year = input.year;
        let first = NaiveDate::from_ymd_opt(year, m, 1).unwrap();
        let off = (first.weekday().num_days_from_sunday() + 7 - ws) % 7;
        let days = days_in_month(year, m);
        let rows = (off + days).div_ceil(7);

        // Geometry (millimetres).
        let photo_h = if spread { ph + 2.0 * b } else { b + ph * 0.5 };
        let mg = (pw * 0.06).max(safe);
        // A heading on the photos leaves a slimmer band above a one-page month's grid.
        let compact = !spread && pos != "standard";
        // Heading baseline: under the photos, or on its own page just below the bound-edge line
        // (0.05 of the height leaves room for the tallest lettering above the baseline).
        let ty = if spread { b + bind + ph * 0.05 } else { photo_h + ph * if compact { 0.045 } else { 0.068 } };
        // Where the dates part (and its white panel) starts.
        let grid_top = if spread { ty - ph * 0.068 } else { photo_h };
        let g_top = ty + ph * 0.02 + ph * 0.024;
        let g_bot = b + ph - (mg * 0.85).max(safe);
        let cw = (pw - 2.0 * mg) / 7.0;
        let ch = (g_bot - g_top) / rows as f64;
        let ns = (ch * 0.2).min(cw * 0.17).min(ph * 0.016);
        let fs = (ch * 0.19).min(cw * 0.14).min(ph * 0.0135);
        // Every label is printed: the template wraps labels onto two lines and
        // shrinks a crowded cell's text until all of them fit.

        let mut weeks = Vec::new();
        for r in 0..rows {
            let mut week = Vec::new();
            for c in 0..7u32 {
                let day = (r * 7 + c) as i64 - off as i64 + 1;
                if day < 1 || day > days as i64 {
                    week.push(json!({ "day": null }));
                    continue;
                }
                let day = day as u32;
                let dow_idx = (ws + c) % 7;
                let evs = input.events.get(&(m, day)).cloned().unwrap_or_default();
                let holiday = evs.iter().any(|e| e.kind == Kind::Holiday);
                let list: Vec<Value> = evs
                    .iter()
                    .map(|e| {
                        let colour = e.colour.as_deref().filter(|c| valid_hex(c)).unwrap_or(kind_colour(e.kind));
                        json!({ "label": fit(&e.label, 80), "colour": colour, "muted": matches!(e.kind, Kind::Holiday | Kind::Extra) })
                    })
                    .collect();
                week.push(json!({ "day": day, "weekend": dow_idx == 0 || dow_idx == 6, "holiday": holiday, "events": list }));
            }
            weeks.push(week);
        }

        let bg = bg_file(&mut files, m, if page.framed || spread { ph + 2.0 * b } else { ph + 2.0 * b - photo_h });
        let note = page.note.clone().filter(|s| !s.trim().is_empty());
        let right = match note {
            Some(n) => n,
            None if input.title.is_empty() => year.to_string(),
            None => format!("{} · {}", input.title, year),
        };
        out_pages.push(json!({
            "kind": "month", "month": m, "name": MONTHS[pi - 1], "slots": slots, "gaps": many,
            "framed": page.framed, "area": area, "title": title, "ty": ty, "grid_top": grid_top, "compact": compact, "text_box": text_box,
            "photo_h": photo_h, "bg": bg, "custom_bg": custom_bg, "custom_fit": page.custom_fit,
            "right": right, "weeks": weeks,
            "geo": { "ch": ch, "ns": ns, "fs": fs, "mg": mg, "g_bot": g_bot },
        }));
    }

    let data = json!({
        "full_w": pw + 2.0 * b, "full_h": ph + 2.0 * b, "trim_w": pw, "trim_h": ph, "bleed": b,
        "year": input.year, "title": input.title, "strength": input.strength,
        "dow": dow, "preview": preview, "spread": input.spread, "pages": out_pages,
    });
    Built { data, files }
}

fn compile(input: &ProjectInput, pages: &[usize], preview: bool) -> anyhow::Result<PagedDocument> {
    let Built { data, mut files } = build(input, pages, preview);
    files.insert(fid("/data.json"), Bytes::from_string(serde_json::to_string(&data)?));
    let main = fid("/main.typ");
    let world = CalWorld { main, source: Source::new(main, TEMPLATE.to_string()), files };
    let result = typst::compile::<PagedDocument>(&world);
    let doc = result.output.map_err(|errs| {
        let msgs: Vec<String> = errs.iter().map(|e| e.message.to_string()).collect();
        anyhow::anyhow!("page template failed: {}", msgs.join("; "))
    })?;
    // Free Typst's memo cache so memory goes back down after each render.
    comemo::evict(0);
    Ok(doc)
}

/// One page as SVG, for the live preview.
pub fn preview_svg(input: &ProjectInput, page: usize) -> anyhow::Result<String> {
    let doc = compile(input, &[page.min(12)], true)?;
    let p = doc.pages().first().ok_or_else(|| anyhow::anyhow!("no page produced"))?;
    Ok(typst_svg::svg(p, &typst_svg::SvgOptions::default()))
}

/// The full 13-page calendar as PDF.
pub fn pdf(input: &ProjectInput) -> anyhow::Result<Vec<u8>> {
    let pages: Vec<usize> = (0..=12).collect();
    let doc = compile(input, &pages, false)?;
    typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).map_err(|errs| {
        let msgs: Vec<String> = errs.iter().map(|e| e.message.to_string()).collect();
        anyhow::anyhow!("PDF export failed: {}", msgs.join("; "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{year_events, KeyDate, Region};

    fn sample() -> ProjectInput {
        let dates = vec![KeyDate { id: "a".into(), name: "Grandma Jean".into(), kind: Kind::Birthday, month: 4, day: 12, start_year: Some(1948), colour: None, show: true, override_label: None, override_hidden: false }];
        ProjectInput {
            year: 2027, paper: Paper::A4, bleed: false, week_start: 1, spread: false, safe_mm: SAFE_MM, bind_safe_mm: BIND_SAFE_MM, title: "The Smiths".into(),
            strength: "soft".into(),
            events: year_events(2027, &dates, true, Region::EnglandWales, true),
            pages: vec![PageInput { layout: "single".into(), theme: "seasonal".into(), ..Default::default() }; 13],
        }
    }

    #[test]
    fn renders_preview_and_pdf() {
        let input = sample();
        let svg = preview_svg(&input, 4).unwrap();
        assert!(svg.contains("<svg"));
        let pdf = pdf(&input).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        std::fs::write(std::env::temp_dir().join("fc-test.pdf"), &pdf).unwrap();
        std::fs::write(std::env::temp_dir().join("fc-test-april.svg"), &svg).unwrap();
    }

    #[test]
    fn preview_size_matches_the_template() {
        for (spread, bleed, page) in [(false, false, 1), (true, false, 1), (true, true, 1), (true, true, 0)] {
            let mut input = sample();
            (input.spread, input.bleed) = (spread, bleed);
            let doc = compile(&input, &[page], true).unwrap();
            let size = doc.pages()[0].frame.size();
            let (w, h) = preview_mm(input.paper, bleed, page, spread);
            assert!((size.x.to_mm() - w).abs() < 0.01 && (size.y.to_mm() - h).abs() < 0.01);
        }
    }

    #[test]
    fn bleed_page_size() {
        let mut input = sample();
        input.bleed = true;
        let doc = compile(&input, &[1], false).unwrap();
        let size = doc.pages()[0].frame.size();
        assert!((size.x.to_mm() - 216.0).abs() < 0.01);
        assert!((size.y.to_mm() - 303.0).abs() < 0.01);
    }

    #[test]
    fn slot_boxes_fill_the_photo_area() {
        for (page, framed, spread) in [(3, false, false), (3, true, false), (0, true, false), (3, false, true), (3, true, true)] {
            let (ax, ay, aw, ah) = photo_area(Paper::A4, true, page, framed, spread);
            for l in LAYOUTS {
                let boxes = slot_boxes(Paper::A4, true, page, l.key, framed, spread);
                assert_eq!(boxes.len(), l.rects.len());
                assert!(boxes.len() <= 6, "{}: the database holds six photos a page", l.key);
                let area: f64 = boxes.iter().map(|b| b.2 * b.3).sum();
                assert!(area <= aw * ah + 1e-6 && area > aw * ah * 0.9, "{}: {area}", l.key);
                for (x, y, w, h) in boxes {
                    assert!(x >= ax - 1e-6 && y >= ay - 1e-6 && x + w <= ax + aw + 1e-6 && y + h <= ay + ah + 1e-6, "{} out of bounds", l.key);
                }
            }
        }
        assert!(photo_area(Paper::A4, false, 1, true, false).0 > 10.0);
        assert_eq!(photo_box(Paper::A4, true, 1, true), (216.0, 303.0));
        assert_eq!(slot_boxes(Paper::A4, false, 1, "nonsense", false, false).len(), 1);
    }

    #[test]
    fn renders_every_layout_and_page_backgrounds() {
        let mut input = sample();
        for (i, l) in LAYOUTS.iter().enumerate() {
            let pi = i % 13;
            input.pages[pi].layout = l.key.into();
        }
        input.pages[2].theme = "snow".into();
        input.pages[3].theme = "plain".into();
        // Every heading position and style, framed and not, light and dark.
        for (i, pos) in TITLE_POS.iter().enumerate() {
            for pi in [i, i + 7].into_iter().filter(|&pi| pi < 13) {
                let pg = &mut input.pages[pi];
                pg.title_pos = pos.to_string();
                pg.title_style = TITLE_STYLE[pi % 3].into();
                pg.title_ink = if pi % 2 == 0 { "dark".into() } else { "light".into() };
                pg.framed = pi % 3 == 0;
            }
        }
        input.pages[5].title_text = Some("Tom turns 8".into());
        let pdf = pdf(&input).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        std::fs::write(std::env::temp_dir().join("fc-test-layouts.pdf"), &pdf).unwrap();
    }

    /// Where an uploaded design lands on a page, as (left, top, right, bottom) in mm.
    fn design_box(input: &ProjectInput, page: usize) -> (f64, f64, f64, f64) {
        fn find(f: &typst::layout::Frame, at: typst::layout::Point) -> Option<(f64, f64, f64, f64)> {
            f.items().find_map(|(p, item)| match item {
                typst::layout::FrameItem::Image(_, s, _) => {
                    let (x, y) = ((at.x + p.x).to_mm(), (at.y + p.y).to_mm());
                    Some((x, y, x + s.x.to_mm(), y + s.y.to_mm()))
                }
                typst::layout::FrameItem::Group(g) => find(&g.frame, at + *p),
                _ => None,
            })
        }
        let doc = compile(input, &[page], false).unwrap();
        find(&doc.pages()[0].frame, typst::layout::Point::zero()).unwrap()
    }

    #[test]
    fn uploaded_background_fits() {
        let near = |a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)| [a.0 - b.0, a.1 - b.1, a.2 - b.2, a.3 - b.3].iter().all(|d| d.abs() < 0.05);
        let mut design = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(200, 100).write_to(&mut design, image::ImageFormat::Jpeg).unwrap();
        let mut input = sample();
        input.bleed = true;
        for p in &mut input.pages {
            (p.theme, p.custom_bg, p.custom_fit) = ("custom".into(), Some(design.get_ref().clone()), "stretch".into());
        }
        // The full page is 216 x 303 mm; a one-page month's photo covers the top 151.5 mm.
        assert!(near(design_box(&input, 3), (0.0, 151.5, 216.0, 303.0)));
        // All of a 2:1 design inside the trim line, in its own shape, centred below the photo.
        input.pages[3].custom_fit = "contain".into();
        assert!(near(design_box(&input, 3), (3.0, 173.25, 213.0, 278.25)));
        // Filling the page is unchanged: centred on the whole page, past both sides.
        input.pages[3].custom_fit = "cover".into();
        let (l, t, r, b) = design_box(&input, 3);
        assert!(l <= 0.0 && r >= 216.0 && t.abs() < 0.05 && (b - 303.0).abs() < 0.05);
        // Framed photos show the background behind them, so it gets the whole page.
        input.pages[3].framed = true;
        input.pages[3].custom_fit = "stretch".into();
        assert!(near(design_box(&input, 3), (0.0, 0.0, 216.0, 303.0)));
    }

    #[test]
    fn two_pages_a_month() {
        let mut input = sample();
        input.spread = true;
        input.bleed = true;
        input.pages[4].layout = "mosaic-6".into();
        input.pages[4].title_pos = "bottom-right".into();
        input.pages[4].framed = true;
        // Cover, a photo page and a dates page for each month, and a back page.
        let doc = compile(&input, &(0..=12).collect::<Vec<_>>(), false).unwrap();
        assert_eq!(doc.pages().len(), 26);
        for p in doc.pages() {
            assert!((p.frame.size().y.to_mm() - 303.0).abs() < 0.01);
        }
        std::fs::write(std::env::temp_dir().join("fc-test-spread.pdf"), pdf(&input).unwrap()).unwrap();
        // The preview shows the month as it hangs: photos above the wire, dates below.
        let doc = compile(&input, &[4], true).unwrap();
        assert_eq!(doc.pages().len(), 1);
        assert!(doc.pages()[0].frame.size().y.to_mm() > 606.0);
        std::fs::write(std::env::temp_dir().join("fc-test-spread-april.svg"), preview_svg(&input, 4).unwrap()).unwrap();

        input.paper.landscape = true;
        let doc = compile(&input, &(0..=12).collect::<Vec<_>>(), false).unwrap();
        assert_eq!(doc.pages().len(), 26);
        let size = doc.pages()[3].frame.size();
        assert!((size.x.to_mm() - 303.0).abs() < 0.01 && (size.y.to_mm() - 216.0).abs() < 0.01);
        std::fs::write(std::env::temp_dir().join("fc-test-landscape.pdf"), pdf(&input).unwrap()).unwrap();
    }

    #[test]
    fn headings_stay_inside_the_safe_lines() {
        for (spread, landscape, framed, page) in [(false, false, false, 0), (false, false, true, 3), (true, false, false, 3), (true, true, true, 3), (true, true, false, 0)] {
            let mut input = sample();
            input.spread = spread;
            input.bleed = true;
            input.paper.landscape = landscape;
            input.pages[page].framed = framed;
            let built = build(&input, &[page], false);
            let t = &built.data["pages"][0]["text_box"];
            let (x, y, w, h) = (t["x"].as_f64().unwrap(), t["y"].as_f64().unwrap(), t["w"].as_f64().unwrap(), t["h"].as_f64().unwrap());
            let (pw, ph) = input.paper.trim_mm();
            let bound_top = !(spread && page > 0);
            assert!(x >= BLEED_MM + SAFE_MM - 1e-6 && x + w <= BLEED_MM + pw - SAFE_MM + 1e-6);
            let (top, bottom) = if bound_top { (BIND_SAFE_MM, SAFE_MM) } else { (SAFE_MM, BIND_SAFE_MM) };
            if spread && page > 0 {
                // The dates page's heading starts at the bound-edge line, not far below it.
                let ty = built.data["pages"][0]["ty"].as_f64().unwrap();
                assert!(ty > BLEED_MM + BIND_SAFE_MM && ty < BLEED_MM + BIND_SAFE_MM + ph * 0.06);
            }
            assert!(y >= BLEED_MM + top - 1e-6 && y + h <= BLEED_MM + ph - bottom + 1e-6, "{spread} {landscape} {framed} {page}");
            assert!(w > 50.0 && h > 50.0);
        }
    }

    #[test]
    fn fit_labels() {
        assert_eq!(fit("Short", 10), "Short");
        assert_eq!(fit("Grandma Jean's 79th", 10), "Grandma J…");
    }
}
