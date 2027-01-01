//! Finds items on the item bench, and augments in the row above it, by comparing
//! their picture with the icons. The
//! method and its limits come from `tft-lite-overlay`, where they were tuned on
//! recorded games.

use std::collections::BTreeMap;

use crate::screen::Image;

/// Side of the grid a window is reduced to: a fast first pass, then a check.
const COARSE: usize = 10;
const FINE: usize = 24;
/// Part of an icon cut off on each side, because the game draws a frame there.
const CROP: f32 = 0.12;
/// Icon sizes to try, as fractions of the strip height.
const SMALLEST: f32 = 0.043;
const SIZES: i32 = 13;
const STEP: f32 = 1.08;
/// The size the game uses by default is tried before all others.
const USUAL: [i32; 3] = [4, 3, 5];
/// Icons more alike than this are versions of one item, such as a radiant one.
/// The better match wins there without a clear lead.
const SAME_ART: f32 = 0.6;
/// Above every likeness: each icon stands for something else.
const ALL_DIFFER: f32 = 2.0;
const COARSE_SCORE: f32 = 0.55;
/// In recorded games real matches scored 0.82 and up, wrong ones up to 0.79.
const MIN_SCORE: f32 = 0.80;
const MIN_LEAD: f32 = 0.12;
/// Below this contrast per grid cell a window is an empty slot.
const MIN_CONTRAST: f32 = 12.0;
const MAX_CANDIDATES: usize = 24;

struct Component {
    name: String,
    coarse: Vec<f32>,
    fine: Vec<f32>,
}

impl Component {
    fn new(name: String, side: usize, rgba: &[u8]) -> Self {
        let mut pixels = Vec::with_capacity(rgba.len());
        for [r, g, b, a] in rgba.as_chunks::<4>().0 {
            // The bench behind an icon is nearly black.
            let blend = |c: &u8| (u32::from(*c) * u32::from(*a) / 255) as u8;
            pixels.extend([blend(b), blend(g), blend(r), 255]);
        }
        let image = Image {
            width: side as u32,
            height: side as u32,
            pixels,
        };
        let edge = side as f32 * CROP;
        let inner = side as f32 - 2.0 * edge;
        let grid = |cells: usize| {
            let mut grid = resample(&image, [edge, edge, inner, inner], cells, cells);
            normalize(&mut grid);
            grid
        };
        Self {
            coarse: grid(COARSE),
            fine: grid(FINE),
            name,
        }
    }
}

/// Demands on a match, and how far around the expected place to look.
struct Limits {
    score: f32,
    lead: f32,
    reach: f32,
    /// Icons more alike than this do not have to be told apart.
    same: f32,
}

struct Hit {
    component: usize,
    score: f32,
    x: f32,
    y: f32,
}

/// The icons to look for, and the size they turned out to have.
#[derive(Default)]
pub struct Bench {
    art: Vec<Component>,
    step: Option<i32>,
}

impl Bench {
    /// `rgba` is a square icon with straight alpha.
    pub fn learn(&mut self, id: &str, side: usize, rgba: &[u8]) {
        if self.art.iter().all(|known| known.name != id) {
            self.art.push(Component::new(id.to_owned(), side, rgba));
        }
    }

    pub fn is_ready(&self) -> bool {
        !self.art.is_empty()
    }

    /// Counts the items in a picture of the bench by id. Every icon has the
    /// same size, so the size that explains the picture best wins. It does not
    /// change during a match, so later only its neighbours are tried.
    pub fn count(&mut self, strip: &Image) -> BTreeMap<String, u8> {
        let mut found = match self.step {
            Some(step) => self.best_of(strip, &[step - 1, step, step + 1]),
            None => self.best_of(strip, &USUAL),
        };
        if found.is_none() && self.step.is_none() {
            let rest: Vec<i32> = (0..SIZES).filter(|step| !USUAL.contains(step)).collect();
            found = self.best_of(strip, &rest);
        }
        let mut counts = BTreeMap::new();
        if let Some((step, hits)) = found {
            self.step = Some(step);
            for hit in hits {
                let id = self.art[hit.component].name.clone();
                *counts.entry(id).or_insert(0) += 1;
            }
        }
        counts
    }

