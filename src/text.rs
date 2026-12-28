//! Fonts, shaping, measuring and wrapping. Text is drawn as glyph outlines, so the
//! canvas, PNG and SVG all show the same thing. Right-to-left and joined scripts
//! are handled; characters missing from a font come from Windows' own fonts.

use crate::geom::PathOp;
use rustybuzz::{Direction, UnicodeBuffer, ttf_parser};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The fonts offered: (id in files, name shown).
pub const FONTS: [(i64, &str); 7] = [
    (5, "Hand-drawn"),
    (6, "Normal"),
    (8, "Code"),
    (1, "Virgil"),
    (7, "Lilita One"),
    (2, "Arial"),
    (3, "Cascadia"),
];

macro_rules! font {
    ($f:literal) => {
        include_bytes!(concat!("../assets/fonts/", $f)) as &'static [u8]
    };
}

const EXCALIFONT: &[&[u8]] = &[
    font!("Excalifont-0.ttf"),
    font!("Excalifont-1.ttf"),
    font!("Excalifont-2.ttf"),
    font!("Excalifont-3.ttf"),
    font!("Excalifont-4.ttf"),
    font!("Excalifont-5.ttf"),
    font!("Excalifont-6.ttf"),
];
const NUNITO: &[&[u8]] = &[
    // the others have an A as well, which wouldn't go together with what's around it
    font!("Nunito-1.ttf"),
    font!("Nunito-0.ttf"),
    font!("Nunito-2.ttf"),
    font!("Nunito-3.ttf"),
    font!("Nunito-4.ttf"),
];
const COMIC_SHANNS: &[&[u8]] = &[
    font!("ComicShanns-0.ttf"),
    font!("ComicShanns-1.ttf"),
    font!("ComicShanns-2.ttf"),
    font!("ComicShanns-3.ttf"),
];
const VIRGIL: &[&[u8]] = &[font!("Virgil-0.ttf")];
const LILITA: &[&[u8]] = &[font!("Lilita-0.ttf"), font!("Lilita-1.ttf")];

#[cfg(not(windows))]
pub const EMOJI: &[u8] = font!("NotoEmoji.ttf");

/// Fonts of the system: like Arial, for code, and for what others lack.
#[cfg(windows)]
mod system {
    /// Windows' fonts have what's needed in the order below.
    pub const EMOJI: &str = "";
    pub const ARIAL: &[&str] = &["arial.ttf"];
    pub const CODE: &[&str] = &["CascadiaMono.ttf", "consola.ttf"];
    pub const FALLBACKS: &[&str] = &[
        "segoeui.ttf",
        "seguisym.ttf",
        "seguiemj.ttf",
        "msyh.ttc",
        "YuGothM.ttc",
        "malgun.ttf",
        "Nirmala.ttc",
        "LeelawUI.ttf",
        "ebrima.ttf",
    ];

    /// The font's file, and which one in it.
    pub fn font(name: &str) -> Option<(&'static [u8], u32)> {
        let dir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        let bytes = std::fs::read(std::path::Path::new(&dir).join("Fonts").join(name)).ok()?;
        Some((Box::leak(bytes.into_boxed_slice()), 0))
    }
}

#[cfg(not(windows))]
mod system {
    use resvg::usvg::fontdb::{Database, Family, Query};
    use std::sync::LazyLock;

    pub const ARIAL: &[&str] = &["Arial", "Liberation Sans", "Arimo", "Nimbus Sans"];
    pub const CODE: &[&str] = &["Cascadia Mono", "Cascadia Code", "Consolas"];
    pub const FALLBACKS: &[&str] = &[
        "Noto Sans",
        "DejaVu Sans",
        EMOJI,
        "Noto Sans Symbols",
        "Noto Sans Symbols 2",
        "Noto Sans Symbols2",
        "Noto Sans Math",
        "Noto Sans CJK SC",
        "Noto Sans SC",
        "Noto Sans CJK JP",
        "Noto Sans JP",
        "Noto Sans CJK KR",
        "Noto Sans KR",
        "Source Han Sans SC",
        "WenQuanYi Micro Hei",
        "WenQuanYi Zen Hei",
        "Droid Sans Fallback",
        "Noto Sans Arabic",
        "Noto Sans Hebrew",
        "Noto Sans Devanagari",
        "Noto Sans Bengali",
        "Noto Sans Tamil",
        "Noto Sans Telugu",
        "Noto Sans Gujarati",
        "Noto Sans Gurmukhi",
        "Noto Sans Kannada",
        "Noto Sans Malayalam",
        "Noto Sans Sinhala",
        "Noto Sans Thai",
        "Noto Sans Lao",
        "Noto Sans Khmer",
        "Noto Sans Myanmar",
        "Noto Sans Armenian",
        "Noto Sans Georgian",
        "Noto Sans Ethiopic",
        "FreeSans",
    ];
    /// Comes with the program: Linux' own usually has pictures, which can't be drawn as outlines.
    pub const EMOJI: &str = "Noto Emoji";

