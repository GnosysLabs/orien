//! Draws a recap card: Orien's rising sun with one ray for each day, longer
//! when more happened that day, over a few words and numbers.
//!
//! It knows nothing of accounts or the database: recap.rs works out what a
//! card says. The words are set in Jost, the typeface of Orien's name, which
//! has Latin (not Vietnamese) and Cyrillic letters. `covers` says whether it
//! can write a text, so nobody's name comes out as empty boxes.

use std::sync::LazyLock;

use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, RadialGradient, Rect, Shader,
    SpreadMode, Stroke, Transform,
};
use ttf_parser::{Face, OutlineBuilder, Tag};

pub const WIDTH: u32 = 1080;
pub const HEIGHT: u32 = 1350;

const INK: [u8; 3] = [0xec, 0xec, 0xf1];
const DIM: [u8; 3] = [0xa3, 0xa3, 0xb3];
const DOT: [u8; 3] = [0x4a, 0x4a, 0x5c];
/// Orien's pearl, from the first ray to the last.
const PEARL: [(f32, [u8; 3]); 5] =
    [(0.0, [0xf4, 0xb6, 0xd4]), (0.25, [0xb8, 0xc7, 0xff]), (0.48, [0xd3, 0xb6, 0xff]), (0.72, [0xa6, 0xea, 0xd6]), (1.0, [0xf9, 0xdd, 0xa4])];

/// The card's side margins, and how wide its words may run.
const LEFT: f32 = 75.0;
const RIGHT: f32 = 1005.0;
/// The sun: its middle, on the horizon, and where its rays start.
const SUN: (f32, f32) = (540.0, 655.0);
const SUN_RADIUS: f32 = 196.0;
const RAYS_FROM: f32 = 239.0;
/// The shortest and longest a ray can be.
const RAY: (f32, f32) = (12.0, 218.0);

/// What a card says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// Top right, under the year.
    pub label: String,
    pub year: String,
    /// The first and last day, at the ends of the horizon.
    pub ends: (String, String),
    /// How much happened on each day; nothing at 0. Only their sizes beside
    /// each other show.
    pub days: Vec<f64>,
    pub headline: String,
    pub line: String,
    /// Up to three facts: what, and how much.
    pub facts: Vec<(String, String)>,
    /// The best post: its words, if they can be written, and how it did.
    pub post: Option<(Option<String>, String)>,
}

static JOST: &[u8] = include_bytes!("../../../../apps/wallet/ui/fonts/Jost.ttf");

/// Jost at each weight the card uses.
struct Faces {
    medium: Face<'static>,
    semibold: Face<'static>,
    bold: Face<'static>,
    heavy: Face<'static>,
}

static FACES: LazyLock<Faces> = LazyLock::new(|| {
    let at = |weight: f32| {
        let mut face = Face::parse(JOST, 0).expect("the font is part of the program");
        face.set_variation(Tag::from_bytes(b"wght"), weight).expect("the font has weights");
        face
    };
    Faces { medium: at(500.0), semibold: at(600.0), bold: at(700.0), heavy: at(800.0) }
});

/// Whether the card can write all of `text`.
pub fn covers(text: &str) -> bool {
    text.chars().all(|c| FACES.medium.glyph_index(c).is_some())
}

/// A glyph's outline, put where it goes on the card.
struct Pen<'a> {
    path: &'a mut PathBuilder,
    x: f32,
    y: f32,
    scale: f32,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
}

impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.at(x1, y1), self.at(x, y));
        self.path.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2), (x, y)) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.path.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

/// How words are set: the face, their size and the space added after each
/// letter, in ems.
#[derive(Clone, Copy)]
struct Type<'a> {
    face: &'a Face<'static>,
    size: f32,
    spacing: f32,
}