    /// The ids of the icons in a picture of the taken augments, where an icon is
    /// `side` pixels wide. What could be one of two is left out.
    pub fn taken(&self, strip: &Image, side: f32) -> Vec<String> {
        let hits = scan(strip, &self.art, side * (1.0 - 2.0 * CROP), ALL_DIFFER);
        let names = hits.into_iter().map(|hit| &self.art[hit.component].name);
        names.cloned().collect()
    }

    fn best_of(&self, strip: &Image, steps: &[i32]) -> Option<(i32, Vec<Hit>)> {
        let tried = steps.iter().map(|step| {
            let size = strip.height as f32 * SMALLEST * STEP.powi(*step);
            let hits = scan(strip, &self.art, size * (1.0 - 2.0 * CROP), SAME_ART);
            let total: f32 = hits.iter().map(|hit| hit.score - 0.7).sum();
            (total, *step, hits)
        });
        let best = tried.max_by(|a, b| a.0.total_cmp(&b.0))?;
        (best.0 > 0.0).then_some((best.1, best.2))
    }
}

/// Looks for icons whose inner part is `inner` pixels wide.
fn scan(strip: &Image, components: &[Component], inner: f32, same: f32) -> Vec<Hit> {
    let cell = inner / COARSE as f32;
    let width = (strip.width as f32 / cell) as usize;
    let height = (strip.height as f32 / cell) as usize;
    if width < COARSE || height < COARSE {
        return Vec::new();
    }
    let area = [0.0, 0.0, width as f32 * cell, height as f32 * cell];
    let small = resample(strip, area, width, height);

    let mut candidates = Vec::new();
    let mut window = Vec::with_capacity(COARSE * COARSE * 3);
    for y in 0..=height - COARSE {
        for x in 0..=width - COARSE {
            window.clear();
            for row in y..y + COARSE {
                window.extend_from_slice(&small[(row * width + x) * 3..][..COARSE * 3]);
            }
            if normalize(&mut window) < MIN_CONTRAST * COARSE as f32 {
                continue;
            }
            let score = components
                .iter()
                .map(|component| dot(&window, &component.coarse))
                .fold(0.0, f32::max);
            if score >= COARSE_SCORE {
                candidates.push((score, x as f32 * cell, y as f32 * cell));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));

    let apart = |a: [f32; 2], b: [f32; 2]| {
        (a[0] - b[0]).abs() > inner * 0.6 || (a[1] - b[1]).abs() > inner * 0.6
    };
    let mut tried: Vec<[f32; 2]> = Vec::new();
    let mut hits: Vec<Hit> = Vec::new();
    for (_, x, y) in candidates {
        if tried.len() == MAX_CANDIDATES {
            break;
        }
        if !tried.iter().all(|other| apart(*other, [x, y])) {
            continue;
        }
        tried.push([x, y]);
        let limits = Limits {
            score: MIN_SCORE,
            lead: MIN_LEAD,
            reach: cell * 0.7,
            same,
        };
        if let Some(hit) = refine(strip, components, [x, y], inner, &limits)
            && hits
                .iter()
                .all(|other| apart([other.x, other.y], [hit.x, hit.y]))
        {
            hits.push(hit);
        }
    }
    hits
}

/// Checks a candidate in detail, trying small shifts and sizes around it.
fn refine(
    strip: &Image,
    components: &[Component],
    at: [f32; 2],
    inner: f32,
    limits: &Limits,
) -> Option<Hit> {
    let shift = limits.reach;
    let mut best: Option<(Hit, Vec<f32>)> = None;
    for zoom in [0.94, 1.0, 1.06] {
        let side = inner * zoom;
        let centre = (inner - side) / 2.0;
        for step in 0..25_u8 {
            let x = at[0] + centre + (f32::from(step % 5) - 2.0) * 0.5 * shift;
            let y = at[1] + centre + (f32::from(step / 5) - 2.0) * 0.5 * shift;
            if x < 0.0 || y < 0.0 || x + side > strip.width as f32 || y + side > strip.height as f32
            {
                continue;
            }
            let mut grid = resample(strip, [x, y, side, side], FINE, FINE);
            if normalize(&mut grid) < MIN_CONTRAST * FINE as f32 {
                continue;
            }
            let (component, score) = components
                .iter()
                .map(|component| dot(&grid, &component.fine))
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(&b.1))?;
            if best.as_ref().is_none_or(|(hit, _)| score > hit.score) {
                let hit = Hit {
                    component,
                    score,
                    x,
                    y,
                };
                best = Some((hit, grid));
            }
        }
    }
    let (hit, grid) = best.filter(|(hit, _)| hit.score >= limits.score)?;
    let art = &components[hit.component].fine;
    let runner_up = components
        .iter()
        .enumerate()
        .filter(|(at, other)| *at != hit.component && dot(art, &other.fine) < limits.same)
        .map(|(_, other)| dot(&grid, &other.fine))
        .fold(0.0, f32::max);
    (hit.score - runner_up >= limits.lead).then_some(hit)
}

