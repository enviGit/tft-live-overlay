//! Reads the gold and the round by the shape of their digits. The text
//! recognition of Windows skips short numbers such as 11, and it costs far
//! more. The shapes in `data/digits.txt` are averages over a recorded match.

use std::sync::LazyLock;

use crate::screen::Image;

/// Digits are compared on a grid of this size.
const COLUMNS: usize = 10;
const ROWS: usize = 14;
/// Brightness that separates text from what is behind it. All are tried,
/// because the game darkens its interface behind a menu.
const LEVELS: [u8; 7] = [170, 140, 115, 92, 74, 58, 45];
/// How alike a shape and a digit have to be, and how much more than the next.
const MIN_SCORE: f32 = 0.70;
const MIN_LEAD: f32 = 0.04;
const MIN_CONTRAST: f32 = 25.0;
/// Weight of the proportions against the shape.
const PROPORTION: f32 = 0.35;

struct Template {
    /// Mean 0 and length 1.
    cells: [f32; COLUMNS * ROWS],
    /// Width divided by height.
    ratio: f32,
}

static TEMPLATES: LazyLock<Vec<Template>> = LazyLock::new(|| {
    let text = include_str!("../data/digits.txt");
    let lines: Vec<&str> = text.lines().collect();
    let digits = lines.as_chunks::<{ ROWS + 1 }>().0;
    digits
        .iter()
        .map(|digit| {
            let ratio = digit[0].split(' ').nth(1).and_then(|r| r.parse().ok());
            let mut cells = [0.0; COLUMNS * ROWS];
            let shades = digit[1..].iter().flat_map(|row| row.chars());
            for (cell, shade) in cells.iter_mut().zip(shades) {
                *cell = shade.to_digit(16).unwrap_or(0) as f32;
            }
            normalize(&mut cells);
            Template {
                cells,
                ratio: ratio.unwrap_or(0.7),
            }
        })
        .collect()
});

fn normalize(cells: &mut [f32]) {
    let mean = cells.iter().sum::<f32>() / cells.len() as f32;
    cells.iter_mut().for_each(|cell| *cell -= mean);
    let length = cells.iter().map(|cell| cell * cell).sum::<f32>().sqrt();
    cells.iter_mut().for_each(|cell| *cell /= length + 1e-6);
}

/// The darkest channel of each pixel: white text stays bright, colours do not.
struct Plane {
    width: usize,
    height: usize,
    values: Vec<u8>,
}

impl Plane {
    fn new(image: &Image) -> Self {
        let pixels = image.pixels.as_chunks::<4>().0.iter();
        Self {
            width: image.width as usize,
            height: image.height as usize,
            values: pixels.map(|p| p[0].min(p[1]).min(p[2])).collect(),
        }
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        f32::from(self.values[y * self.width + x])
    }

    /// Between the middles of four pixels.
    fn between(&self, x: f32, y: f32) -> f32 {
        let x = (x - 0.5).clamp(0.0, self.width as f32 - 1.001);
        let y = (y - 0.5).clamp(0.0, self.height as f32 - 1.001);
        let (column, row) = (x as usize, y as usize);
        let (right, down) = (x.fract(), y.fract());
        let across =
            |row: usize| self.at(column, row) * (1.0 - right) + self.at(column + 1, row) * right;
        across(row) * (1.0 - down) + across(row + 1) * down
    }

    /// The boxes around connected pixels that are brighter than `level`: left,
    /// top, and behind the last column and row.
    fn shapes(&self, level: u8) -> Vec<[usize; 4]> {
        let mut seen = vec![false; self.values.len()];
        let mut found = Vec::new();
        let mut next = Vec::new();
        for start in 0..self.values.len() {
            if seen[start] || self.values[start] <= level {
                continue;
            }
            seen[start] = true;
            next.push(start);
            let mut shape = [usize::MAX, usize::MAX, 0, 0];
            while let Some(at) = next.pop() {
                let (x, y) = (at % self.width, at / self.width);
                shape = [
                    shape[0].min(x),
                    shape[1].min(y),
                    shape[2].max(x + 1),
                    shape[3].max(y + 1),
                ];
                for row in y.saturating_sub(1)..(y + 2).min(self.height) {
                    for column in x.saturating_sub(1)..(x + 2).min(self.width) {
                        let other = row * self.width + column;
                        if !seen[other] && self.values[other] > level {
                            seen[other] = true;
                            next.push(other);
                        }
                    }
                }
            }
            found.push(shape);
        }
        found
    }
}