impl Type<'_> {
    fn scale(&self) -> f32 {
        self.size / f32::from(self.face.units_per_em())
    }

    fn advance(&self, c: char) -> f32 {
        let glyph = self.face.glyph_index(c).unwrap_or_default();
        f32::from(self.face.glyph_hor_advance(glyph).unwrap_or(0)) * self.scale() + self.spacing * self.size
    }

    fn width(&self, text: &str) -> f32 {
        text.chars().map(|c| self.advance(c)).sum::<f32>() - if text.is_empty() { 0.0 } else { self.spacing * self.size }
    }

    /// The same type, small enough for `text` to fit in `most`.
    fn fitting(mut self, text: &str, most: f32) -> Self {
        let width = self.width(text);
        if width > most {
            self.size *= most / width;
        }
        self
    }

    /// `text`, or as much of it as fits in `most`, with an ellipsis.
    fn cut(&self, text: &str, most: f32) -> String {
        if self.width(text) <= most {
            return text.to_string();
        }
        let mut kept = String::new();
        for c in text.chars() {
            if self.width(&format!("{kept}{c}…")) > most {
                break;
            }
            kept.push(c);
        }
        format!("{}…", kept.trim_end_matches([' ', ',', '.', ';', ':']))
    }

    fn path(&self, text: &str, x: f32, y: f32) -> Option<Path> {
        let mut path = PathBuilder::new();
        let mut x = x;
        for c in text.chars() {
            if let Some(glyph) = self.face.glyph_index(c) {
                self.face.outline_glyph(glyph, &mut Pen { path: &mut path, x, y, scale: self.scale() });
            }
            x += self.advance(c);
        }
        path.finish()
    }
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Middle,
    Right,
}

fn solid(rgb: [u8; 3]) -> Shader<'static> {
    Shader::SolidColor(Color::from_rgba8(rgb[0], rgb[1], rgb[2], 255))
}

fn stops() -> Vec<GradientStop> {
    PEARL.iter().map(|(at, c)| GradientStop::new(*at, Color::from_rgba8(c[0], c[1], c[2], 255))).collect()
}

/// The pearl gradient, from one point to another.
fn pearl(from: (f32, f32), to: (f32, f32)) -> Shader<'static> {
    LinearGradient::new(Point::from_xy(from.0, from.1), Point::from_xy(to.0, to.1), stops(), SpreadMode::Pad, Transform::identity())
        .expect("two different points")
}