/// Averages `area` (x, y, width, height) of a BGRA image into cells of three
/// channels each.
fn resample(image: &Image, area: [f32; 4], columns: usize, rows: usize) -> Vec<f32> {
    let spans = |start: f32, length: f32, cells: usize, limit: u32| -> Vec<Vec<(usize, f32)>> {
        let cell = length / cells as f32;
        (0..cells)
            .map(|index| {
                let from = start + index as f32 * cell;
                let to = (from + cell).min(limit as f32);
                (from as usize..(to.ceil() as usize).min(limit as usize))
                    .map(|at| {
                        let covered = to.min(at as f32 + 1.0) - from.max(at as f32);
                        (at, covered.max(0.0) / cell)
                    })
                    .collect()
            })
            .collect()
    };
    let across = spans(area[0], area[2], columns, image.width);
    let down = spans(area[1], area[3], rows, image.height);
    let mut out = Vec::with_capacity(columns * rows * 3);
    for row in &down {
        for column in &across {
            let mut sum = [0.0_f32; 3];
            for (y, tall) in row {
                for (x, wide) in column {
                    let at = (y * image.width as usize + x) * 4;
                    let weight = tall * wide;
                    for (total, value) in sum.iter_mut().zip(&image.pixels[at..at + 3]) {
                        *total += weight * f32::from(*value);
                    }
                }
            }
            out.extend(sum);
        }
    }
    out
}

/// Removes brightness and contrast per channel, so a darker or tinted icon
/// still matches. Returns the contrast it had.
fn normalize(grid: &mut [f32]) -> f32 {
    let cells = grid.as_chunks_mut::<3>().0;
    let mut mean = [0.0_f32; 3];
    for cell in cells.iter() {
        for (total, value) in mean.iter_mut().zip(cell) {
            *total += value;
        }
    }
    let count = cells.len() as f32;
    let mut power = 0.0;
    for cell in cells.iter_mut() {
        for (value, total) in cell.iter_mut().zip(mean) {
            *value -= total / count;
            power += *value * *value;
        }
    }
    let contrast = power.sqrt();
    if contrast > 0.0 {
        for value in grid.iter_mut() {
            *value /= contrast;
        }
    }
    contrast
}