/// A place in pixels, exact to a part of one.
#[derive(Clone, Copy, Debug)]
struct Place {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Place {
    fn width(&self) -> f32 {
        self.right - self.left
    }

    fn height(&self) -> f32 {
        self.bottom - self.top
    }

    /// On the same line, with letters of the same size.
    fn is_level(&self, other: &Self) -> bool {
        let most = 0.2 * self.height();
        (self.top - other.top).abs() < most && (self.bottom - other.bottom).abs() < most
    }
}

#[derive(Clone, Copy, Debug)]
struct Glyph {
    /// None is a dash.
    digit: Option<u8>,
    score: f32,
    at: Place,
}

/// Finds the edges of a shape where the brightness is halfway between the text
/// and its surroundings. Returns both of them as well.
fn refine(plane: &Plane, [left, top, right, bottom]: [usize; 4]) -> (Place, f32, f32) {
    let mut inside: Vec<u8> = (top..bottom)
        .flat_map(|y| &plane.values[y * plane.width + left..y * plane.width + right])
        .copied()
        .collect();
    inside.sort_unstable();
    let bright = f32::from(inside[inside.len() - (inside.len() / 8).max(1)]);
    let mut ring: Vec<u8> = Vec::new();
    let (columns, rows) = (left - 1..right + 1, top - 1..bottom + 1);
    for x in columns {
        ring.push(plane.values[(top - 1) * plane.width + x]);
        ring.push(plane.values[bottom * plane.width + x]);
    }
    for y in rows {
        ring.push(plane.values[y * plane.width + left - 1]);
        ring.push(plane.values[y * plane.width + right]);
    }
    ring.sort_unstable();
    let dark = f32::from(ring[ring.len() / 4]);
    let half = (bright + dark) / 2.0;

    // The brightest pixel of each column and row, with one more at the ends.
    let column = |x: usize| (top..bottom).map(|y| plane.at(x, y)).fold(0.0, f32::max);
    let row = |y: usize| (left..right).map(|x| plane.at(x, y)).fold(0.0, f32::max);
    let across: Vec<f32> = (left - 1..right + 1).map(column).collect();
    let down: Vec<f32> = (top - 1..bottom + 1).map(row).collect();
    // From the brightest place outwards. Never past the end of the shape: the
    // next digit may be close.
    let ends = |line: &[f32]| {
        let last = line.len() - 2;
        let peak = (1..=last).fold(1, |best, at| if line[at] > line[best] { at } else { best });
        let edge = |step: isize, end: usize| {
            let mut at = peak;
            while at != end && line[at.wrapping_add_signed(step)] >= half {
                at = at.wrapping_add_signed(step);
            }
            let (inner, outer) = (line[at], line[at.wrapping_add_signed(step)]);
            let part = if outer >= half {
                0.5
            } else {
                (inner - half) / (inner - outer + 1e-6)
            };
            at as f32 - 0.5 + step as f32 * part
        };
        (edge(-1, 1), edge(1, last))
    };
    let ((x0, x1), (y0, y1)) = (ends(&across), ends(&down));
    let place = Place {
        left: left as f32 + x0,
        top: top as f32 + y0,
        right: left as f32 + x1,
        bottom: top as f32 + y1,
    };
    (place, dark, bright)
}

/// The digit that looks most like the shape, with its score.
fn classify(plane: &Plane, at: &Place, dark: f32, bright: f32) -> Option<(u8, f32)> {
    let mut cells = [0.0; COLUMNS * ROWS];
    for (index, cell) in cells.iter_mut().enumerate() {
        let part = |place: usize, of: usize| (place as f32 + 0.5) / of as f32;
        let x = at.left + part(index % COLUMNS, COLUMNS) * at.width();
        let y = at.top + part(index / COLUMNS, ROWS) * at.height();
        *cell = ((plane.between(x, y) - dark) / (bright - dark)).clamp(0.0, 1.0);
    }
    normalize(&mut cells);
    let ratio = at.width() / at.height();
    let (mut best, mut second) = ((0, f32::MIN), f32::MIN);
    for (digit, template) in TEMPLATES.iter().enumerate() {
        let alike: f32 = cells.iter().zip(&template.cells).map(|(a, b)| a * b).sum();
        let score = alike - PROPORTION * (ratio / template.ratio).ln().abs();
        if score > best.1 {
            second = best.1;
            best = (digit as u8, score);
        } else {
            second = second.max(score);
        }
    }
    (best.1 >= MIN_SCORE && best.1 - second >= MIN_LEAD).then_some(best)
}

/// All digits and dashes for digits of about this height, from left to right.
fn glyphs(plane: &Plane, height: f32) -> Vec<Glyph> {
    let mut found = Vec::new();
    for level in LEVELS {
        for shape in plane.shapes(level) {
            let [left, top, right, bottom] = shape;
            let (wide, tall) = ((right - left) as f32, (bottom - top) as f32);
            let whole = left > 0 && top > 0 && right < plane.width && bottom < plane.height;
            if !whole || wide.max(tall) > 1.6 * height || tall < 0.1 * height || wide < 0.2 * height
            {
                continue;
            }
            let (at, dark, bright) = refine(plane, shape);
            if bright - dark < MIN_CONTRAST {
                continue;
            }
            let (wide, tall) = (at.width() / height, at.height() / height);
            if (0.72..=1.38).contains(&tall) && (0.25..=1.05).contains(&(wide / tall)) {
                if let Some((digit, score)) = classify(plane, &at, dark, bright) {
                    found.push(Glyph {
                        digit: Some(digit),
                        score,
                        at,
                    });
                }
            } else if (0.1..=0.36).contains(&tall) && (0.3..=0.75).contains(&wide) {
                found.push(Glyph {
                    digit: None,
                    score: MIN_SCORE,
                    at,
                });
            }
        }
    }
    // The same shape shows up at several levels. The clearest one counts.
    found.sort_by(|a: &Glyph, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Glyph> = Vec::new();
    for glyph in found {
        let covers = |other: &Glyph| {
            let (a, b) = (&glyph.at, &other.at);
            let common = a.right.min(b.right) - a.left.max(b.left);
            let beside = common <= 0.3 * a.width().min(b.width());
            let apart = a.top >= b.bottom || b.top >= a.bottom;
            !beside && !apart
        };
        if !kept.iter().any(covers) {
            kept.push(glyph);
        }
    }
    kept.sort_by(|a, b| a.at.left.total_cmp(&b.at.left));
    kept
}

/// The digits that follow each other from the start of `glyphs`.
fn number(glyphs: &[Glyph]) -> &[Glyph] {
    let follows = |[one, next]: &[Glyph; 2]| {
        let gap = next.at.left - one.at.right;
        next.digit.is_some() && one.at.is_level(&next.at) && gap < 0.6 * one.at.height()
    };
    let more = glyphs.array_windows::<2>().take_while(|two| follows(two));
    &glyphs[..=more.count()]
}

fn value(number: &[Glyph]) -> u32 {
    let digits = number.iter().filter_map(|glyph| glyph.digit);
    digits.fold(0, |sum, digit| (sum * 10 + u32::from(digit)).min(9999))
}

/// Whether the coin stands in front of a number: tan, unlike flames and gems.
fn has_coin(image: &Image, number: &Place) -> bool {
    let height = number.height();
    let columns = (number.left - 1.55 * height).max(0.0) as usize
        ..(number.left - 0.25 * height).max(0.0) as usize;
    let rows = number.top as usize..(number.bottom.ceil() as usize).min(image.height as usize);
    let all = columns.len() * rows.len();
    let mut tan = 0;
    for row in rows {
        for column in columns.clone() {
            let start = (row * image.width as usize + column) * 4;
            let [b, g, r] = [0, 1, 2].map(|at| f32::from(image.pixels[start + at]));
            let (g, b) = (g / r.max(1.0), b / r.max(1.0));
            tan += usize::from(r > 60.0 && (0.68..0.95).contains(&g) && (0.35..0.75).contains(&b));
        }
    }
    all > 0 && tan * 10 > all * 3
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gold {
    pub value: u32,
    /// Middle of the coin and the number together, in pixels.
    pub middle: f32,
    /// Of the text.
    pub bright: u8,
}

/// The number behind the coin. `height` is about the height of a digit.
pub fn gold(image: &Image, height: f32) -> Option<Gold> {
    let glyphs = glyphs(&Plane::new(image), height);
    let digits: Vec<Glyph> = glyphs.into_iter().filter(|g| g.digit.is_some()).collect();
    let mut rest = &digits[..];
    while !rest.is_empty() {
        let digits = number(rest);
        let (first, last) = (&digits[0].at, &digits[digits.len() - 1].at);
        if digits.len() <= 3 && has_coin(image, first) {
            return Some(Gold {
                value: value(digits),
                middle: (first.left - 1.45 * first.height() + last.right) / 2.0,
                bright: brightness(image, first, last.right),
            });
        }
        rest = &rest[digits.len()..];
    }
    None
}

/// A short number that stands alone, such as that of the free rerolls.
pub fn count(image: &Image, height: f32) -> Option<u32> {
    let glyphs = glyphs(&Plane::new(image), height);
    let digits: Vec<Glyph> = glyphs.into_iter().filter(|g| g.digit.is_some()).collect();
    if digits.is_empty() {
        return None;
    }
    let digits = number(&digits);
    (digits.len() <= 2).then(|| value(digits))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub stage: u8,
    pub round: u8,
    /// Of the text. A menu over the game darkens it.
    pub bright: u8,
}

/// Finds "3-2", wherever it is in the picture.
pub fn stage(image: &Image, height: f32) -> Option<Stage> {
    let glyphs = glyphs(&Plane::new(image), height);
    for (at, [first, dash, next]) in glyphs.array_windows::<3>().enumerate() {
        let (Some(stage), None, Some(_)) = (first.digit, dash.digit, next.digit) else {
            continue;
        };
        let tall = first.at.height();
        let middle = (dash.at.top + dash.at.bottom) / 2.0 - first.at.top;
        let gaps = [dash.at.left - first.at.right, next.at.left - dash.at.right];
        if stage == 0
            || !first.at.is_level(&next.at)
            || !(0.4 * tall..0.85 * tall).contains(&middle)
            || gaps.iter().any(|gap| *gap > 0.55 * tall)
        {
            continue;
        }
        let digits = number(&glyphs[at + 2..]);
        let round = value(digits);
        // Tocker's Trials goes up to 3-10.
        if (1..=10).contains(&round) {
            let end = digits[digits.len() - 1].at.right;
            return Some(Stage {
                stage,
                round: round as u8,
                bright: brightness(image, &first.at, end),
            });
        }
    }
    None
}

/// The brightest pixels from the first digit to `right`.
fn brightness(image: &Image, first: &Place, right: f32) -> u8 {
    let columns = first.left as usize..(right as usize).min(image.width as usize);
    let mut all = Vec::new();
    for row in first.top as usize..(first.bottom as usize).min(image.height as usize) {
        for column in columns.clone() {
            let start = (row * image.width as usize + column) * 4;
            let pixel = &image.pixels[start..start + 3];
            all.push(pixel.iter().copied().max().unwrap_or(0));
        }
    }
    all.sort_unstable();
    let from_top = columns.len().max(1).min(all.len());
    all.get(all.len() - from_top).copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Sample {
        /// "g11" is gold, "r3-2" a round, "p0" the price of new cards and "f8"
        /// how many of them are free.
        label: String,
        height: f32,
        image: Image,
    }

    /// Small parts of recorded games: Tocker's Trials with 1080 lines, a ranked
    /// match with 819, and a round behind a choice of augments.
    fn samples() -> Vec<Sample> {
        let mut rest = &include_bytes!("../tests/digits.bin")[..];
        let mut samples = Vec::new();
        while let Some((label, more)) = rest.split_at_checked(8) {
            if label.is_empty() {
                break;
            }
            let (width, tall) = (usize::from(more[0]), usize::from(more[1]));
            let (pixels, next) = more[3..].split_at(width * tall * 3);
            let label = String::from_utf8_lossy(label);
            samples.push(Sample {
                label: label.trim_end_matches('\0').to_owned(),
                height: f32::from(more[2]) / 10.0,
                image: Image {
                    width: width as u32,
                    height: tall as u32,
                    pixels: pixels
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .flat_map(|[r, g, b]| [*b, *g, *r, 255])
                        .collect(),
                },
            });
            rest = next;
        }
        samples
    }

    #[test]
    fn numbers_of_recorded_games_are_read() {
        let samples = samples();
        assert_eq!(samples.len(), 22);
        for Sample {
            label,
            height,
            image,
        } in &samples
        {
            let (kind, text) = label.split_at(1);
            if kind == "f" || kind == "p" {
                let count = count(image, *height).map(|count| count.to_string());
                assert_eq!(count.as_deref(), Some(text), "{label}");
                continue;
            }
            let (gold, stage) = (gold(image, *height), stage(image, *height));
            if kind == "g" {
                let gold = gold.unwrap_or_else(|| panic!("{label} not seen"));
                assert_eq!((gold.value.to_string(), stage), (text.into(), None));
                assert!(gold.bright > 180, "{label}: {}", gold.bright);
            } else {
                let stage = stage.unwrap_or_else(|| panic!("{label} not seen"));
                assert_eq!(format!("{}-{}", stage.stage, stage.round), text);
                assert_eq!(gold, None, "{label}");
            }
        }
    }

    #[test]
    fn a_menu_over_the_game_darkens_the_round() {
        let bright: Vec<u8> = samples()
            .iter()
            .filter(|sample| sample.label.starts_with('r'))
            .filter_map(|sample| Some(stage(&sample.image, sample.height)?.bright))
            .collect();
        // One in the middle of the change, one behind the open choice.
        assert_eq!(bright.iter().filter(|bright| **bright < 140).count(), 2);
        assert!(bright.iter().filter(|bright| **bright > 165).count() == 9);
    }

    #[test]
    fn the_middle_of_the_gold_does_not_depend_on_the_number() {
        let samples = samples();
        let gold = samples
            .iter()
            .filter(|sample| sample.label.starts_with('g'));
        let small = gold.filter(|sample| sample.image.width <= 100);
        let middles: Vec<f32> = small.map(gold_middle).collect();
        let (low, high) = middles
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), at| {
                (low.min(*at), high.max(*at))
            });
        assert!(middles.len() == 7 && high - low < 3.0, "{middles:?}");
    }

    fn gold_middle(sample: &Sample) -> f32 {
        super::gold(&sample.image, sample.height).unwrap().middle
    }

    #[test]
    fn nothing_is_read_from_noise() {
        let mut pixels = Vec::new();
        for at in 0..200_u32 * 40 {
            let value = at.wrapping_mul(0x9E37_79B9) >> 24;
            pixels.extend([value as u8, (value / 2) as u8, value as u8, 255]);
        }
        let image = Image {
            width: 200,
            height: 40,
            pixels,
        };
        assert_eq!((gold(&image, 16.0), stage(&image, 13.5)), (None, None));
    }
}