fn paint(shader: Shader<'static>) -> Paint<'static> {
    Paint { shader, anti_alias: true, ..Paint::default() }
}

struct Sheet(Pixmap);

impl Sheet {
    fn fill(&mut self, path: &Path, shader: Shader<'static>) {
        self.0.fill_path(path, &paint(shader), FillRule::Winding, Transform::identity(), None);
    }

    fn text(&mut self, text: &str, at: (f32, f32), side: Side, set: Type, color: [u8; 3]) {
        let x = match side {
            Side::Left => at.0,
            Side::Middle => at.0 - set.width(text) / 2.0,
            Side::Right => at.0 - set.width(text),
        };
        if let Some(path) = set.path(text, x, at.1) {
            self.fill(&path, solid(color));
        }
    }

    /// A line with round ends.
    fn bar(&mut self, from: (f32, f32), to: (f32, f32), thick: f32, shader: Shader<'static>) {
        let mut path = PathBuilder::new();
        path.move_to(from.0, from.1);
        path.line_to(to.0, to.1);
        let stroke = Stroke { width: thick, line_cap: LineCap::Round, ..Stroke::default() };
        if let Some(path) = path.finish() {
            self.0.stroke_path(&path, &paint(shader), &stroke, Transform::identity(), None);
        }
    }

    /// Half a disc sitting on `y`.
    fn dome(&mut self, x: f32, y: f32, radius: f32, shader: Shader<'static>) {
        // How far a curve's handles reach to follow a quarter of a circle.
        let k = radius * 0.552_284_8;
        let mut path = PathBuilder::new();
        path.move_to(x - radius, y);
        path.cubic_to(x - radius, y - k, x - k, y - radius, x, y - radius);
        path.cubic_to(x + k, y - radius, x + radius, y - k, x + radius, y);
        path.close();
        if let Some(path) = path.finish() {
            self.fill(&path, shader);
        }
    }

    /// Orien's mark (apps/wallet/ui/mark.svg), `size` wide.
    fn mark(&mut self, x: f32, y: f32, size: f32) {
        let k = size / 360.0;
        let at = |px: f32, py: f32| (x + (px - 76.0) * k, y + (py - 74.0) * k);
        let shade = || pearl(at(76.0, 74.0), at(436.0, 442.0));
        for turn in [-44.0f32, 0.0, 44.0] {
            let (sin, cos) = turn.to_radians().sin_cos();
            // Its rays run from 18 inside each end, their round caps the rest.
            let point = |r: f32| at(257.0 + r * sin, 298.0 - r * cos);
            self.bar(point(206.0), point(176.0), 36.0 * k, shade());
        }
        let (cx, cy) = at(256.0, 298.0);
        self.dome(cx, cy, 118.0 * k, shade());
        self.bar(at(96.0, 358.0), at(416.0, 358.0), 40.0 * k, shade());
        self.bar(at(174.0, 424.0), at(338.0, 424.0), 36.0 * k, shade());
    }

    /// The sun, its rays and the horizon.
    fn sunrise(&mut self, days: &[f64]) {
        let sweep = || pearl((110.0, 0.0), (970.0, 0.0));
        let most = days.iter().copied().fold(0.0, f64::max);
        for (day, amount) in days.iter().enumerate() {
            let turn = ((day as f32 + 0.5) / days.len() as f32 * 180.0 - 90.0).to_radians();
            let point = |r: f32| (SUN.0 + r * turn.sin(), SUN.1 - r * turn.cos());
            if *amount > 0.0 {
                let long = RAY.0 + (RAY.1 - RAY.0) * (amount / most) as f32;
                self.bar(point(RAYS_FROM), point(RAYS_FROM + long), 14.0, sweep());
            } else {
                let (x, y) = point(RAYS_FROM);
                if let Some(dot) = PathBuilder::from_circle(x, y, 5.0) {
                    self.fill(&dot, solid(DOT));
                }
            }
        }
        let across = || pearl((80.0, 150.0), (1000.0, 760.0));
        self.dome(SUN.0, SUN.1, SUN_RADIUS, across());
        self.bar((LEFT + 13.0, 696.0), (RIGHT - 13.0, 696.0), 26.0, across());
        self.bar((301.0, 744.0), (779.0, 744.0), 22.0, across());
    }
}

/// A rectangle with round corners.
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let k = r * 0.447_715_2;
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.cubic_to(x + w - k, y, x + w, y + k, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.cubic_to(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.cubic_to(x + k, y + h, x, y + h - k, x, y + h - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + k, x + k, y, x + r, y);
    p.close();
    p.finish()
}

/// The card's pixels: red, green and blue, row by row.
pub fn draw(card: &Card) -> Vec<u8> {
    let faces = &*FACES;
    let set = |face, size| Type { face, size, spacing: 0.0 };
    let mut sheet = Sheet(Pixmap::new(WIDTH, HEIGHT).expect("a card has a size"));
    sheet.0.fill(Color::from_rgba8(0x0b, 0x0b, 0x0f, 255));
    let middle = Point::from_xy(540.0, 621.0);
    if let (Some(glow), Some(all)) = (
        RadialGradient::new(
            middle,
            0.0,
            middle,
            800.0,
            vec![GradientStop::new(0.0, Color::from_rgba8(0x26, 0x26, 0x33, 255)), GradientStop::new(1.0, Color::from_rgba8(0x0b, 0x0b, 0x0f, 255))],
            SpreadMode::Pad,
            Transform::identity(),
        ),
        Rect::from_xywh(0.0, 0.0, WIDTH as f32, HEIGHT as f32),
    ) {
        sheet.0.fill_rect(all, &paint(glow), Transform::identity(), None);
    }

    sheet.mark(LEFT, 52.0, 56.0);
    // Orien's name as its wordmark sets it: weight 800, 0.14 em apart.
    sheet.text("ORIEN", (146.0, 100.0), Side::Left, Type { face: &faces.heavy, size: 58.0, spacing: 0.14 }, INK);
    sheet.text(&card.year, (RIGHT, 97.0), Side::Right, set(&faces.semibold, 46.0), INK);
    sheet.text(&card.label, (RIGHT, 137.0), Side::Right, set(&faces.medium, 28.0), DIM);

    sheet.sunrise(&card.days);
    sheet.text(&card.ends.0, (LEFT, 756.0), Side::Left, set(&faces.medium, 30.0), DIM);
    sheet.text(&card.ends.1, (RIGHT, 756.0), Side::Right, set(&faces.medium, 30.0), DIM);

    // Without a post, the rest spreads out into its place.
    let (down, further) = if card.post.is_some() { (0.0, 0.0) } else { (56.0, 90.0) };
    let wide = RIGHT - LEFT;
    let big = set(&faces.bold, 138.0).fitting(&card.headline, wide);
    sheet.text(&card.headline, (540.0, 892.0 + down), Side::Middle, big, INK);
    let line = set(&faces.medium, 36.0).fitting(&card.line, wide);
    sheet.text(&card.line, (540.0, 970.0 + down), Side::Middle, line, DIM);

    let places: &[(f32, Side)] = match card.facts.len() {
        1 => &[(540.0, Side::Middle)],
        2 => &[(LEFT, Side::Left), (RIGHT, Side::Right)],
        _ => &[(LEFT, Side::Left), (540.0, Side::Middle), (RIGHT, Side::Right)],
    };
    // The middle one is a name (a crew's); the ones beside it are short.
    for ((what, much), (x, side)) in card.facts.iter().zip(places) {
        sheet.text(what, (*x, 1048.0 + further), *side, set(&faces.medium, 30.0), DIM);
        let value = set(&faces.semibold, 45.0).fitting(much, if matches!(side, Side::Middle) { 440.0 } else { 230.0 });
        sheet.text(much, (*x, 1100.0 + further), *side, value, INK);
    }

    if let Some((words, did)) = &card.post {
        if let Some(panel) = rounded(LEFT, 1158.0, wide, 146.0, 26.0) {
            sheet.fill(&panel, Shader::SolidColor(Color::from_rgba8(255, 255, 255, 18)));
        }
        let quote = set(&faces.medium, 37.0);
        let first = match words {
            Some(words) => format!("“{}”", quote.cut(words, wide - 70.0 - quote.width("“”"))),
            None => "Best post".to_string(),
        };
        sheet.text(&first, (LEFT + 35.0, 1216.0), Side::Left, quote, INK);
        let below = if words.is_some() { format!("Best post: {did}") } else { did.clone() };
        sheet.text(&below, (LEFT + 35.0, 1268.0), Side::Left, set(&faces.medium, 30.0).fitting(&below, wide - 70.0), DIM);
    }

    // Everything under it is opaque, so each pixel is its plain colour.
    sheet.0.pixels().iter().flat_map(|p| [p.red(), p.green(), p.blue()]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> Card {
        Card {
            label: "Year one".into(),
            year: "2026".into(),
            ends: ("Nov 14".into(), "Dec 31".into()),
            days: (0..48).map(|d| f64::from(d % 7)).collect(),
            headline: "1,234 ORN".into(),
            line: "mined by Sam in year one".into(),
            facts: vec![("Longest streak".into(), "123 hours".into())],
            post: Some((Some("Rig number three is finally quiet.".into()), "12 people reacted".into())),
        }
    }

    fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
        let at = ((y * WIDTH + x) * 3) as usize;
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    }

    #[test]
    fn a_card_is_the_whole_size_with_its_sun_up() {
        let pixels = draw(&card());
        assert_eq!(pixels.len(), (WIDTH * HEIGHT * 3) as usize);
        assert!(pixel(&pixels, 540, 560).iter().all(|c| *c > 0x90), "the sun is bright");
        assert!(pixel(&pixels, 5, 5).iter().all(|c| *c < 0x30), "the corner is dark");
    }

    #[test]
    fn a_day_with_more_has_a_longer_ray_and_an_empty_one_has_none() {
        // The two middle days, either side of straight up.
        let lit = |days: Vec<f64>| {
            let pixels = draw(&Card { days, ..card() });
            (180..440).filter(|y| (500..580).any(|x| pixel(&pixels, x, *y).iter().all(|c| *c > 0x90))).count()
        };
        let one = |amount: f64| (0..48).map(|d| if d == 0 { 10.0 } else if d == 23 { amount } else { 0.0 }).collect::<Vec<_>>();
        assert_eq!(lit(one(0.0)), 0);
        assert!(lit(one(2.0)) > 20);
        assert!(lit(one(10.0)) > lit(one(2.0)) + 80);
    }

    #[test]
    fn a_member_nothing_is_known_of_still_gets_a_drawing() {
        draw(&Card { days: vec![0.0; 48], ..Card::default() });
        draw(&Card::default());
    }

    #[test]
    fn it_says_which_names_it_can_write() {
        assert!(covers("Çağrı Şimşek, Мария & Zoë-Łukasz “ok” 1,234…"));
        assert!(!covers("小明"));
        assert!(!covers("Nguyễn"));
        assert!(!covers("gm 🌅"));
    }

    #[test]
    fn long_words_are_cut_and_long_names_shrink() {
        let set = Type { face: &FACES.medium, size: 37.0, spacing: 0.0 };
        let cut = set.cut(&"mining all night ".repeat(20), 800.0);
        assert!(cut.ends_with('…') && set.width(&cut) <= 800.0);
        assert_eq!(set.cut("short", 800.0), "short");
        let name = "W".repeat(60);
        assert!(set.fitting(&name, 900.0).width(&name) <= 900.5);
    }
}