/// Eight running sums let the compiler use SIMD.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a, a_rest) = a.as_chunks::<8>();
    let (b, b_rest) = b.as_chunks::<8>();
    let mut sums = [0.0_f32; 8];
    for (a, b) in a.iter().zip(b) {
        for lane in 0..8 {
            sums[lane] += a[lane] * b[lane];
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    sums.iter().sum::<f32>() + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 40;

    fn noise(seed: u32, x: usize, y: usize) -> u8 {
        let mut value = seed
            .wrapping_mul(0x9E37_79B9)
            .wrapping_add((x as u32).wrapping_mul(73_856_093))
            .wrapping_add((y as u32).wrapping_mul(19_349_663));
        value ^= value >> 15;
        value = value.wrapping_mul(0x85EB_CA6B);
        (value ^ (value >> 13)) as u8
    }

    /// A blocky made-up icon; game art does not belong in the repository.
    fn icon(seed: u32) -> Vec<u8> {
        (0..SIDE * SIDE)
            .flat_map(|at| {
                let (x, y) = (at % SIDE / 8, at / SIDE / 8);
                [
                    noise(seed, x, y),
                    noise(seed + 100, x, y),
                    noise(seed + 200, x, y),
                    255,
                ]
            })
            .collect()
    }

    fn bench() -> Bench {
        let mut bench = Bench::default();
        for seed in 0..10 {
            bench.learn(&format!("item {seed}"), SIDE, &icon(seed));
        }
        bench
    }

    /// Icons under each other in frames, a little darker than the originals.
    fn strip(height: usize, size: usize, seeds: &[u32]) -> Image {
        let width = height / 8;
        let mut pixels = vec![0; width * height * 4];
        for (at, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let shade = 20 + noise(77, at % width, at / width) % 12;
            *pixel = [shade, shade, shade / 2, 255];
        }
        for (slot, seed) in seeds.iter().enumerate() {
            let art = icon(*seed);
            let top = 20 + slot * (size + 7);
            for y in 0..size {
                for x in 0..size {
                    let frame = x < 2 || y < 2 || x + 2 >= size || y + 2 >= size;
                    let from = (y * SIDE / size * SIDE + x * SIDE / size) * 4;
                    let color = if frame {
                        [60, 130, 160]
                    } else {
                        [2, 1, 0].map(|c| (u32::from(art[from + c]) * 4 / 5) as u8)
                    };
                    let to = ((top + y) * width + 6 + x) * 4;
                    pixels[to..to + 3].copy_from_slice(&color);
                }
            }
        }
        Image {
            width: width as u32,
            height: height as u32,
            pixels,
        }
    }

    #[test]
    fn counts_components_at_different_sizes() {
        for (height, size) in [(468, 24), (702, 38), (702, 56), (750, 41)] {
            // 50 and 51 are finished items, which are not components.
            let mut bench = bench();
            let picture = strip(height, size, &[3, 50, 7, 3, 51, 0]);
            let found = bench.count(&picture);
            let expected = [("item 0", 1), ("item 3", 2), ("item 7", 1)];
            let expected: BTreeMap<String, u8> = expected
                .into_iter()
                .map(|(name, held)| (name.to_owned(), held))
                .collect();
            assert_eq!(found, expected, "height {height}, icon {size}");
            // The size is known now, and an empty bench does not change it.
            assert!(bench.count(&strip(height, size, &[])).is_empty());
            assert_eq!(bench.count(&picture), expected);
        }
    }

    /// A radiant item is the plain one with a gold frame and corner.
    #[test]
    fn versions_of_one_item_are_told_apart() {
        let mut gilded = icon(4);
        for (at, pixel) in gilded.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (at % SIDE, at / SIDE);
            if x + y > 60 || x < 7 || y < 7 {
                *pixel = [240, 190, 60, 255];
            }
        }
        let mut bench = bench();
        bench.learn("gilded", SIDE, &gilded);
        for (art, expected) in [(icon(4), "item 4"), (gilded, "gilded")] {
            let mut image = strip(702, 40, &[1]);
            for (at, pixel) in art.as_chunks::<4>().0.iter().enumerate() {
                let to = ((200 + at / SIDE) * image.width as usize + 6 + at % SIDE) * 4;
                image.pixels[to..to + 3].copy_from_slice(&[pixel[2], pixel[1], pixel[0]]);
            }
            let found = bench.count(&image);
            assert_eq!(
                found.keys().collect::<Vec<_>>(),
                if expected == "gilded" {
                    ["gilded", "item 1"]
                } else {
                    ["item 1", "item 4"]
                }
            );
        }
    }

    #[test]
    fn a_row_of_augments_is_read() {
        let (width, side) = (173, 38);
        let mut row = bench();
        // Two versions with the same picture.
        row.learn("item 5+", SIDE, &icon(5));
        let mut pixels = vec![0; width * 44 * 4];
        for (at, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let green = 60 + noise(77, at % width / 9, at / width / 9) % 40;
            *pixel = [30, green, 40, 255];
        }
        for (slot, seed) in [3, 5, 8].into_iter().enumerate() {
            let art = icon(seed);
            for at in 0..side * side {
                let (x, y) = (at % side, at / side);
                let from = (y * SIDE / side * SIDE + x * SIDE / side) * 4;
                let to = ((3 + y) * width + 27 + slot * side + x) * 4;
                pixels[to..to + 3].copy_from_slice(&[art[from + 2], art[from + 1], art[from]]);
            }
        }
        let image = Image {
            width: width as u32,
            height: 44,
            pixels,
        };
        let mut found = row.taken(&image, side as f32);
        found.sort();
        assert_eq!(found, ["item 3", "item 8"]);
    }

    #[test]
    fn an_empty_bench_has_no_components() {
        let mut bench = bench();
        assert!(bench.count(&strip(702, 40, &[])).is_empty());
        assert!(bench.count(&strip(702, 40, &[60, 61, 62])).is_empty());
        assert!(bench.count(&strip(40, 4, &[])).is_empty());
        assert!(Bench::default().count(&strip(702, 40, &[1])).is_empty());
    }
}