    /// The font's file, and which one in it.
    pub fn font(name: &str) -> Option<(&'static [u8], u32)> {
        static FONTS: LazyLock<Database> = LazyLock::new(|| {
            let mut d = Database::new();
            d.load_system_fonts();
            d
        });
        if name == EMOJI {
            return Some((super::EMOJI, 0));
        }
        let id = FONTS.query(&Query { families: &[Family::Name(name)], ..Default::default() })?;
        FONTS.with_face_data(id, |data, i| (&*Box::leak(data.to_vec().into_boxed_slice()), i))
    }
}

fn first(names: &[&str]) -> Option<&'static [u8]> {
    names.iter().find_map(|n| system::font(n)).map(|f| f.0)
}

/// The font files for a family, most used first.
pub fn family_files(id: i64) -> Vec<&'static [u8]> {
    match id {
        1 => VIRGIL.to_vec(),
        2 | 9 => match first(system::ARIAL) {
            Some(f) => vec![f],
            None => NUNITO.to_vec(),
        },
        3 => match first(system::CODE) {
            Some(f) => vec![f],
            None => COMIC_SHANNS.to_vec(),
        },
        6 | 10 => NUNITO.to_vec(),
        7 => LILITA.to_vec(),
        8 => COMIC_SHANNS.to_vec(),
        _ => EXCALIFONT.to_vec(),
    }
}

/// Font metrics as listed in the web app: (ascender, descender, line height), in ems.
fn metrics(id: i64) -> (f64, f64, f64) {
    match id {
        6 => (1.011, -0.353, 1.25),
        7 => (0.923, -0.220, 1.15),
        8 => (0.750, -0.250, 1.25),
        2 => (1577.0 / 2048.0, -471.0 / 2048.0, 1.15),
        3 => (1900.0 / 2048.0, -480.0 / 2048.0, 1.2),
        9 => (1854.0 / 2048.0, -434.0 / 2048.0, 1.15),
        10 => (1021.0 / 2048.0, -287.0 / 2048.0, 1.25),
        _ => (0.886, -0.374, 1.25),
    }
}

pub fn default_line_height(id: i64) -> f64 {
    metrics(id).2
}

type Face = rustybuzz::Face<'static>;

#[derive(Default)]
struct Fonts {
    families: HashMap<i64, Vec<Rc<Face>>>,
    fallbacks: Vec<Option<Option<Rc<Face>>>>,
    lines: HashMap<(i64, String), Rc<Line>>,
}

struct Glyph {
    face: Rc<Face>,
    id: u16,
    x: f64,
    y: f64,
    scale: f64,
}

/// A shaped line, in ems.
struct Line {
    glyphs: Vec<Glyph>,
    width: f64,
}

thread_local! {
    static STATE: RefCell<Fonts> = RefCell::default();
}

impl Fonts {
    fn family(&mut self, id: i64) -> Vec<Rc<Face>> {
        self.families
            .entry(id)
            .or_insert_with(|| {
                family_files(id)
                    .into_iter()
                    .filter_map(|b| Face::from_slice(b, 0))
                    .map(Rc::new)
                    .collect()
            })
            .clone()
    }

    /// The font for a character, which may have to be shown as an emoji.
    fn face_for(&mut self, family: &[Rc<Face>], c: char, emoji: bool) -> Rc<Face> {
        if let Some(f) = family.iter().find(|f| f.glyph_index(c).is_some()).filter(|_| !emoji) {
            return f.clone();
        }
        self.fallbacks.resize(system::FALLBACKS.len(), None);
        // others have a few emoji too, which wouldn't go together
        let first = system::FALLBACKS.iter().position(|n| emoji && *n == system::EMOJI);
        for i in first.into_iter().chain(0..system::FALLBACKS.len()) {
            let name = system::FALLBACKS[i];
            let slot = self.fallbacks[i].get_or_insert_with(|| {
                system::font(name).and_then(|(b, i)| Face::from_slice(b, i)).map(Rc::new)
            });
            if let Some(f) = slot.as_ref().filter(|f| f.glyph_index(c).is_some()) {
                return f.clone();
            }
        }
        family[0].clone()
    }

    fn line(&mut self, id: i64, text: &str) -> Rc<Line> {
        let key = (id, text.to_string());
        if let Some(l) = self.lines.get(&key) {
            return l.clone();
        }
        if self.lines.len() > 4000 {
            self.lines.clear();
        }
        let l = Rc::new(self.shape(id, text));
        self.lines.insert(key, l.clone());
        l
    }

    fn shape(&mut self, id: i64, text: &str) -> Line {
        let family = self.family(id);
        let text = text.replace('\t', "        ");
        let mut out = Line { glyphs: vec![], width: 0.0 };
        let bidi = unicode_bidi::BidiInfo::new(&text, None);
        for para in &bidi.paragraphs {
            let (levels, runs) = bidi.visual_runs(para, para.range.clone());
            for run in runs {
                let rtl = levels[run.start].is_rtl();
                // split the run wherever another font has to step in
                let mut parts: Vec<(Rc<Face>, String)> = vec![];
                let mut before = ' ';
                let mut chars = text[run].chars().peekable();
                while let Some(c) = chars.next() {
                    // marks in the text say what's an emoji among older characters: ❤ and ❤️, 1 and 1️⃣
                    let marked = chars.peek() == Some(&'\u{fe0f}') || (before == '\u{200d}' && matches!(c, '\u{2600}'..='\u{27bf}'));
                    let emoji = !system::EMOJI.is_empty() && (('\u{1f000}'..'\u{20000}').contains(&c) || marked);
                    before = c;
                    let joins = matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe0f}' | '\u{20e3}' | '\u{e0020}'..='\u{e007f}');
                    match parts.last_mut() {
                        Some((_, s)) if joins => s.push(c),
                        // a space too, if the font has one
                        Some((f, s)) if c.is_whitespace() && f.glyph_index(c).is_some() => s.push(c),
                        last => {
                            let face = self.face_for(&family, c, emoji);
                            match last {
                                Some((f, s)) if Rc::ptr_eq(f, &face) => s.push(c),
                                _ => parts.push((face, c.into())),
                            }
                        }
                    }
                }
                if rtl {
                    parts.reverse();
                }
                for (face, s) in parts {
                    let mut buf = UnicodeBuffer::new();
                    buf.push_str(&s);
                    buf.guess_segment_properties();
                    buf.set_direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight });
                    let shaped = rustybuzz::shape(&face, &[], buf);
                    let scale = 1.0 / face.units_per_em() as f64;
                    for (g, p) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                        out.glyphs.push(Glyph {
                            face: face.clone(),
                            id: g.glyph_id as u16,
                            x: out.width + p.x_offset as f64 * scale,
                            y: -p.y_offset as f64 * scale,
                            scale,
                        });
                        out.width += p.x_advance as f64 * scale;
                    }
                }
            }
        }
        out
    }
}

pub fn line_width(font: i64, size: f64, text: &str) -> f64 {
    STATE.with_borrow_mut(|f| f.line(font, text).width) * size
}

/// Width and height of text that may span lines.
pub fn measure(font: i64, size: f64, line_height: f64, text: &str) -> (f64, f64) {
    let w = text.split('\n').map(|l| line_width(font, size, l)).fold(0.0, f64::max);
    (w, text.split('\n').count() as f64 * size * line_height)
}

/// Breaks text so that no line is wider than `max`. Explicit breaks are kept.
pub fn wrap(font: i64, size: f64, text: &str, max: f64) -> String {
    let width = |s: &str| line_width(font, size, s);
    let mut out: Vec<String> = vec![];
    for line in text.split('\n') {
        if width(line) <= max {
            out.push(line.into());
            continue;
        }
        let mut cur = String::new();
        for word in words(line) {
            let candidate = format!("{cur}{word}");
            if width(candidate.trim_end()) <= max {
                cur = candidate;
                continue;
            }
            if !cur.trim().is_empty() {
                out.push(cur.trim_end().into());
            }
            cur = String::new();
            if word.trim().is_empty() {
                continue;
            }
            // a word wider than the line is broken anywhere
            for c in word.chars() {
                cur.push(c);
                if cur.chars().count() > 1 && width(cur.trim_end()) > max {
                    cur.pop();
                    out.push(std::mem::take(&mut cur));
                    cur.push(c);
                }
            }
        }
        out.push(cur.trim_end().into());
    }
    out.join("\n")
}

/// Splits into pieces a line may break after: words, runs of spaces, CJK characters.
fn words(line: &str) -> Vec<String> {
    let cjk = |c: char| matches!(c as u32, 0x2e80..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xff00..=0xffef | 0x20000..=0x3ffff);
    let mut out: Vec<String> = vec![];
    let mut prev: Option<char> = None;
    for c in line.chars() {
        let new = match prev {
            None => true,
            Some(p) => p.is_whitespace() != c.is_whitespace() || cjk(c) || cjk(p) || p == '-',
        };
        match out.last_mut() {
            Some(w) if !new => w.push(c),
            _ => out.push(c.into()),
        }
        prev = Some(c);
    }
    out
}

/// Whether a line is read from right to left.
pub fn is_rtl(line: &str) -> bool {
    unicode_bidi::BidiInfo::new(line, None).paragraphs.first().is_some_and(|p| p.level.is_rtl())
}

/// Distance from the top of a line to its baseline.
pub fn baseline(font: i64, size: f64, line_height: f64) -> f64 {
    let (asc, desc, _) = metrics(font);
    let gap = (size * line_height - size * asc + size * desc) / 2.0;
    size * asc + gap
}

struct Pen<'a> {
    out: &'a mut Vec<PathOp>,
    x: f64,
    y: f64,
    k: f64,
}

impl Pen<'_> {
    fn p(&self, x: f32, y: f32) -> [f64; 2] {
        [self.x + x as f64 * self.k, self.y - y as f64 * self.k]
    }
}

impl ttf_parser::OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out.push(PathOp::M(self.p(x, y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.out.push(PathOp::L(self.p(x, y)));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.out.push(PathOp::Q(self.p(x1, y1), self.p(x, y)));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.out.push(PathOp::C(self.p(x1, y1), self.p(x2, y2), self.p(x, y)));
    }
    fn close(&mut self) {
        self.out.push(PathOp::Z);
    }
}

/// The outlines of a block of text of the given width, its top left at the origin.
pub fn outlines(font: i64, size: f64, line_height: f64, text: &str, align: &str, width: f64) -> Vec<PathOp> {
    let mut out = vec![];
    let base = baseline(font, size, line_height);
    STATE.with_borrow_mut(|f| {
        for (i, l) in text.split('\n').enumerate() {
            let line = f.line(font, l);
            let left = match align {
                "center" => (width - line.width * size) / 2.0,
                "right" => width - line.width * size,
                _ => 0.0,
            };
            let y = i as f64 * size * line_height + base;
            for g in &line.glyphs {
                let mut pen = Pen {
                    out: &mut out,
                    x: left + g.x * size,
                    y: y + g.y * size,
                    k: g.scale * size,
                };
                g.face.outline_glyph(ttf_parser::GlyphId(g.id), &mut pen);
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapping_fits_and_keeps_every_word() {
        let text = "the quick brown fox jumps over the lazy dog\nand averyveryverylongunbrokenword";
        for max in [40.0, 90.0, 200.0] {
            let w = wrap(5, 20.0, text, max);
            for l in w.split('\n') {
                assert!(line_width(5, 20.0, l) <= max, "{l:?} is too wide for {max}");
            }
            let strip = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            assert_eq!(strip(&w), strip(text));
        }
        assert_eq!(wrap(5, 20.0, "short", 500.0), "short");
    }

    #[test]
    fn missing_characters_come_from_system_fonts() {
        for s in ["مرحبا", "漢字", "🙂"] {
            assert!(!outlines(5, 20.0, 1.25, s, "left", 0.0).is_empty(), "{s} has no outlines");
        }
    }

    /// Several characters can be one emoji.
    #[cfg(not(windows))]
    #[test]
    fn emoji_are_whole() {
        let one = line_width(5, 20.0, "🙂");
        for s in ["🫠", "👩\u{200d}💻", "👨\u{200d}👩\u{200d}👧\u{200d}👦", "👍🏽", "❤\u{fe0f}", "❤\u{fe0f}\u{200d}🔥", "🏃\u{200d}♀\u{fe0f}", "🇫🇷", "1\u{fe0f}\u{20e3}"] {
            assert!(STATE.with_borrow_mut(|f| f.line(5, s).glyphs.iter().all(|g| g.id != 0)), "{s}");
            assert_eq!(line_width(5, 20.0, s), one, "{s}");
        }
        // without the mark it's a character like others
        assert!(line_width(5, 20.0, "1") < one / 2.0);
    }

    /// The fonts are in parts, and not all of them have a space.
    #[test]
    fn spaces_are_never_boxes() {
        let mut bad = vec![];
        for font in [1, 2, 3, 5, 6, 7, 8] {
            for s in ["A cell", "Привет мир", "zażółć gęślą ł a", "Ă b", "đi đâu", "₫ 5", "Ελλάδα και", "مرحبا بك", "漢字 です"] {
                if STATE.with_borrow_mut(|f| f.line(font, s).glyphs.iter().any(|g| g.id == 0)) {
                    bad.push((font, s));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn arabic_letters_join() {
        // joined letters are shaped to other, narrower glyphs than isolated ones
        let joined = line_width(5, 20.0, "ببب");
        let apart = 3.0 * line_width(5, 20.0, "ب");
        assert!(joined < apart * 0.9, "{joined} vs {apart}");
    }
}
