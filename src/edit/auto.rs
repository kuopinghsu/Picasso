//! Automatic adjustments measured on the editor's preview image.

use image::RgbaImage;

use super::color::{decode_table, srgb_to_linear};
use super::pipeline::{TEMPERATURE_STOPS, TINT_STOPS};
use super::settings::Control;

/// Mean linear color in a square of `radius` pixels around the image
/// fractions `fx`, `fy`.
pub fn sample(image: &RgbaImage, fx: f32, fy: f32, radius: u32) -> [f32; 3] {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return [0.18; 3];
    }
    let x = ((fx * w as f32) as i64).clamp(0, w as i64 - 1);
    let y = ((fy * h as f32) as i64).clamp(0, h as i64 - 1);
    let r = radius as i64;
    let decode = decode_table();
    let mut sum = [0.0f32; 3];
    let mut count = 0.0;
    for sy in (y - r).max(0)..=(y + r).min(h as i64 - 1) {
        for sx in (x - r).max(0)..=(x + r).min(w as i64 - 1) {
            let pixel = image.get_pixel(sx as u32, sy as u32);
            for c in 0..3 {
                sum[c] += decode[pixel[c] as usize];
            }
            count += 1.0;
        }
    }
    sum.map(|value| value / count)
}

/// Temperature and tint, in slider units, that make `rgb` neutral gray.
pub fn white_balance_for(rgb: [f32; 3]) -> (f32, f32) {
    let [r, g, b] = rgb.map(|value| value.max(1e-4).log2());
    let temperature = (b - r) / (2.0 * TEMPERATURE_STOPS);
    let tint = (g - r - TEMPERATURE_STOPS * temperature) / TINT_STOPS;
    (
        (temperature * 100.0).clamp(-100.0, 100.0).round(),
        (tint * 100.0).clamp(-100.0, 100.0).round(),
    )
}

/// The white balance that makes the photo's near-gray areas, such as
/// white walls, pavement, and clouds, neutral. Strongly colored areas, a
/// blue sky, green grass, or warm stone, say nothing of the light, so only
/// pixels near gray count. Where too few are, the balance is left alone,
/// and the correction is held to a part of what they ask, and to a third of
/// each slider, so a scene of one color is never swung far.
pub fn auto_white_balance(image: &RgbaImage) -> (f32, f32) {
    let decode = decode_table();
    let mut sum = [0.0f64; 3];
    let (mut gray, mut seen) = (0u32, 0u32);
    for pixel in image.pixels().step_by(3) {
        let max = pixel[0].max(pixel[1]).max(pixel[2]);
        let min = pixel[0].min(pixel[1]).min(pixel[2]);
        if !(40..=245).contains(&max) {
            continue;
        }
        seen += 1;
        // Near gray: within a fifth of its brightest channel.
        if f32::from(max - min) > f32::from(max) * 0.2 {
            continue;
        }
        gray += 1;
        for c in 0..3 {
            sum[c] += f64::from(decode[pixel[c] as usize]);
        }
    }
    if gray < 50 || (gray as f32) < seen as f32 * 0.03 || sum.iter().any(|value| *value <= 0.0) {
        return (0.0, 0.0);
    }
    let (temperature, tint) = white_balance_for(sum.map(|value| value as f32));
    (
        (temperature * 0.7).clamp(-30.0, 30.0).round(),
        (tint * 0.7).clamp(-30.0, 30.0).round(),
    )
}

/// What a photo is of, which decides how the automatic adjustments go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// A person close up: kept bright and soft, and skin not made orange.
    Portrait,
    /// Scenery, buildings, and everything else: given depth and color.
    Scene,
}

/// Whether skin fills enough of the middle of the photo to make it a
/// portrait. Skin is told by its color, in the band of reddish tones skin
/// of every shade falls in. Warm stone, sand, and wood fall there too, but
/// they fill a scene to its edges, while a portrait's face is in the
/// middle: skin must cover a tenth of the middle and be at least three
/// times as common there as around the edges.
pub fn subject(image: &RgbaImage) -> Subject {
    let (w, h) = image.dimensions();
    let (mut middle, mut middle_skin, mut edge, mut edge_skin) = (0u32, 0u32, 0u32, 0u32);
    let step = ((w.max(h) / 300).max(1)) as usize;
    for (x, y, pixel) in image.enumerate_pixels() {
        if !(x as usize).is_multiple_of(step) || !(y as usize).is_multiple_of(step) {
            continue;
        }
        let skin = is_skin(pixel[0], pixel[1], pixel[2]);
        let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
        if (0.2..0.8).contains(&fx) && (0.1..0.8).contains(&fy) {
            middle += 1;
            middle_skin += u32::from(skin);
        } else if !(0.1..0.9).contains(&fx) || !(0.05..0.95).contains(&fy) {
            edge += 1;
            edge_skin += u32::from(skin);
        }
    }
    let share = |skin: u32, all: u32| skin as f32 / all.max(1) as f32;
    let (middle, edge) = (share(middle_skin, middle), share(edge_skin, edge));
    if middle >= 0.1 && middle >= 3.0 * edge {
        Subject::Portrait
    } else {
        Subject::Scene
    }
}

/// Whether a color is in the band of skin tones: in YCbCr, blue difference
/// 77–127 and red difference 137–173, neither too dark nor blown out.
fn is_skin(r: u8, g: u8, b: u8) -> bool {
    let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
    let y = 0.299 * r + 0.587 * g + 0.114 * b;
    let cb = 128.0 - 0.168_736 * r - 0.331_264 * g + 0.5 * b;
    let cr = 128.0 + 0.5 * r - 0.418_688 * g - 0.081_312 * b;
    (60.0..=245.0).contains(&y) && (77.0..=127.0).contains(&cb) && (137.0..=173.0).contains(&cr)
}

/// Vibrance and saturation that bring the photo's colors to a lively
/// strength: vibrance, which spares colors already strong, for all but the
/// most colorful scenes, and only a little for portraits, whose skin it
/// would push orange. Garish photos lose a little saturation.
pub fn auto_color(image: &RgbaImage) -> Vec<(Control, f32)> {
    auto_color_for(image, subject(image))
}

fn auto_color_for(image: &RgbaImage, subject: Subject) -> Vec<(Control, f32)> {
    let mut sum = 0.0f64;
    let mut count = 0u64;
    for pixel in image.pixels().step_by(3) {
        let max = pixel[0].max(pixel[1]).max(pixel[2]);
        let min = pixel[0].min(pixel[1]).min(pixel[2]);
        // Near black and near white have no color to judge.
        if !(24..=250).contains(&max) {
            continue;
        }
        sum += f64::from(max - min) / f64::from(max);
        count += 1;
    }
    if count == 0 {
        return vec![(Control::VIBRANCE, 0.0), (Control::SATURATION, 0.0)];
    }
    let mean = (sum / count as f64) as f32;
    let (vibrance, saturation) = match subject {
        // Warm stone and sunsets read as strongly colored and still want
        // life: only the most garish lose saturation.
        Subject::Scene if mean > 0.75 => (0.0, -((mean - 0.75) * 40.0).min(8.0)),
        Subject::Scene if mean > 0.6 => (8.0, 0.0),
        Subject::Scene => (
            (15.0 + (0.45 - mean).max(0.0) * 120.0).min(45.0),
            if mean < 0.3 { 8.0 } else { 0.0 },
        ),
        Subject::Portrait if mean > 0.55 => (0.0, -((mean - 0.55) * 40.0).min(10.0)),
        Subject::Portrait => ((5.0 + (0.35 - mean).max(0.0) * 80.0).min(20.0), 0.0),
    };
    vec![
        (Control::VIBRANCE, vibrance.round()),
        (Control::SATURATION, saturation.round()),
    ]
}

/// The straighten angle, clockwise in degrees, that levels the photo's
/// horizon and verticals, and the corners that make converging verticals
/// upright, or `None` when it has no clear lines to go by.
///
/// It finds the photo's long straight lines within 10° of level or plumb.
/// Verticals lean apart in perspective, more the further they are from the
/// middle, so their lean is fitted as a turn plus a part that grows across
/// the photo: the turn is what is straightened, and the part that grows is
/// what the corners undo. Without verticals, one long horizontal line that
/// no other rivals is taken as the horizon; others recede in perspective.
pub fn auto_level(image: &RgbaImage) -> Option<Level> {
    let small = Small::of(image)?;
    let plumb = plumb_turn(&small.lines(true), small.w as f32);
    let tilt = match plumb {
        Some(plumb) => plumb.turn,
        None => horizon(&small.lines(false), small.w as f32)?,
    };
    // Under a degree is as near as real photos measure: level.
    let angle = if tilt.abs() < 1.0 {
        0.0
    } else {
        // A line turned clockwise is undone by turning the photo back.
        (-tilt * 10.0).round() / 10.0
    };
    let keystone = plumb.and_then(|plumb| plumb.spread).map_or(0.0, |spread| {
        keystone(spread, small.w as f32, small.h as f32)
    });
    Some(Level { angle, keystone })
}

/// What [`auto_level`] found to undo, in the measured image's axes: the
/// straighten angle, clockwise in degrees, and how far each corner at the
/// narrow end of converging verticals moves out to make them upright, in
/// fractions of the width: positive moves the top corners, negative the
/// bottom ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub angle: f32,
    pub keystone: f32,
}

impl Level {
    /// The four corners' moves, clockwise from the top left, in fractions
    /// of the measured image, as `Control::corner` takes them.
    pub fn corners(&self) -> [[f32; 2]; 4] {
        // Out to make the verticals parallel, and as far away from the other
        // end, so the widened end isn't squat; moving them away keeps the
        // verticals parallel, as it doesn't change how much wider that end is.
        let out = self.keystone.abs();
        if self.keystone > 0.0 {
            [[-out, -out], [out, -out], [0.0, 0.0], [0.0, 0.0]]
        } else {
            [[0.0, 0.0], [0.0, 0.0], [out, out], [-out, out]]
        }
    }
}

/// How far the corners at the narrow end move out to make verticals
/// parallel, given how their lean changes across a `w`×`h` photo, in
/// degrees from its left edge to its right; see [`Level::keystone`].
///
/// Verticals that lean `spread` apart meet a distance w / spread (in
/// radians) above or below the middle row: `k` heights beyond the near
/// edge. Each moves into the edge's corner when that edge is stretched by
/// (1 + k) / k about its middle, which moves its corners out by 0.5 / k.
/// A lean under 1.5° across the photo is left, as a camera held a little
/// up or down looks natural, and so is one that meets inside or just past
/// the photo, which would need the photo stretched past belief.
fn keystone(spread: f32, w: f32, h: f32) -> f32 {
    if spread.abs() < 1.5 {
        return 0.0;
    }
    let meet = w / spread.to_radians() / h;
    // Heights beyond the top edge, or the bottom one.
    let k = meet.abs() - 0.5;
    if k < 0.8 {
        return 0.0;
    }
    let out = ((0.5 / k) * 1000.0).round() / 1000.0;
    // Above the middle, as when looking up, the top is the narrow end.
    if meet < 0.0 {
        out
    } else {
        -out
    }
}

/// How far `auto_level` looks either side of level and plumb, in degrees.
const LEVEL_RANGE: f32 = 10.0;
/// Its step between angles, in degrees.
const LEVEL_STEP: f32 = 0.1;

/// A straight line in the photo: its angle from level or plumb, clockwise
/// in degrees; where it crosses the middle row (plumb) or column (level),
/// in pixels; and how many edge pixels lie on it.
#[derive(Clone, Copy, Debug)]
struct Line {
    angle: f32,
    at: f32,
    votes: f32,
}

/// The photo's luma at most 480 pixels across, smoothed.
struct Small {
    luma: Vec<f32>,
    w: usize,
    h: usize,
}

impl Small {
    fn of(image: &RgbaImage) -> Option<Small> {
        let (iw, ih) = image.dimensions();
        let step = (iw.max(ih) as usize).div_ceil(480).max(1);
        let (w, h) = (iw as usize / step, ih as usize / step);
        if w < 32 || h < 32 {
            return None;
        }
        let mut luma = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0u32;
                for dy in 0..step {
                    for dx in 0..step {
                        let pixel = image.get_pixel((x * step + dx) as u32, (y * step + dy) as u32);
                        sum += u32::from(pixel[0]) * 306
                            + u32::from(pixel[1]) * 601
                            + u32::from(pixel[2]) * 117;
                    }
                }
                luma[y * w + x] = sum as f32 / (1024.0 * (step * step) as f32);
            }
        }
        // [1 2 1] each way, so single pixels of noise and JPEG blocks make
        // no edges.
        let mut across = luma.clone();
        for y in 0..h {
            for x in 1..w - 1 {
                let i = y * w + x;
                across[i] = (luma[i - 1] + 2.0 * luma[i] + luma[i + 1]) * 0.25;
            }
        }
        for y in 1..h - 1 {
            for x in 0..w {
                let i = y * w + x;
                luma[i] = (across[i - w] + 2.0 * across[i] + across[i + w]) * 0.25;
            }
        }
        Some(Small { luma, w, h })
    }

    /// The long straight lines within the range of plumb, or of level,
    /// strongest first. Edge pixels are thinned to the crest of each edge,
    /// then vote for every line through them; the lines most pixels lie on
    /// win, each wiping out its near neighbors so one line counts once.
    fn lines(&self, plumb: bool) -> Vec<Line> {
        let (w, h) = (self.w, self.h);
        let at = |x: usize, y: usize| self.luma[y * w + x];
        let mut points: Vec<(f32, f32)> = Vec::new();
        for y in 2..h - 2 {
            for x in 2..w - 2 {
                let gx = at(x + 1, y) - at(x - 1, y);
                let gy = at(x, y + 1) - at(x, y - 1);
                let strength = gx.hypot(gy);
                if strength < 8.0 {
                    continue;
                }
                // The edge runs at right angles to the gradient.
                let edge = gy.atan2(gx).to_degrees() + 90.0;
                let deviation = (edge + 45.0).rem_euclid(90.0) - 45.0;
                let is_plumb = (edge.rem_euclid(180.0) - 90.0).abs() < 45.0;
                if is_plumb != plumb || deviation.abs() > LEVEL_RANGE + 2.0 {
                    continue;
                }
                // Only the crest, across the edge.
                let (before, after) = if plumb {
                    (
                        (at(x, y) - at(x - 2, y)).abs(),
                        (at(x + 2, y) - at(x, y)).abs(),
                    )
                } else {
                    (
                        (at(x, y) - at(x, y - 2)).abs(),
                        (at(x, y + 2) - at(x, y)).abs(),
                    )
                };
                let here = if plumb { gx.abs() } else { gy.abs() };
                if here < before || here < after {
                    continue;
                }
                points.push((x as f32, y as f32));
            }
        }
        let angles = (2.0 * LEVEL_RANGE / LEVEL_STEP).round() as usize + 1;
        let (along, across) = if plumb { (h, w) } else { (w, h) };
        let pad = (along as f32 * (LEVEL_RANGE.to_radians().tan()) * 0.5).ceil() as usize + 2;
        let span = across + 2 * pad;
        let middle = along as f32 * 0.5;
        let slopes: Vec<f32> = (0..angles)
            .map(|i| (i as f32 * LEVEL_STEP - LEVEL_RANGE).to_radians().tan())
            .collect();
        let mut votes = vec![0.0f32; angles * span];
        for &(x, y) in &points {
            let (run, cross) = if plumb { (y, x) } else { (x, y) };
            for (i, slope) in slopes.iter().enumerate() {
                // A plumb line turned clockwise leans right at the top; a
                // level one runs down to the right.
                let offset = if plumb {
                    cross + (run - middle) * slope
                } else {
                    cross - (run - middle) * slope
                };
                let bin = (offset.round() as isize + pad as isize) as usize;
                if bin < span {
                    votes[i * span + bin] += 1.0;
                }
            }
        }
        // Long enough: a twelfth of the photo's height for a vertical, a
        // quarter of its width for a horizontal.
        let least = along as f32 * if plumb { 0.08 } else { 0.25 };
        let mut lines = Vec::new();
        while lines.len() < 40 {
            let Some((best, &count)) = votes.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))
            else {
                break;
            };
            if count < least {
                break;
            }
            let (i, bin) = (best / span, best % span);
            lines.push(Line {
                angle: i as f32 * LEVEL_STEP - LEVEL_RANGE,
                at: bin as f32 - pad as f32,
                votes: count,
            });
            let reach = (1.5 / LEVEL_STEP) as usize;
            for near_i in i.saturating_sub(reach)..=(i + reach).min(angles - 1) {
                for near in bin.saturating_sub(4)..=(bin + 4).min(span - 1) {
                    votes[near_i * span + near] = 0.0;
                }
            }
        }
        lines
    }
}

/// What the verticals show, or `None` when too few agree. `width` is the
/// measured photo's.
fn plumb_turn(lines: &[Line], width: f32) -> Option<Plumb> {
    if lines.len() < 2 {
        return None;
    }
    let total: f32 = lines.iter().map(|line| line.votes).sum();
    // Started from the turn and lean across the photo that most of their
    // length agrees with, a degree either way, so a stray line doesn't pull
    // the fit and strongly converging verticals aren't taken for a turn.
    let agree = |turn: f32, spread: f32| {
        lines
            .iter()
            .filter(|line| (line.angle - turn - spread * (line.at / width - 0.5)).abs() <= 1.0)
            .map(|line| line.votes)
            .sum::<f32>()
    };
    let mut best = (f32::MIN, 0.0f32, 0.0f32);
    for spread in (-60..=60).map(|half| half as f32 * 0.5) {
        for turn in (-50..=50).map(|fifth| fifth as f32 * 0.2) {
            // Ties go to the smaller lean.
            let score = agree(turn, spread) - spread.abs() * 1e-3;
            if score > best.0 {
                best = (score, turn, spread);
            }
        }
    }
    let (mut turn, mut spread) = (best.1, best.2);
    let mut kept = (0, 0.0f32);
    for round in 0..8 {
        let reach = if round == 0 { 3.0 } else { 2.0 };
        let (mut sw, mut su, mut sd, mut suu, mut sud) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
        kept = (0, 0.0);
        for line in lines {
            let across = line.at / width - 0.5;
            let miss = line.angle - turn - spread * across;
            if miss.abs() > reach {
                continue;
            }
            let weight = line.votes / (1.0 + miss * miss);
            sw += weight;
            su += weight * across;
            sd += weight * line.angle;
            suu += weight * across * across;
            sud += weight * across * line.angle;
            kept = (kept.0 + 1, kept.1 + line.votes);
        }
        if sw <= 0.0 {
            return None;
        }
        // The lean across the photo only once lines are far enough apart
        // to show it.
        let variance = suu - su * su / sw;
        spread = if kept.0 >= 4 && variance > 0.01 * sw {
            (sud - su * sd / sw) / variance
        } else {
            0.0
        };
        turn = (sd - spread * su) / sw;
    }
    // A third of the verticals' length must fit, in three lines or more:
    // columns and window frames scatter a degree or two.
    if kept.0 < 3 || kept.1 < total / 3.0 {
        return None;
    }
    // The lean across the photo counts only from four lines or more spread
    // well across it.
    let across: Vec<f32> = lines
        .iter()
        .filter(|line| (line.angle - turn - spread * (line.at / width - 0.5)).abs() <= 2.0)
        .map(|line| line.at / width)
        .collect();
    let mean = across.iter().sum::<f32>() / across.len().max(1) as f32;
    let wide = (across.iter().map(|x| (x - mean).powi(2)).sum::<f32>()
        / across.len().max(1) as f32)
        .sqrt()
        >= 0.15;
    Some(Plumb {
        turn,
        spread: (kept.0 >= 4 && wide && spread != 0.0).then_some(spread),
    })
}

/// What the verticals show: the turn in the middle, clockwise in degrees,
/// and how their lean changes from the left edge to the right, in degrees,
/// when enough lines spread across the photo to tell.
#[derive(Clone, Copy, Debug)]
struct Plumb {
    turn: f32,
    spread: Option<f32>,
}

/// The horizon's turn, clockwise in degrees: the longest level line, when
/// it spans much of the photo and no line at another angle is half as long.
fn horizon(lines: &[Line], width: f32) -> Option<f32> {
    let longest = lines.first()?;
    let rivaled = lines[1..]
        .iter()
        .any(|line| (line.angle - longest.angle).abs() > 1.0 && line.votes > longest.votes * 0.5);
    (longest.votes >= width * 0.4 && !rivaled).then_some(longest.angle)
}

/// Auto tone, auto white balance, and auto color together.
pub fn auto_enhance(image: &RgbaImage) -> Vec<(Control, f32)> {
    let subject = subject(image);
    let (temperature, tint) = auto_white_balance(image);
    let mut values = auto_tone_for(image, subject);
    values.push((Control::TEMPERATURE, temperature));
    values.push((Control::TINT, tint));
    values.extend(auto_color_for(image, subject));
    values
}

/// Light settings that spread the photo's tones over the full range: a
/// scene a little darker than middle gray, with contrast and deep blacks
/// for depth and its highlights held back for the sky; a portrait a little
/// brighter and softer.
pub fn auto_tone(image: &RgbaImage) -> Vec<(Control, f32)> {
    auto_tone_for(image, subject(image))
}

fn auto_tone_for(image: &RgbaImage, subject: Subject) -> Vec<(Control, f32)> {
    let portrait = subject == Subject::Portrait;
    let mut bins = [0u64; 256];
    for pixel in image.pixels() {
        let luma =
            (u32::from(pixel[0]) * 306 + u32::from(pixel[1]) * 601 + u32::from(pixel[2]) * 117)
                >> 10;
        bins[luma.min(255) as usize] += 1;
    }
    let total = bins.iter().sum::<u64>().max(1) as f64;
    let percentile = |share: f64| -> f32 {
        let mut seen = 0u64;
        for (code, count) in bins.iter().enumerate() {
            seen += count;
            if seen as f64 >= share * total {
                return code as f32;
            }
        }
        255.0
    };
    let share = |range: std::ops::RangeInclusive<usize>| {
        (bins[range].iter().sum::<u64>() as f64 / total) as f32
    };

    // Half way to the target, brightening by less than darkening, as a
    // photo made too bright looks washed out.
    let median = percentile(0.5).max(1.0);
    let target = if portrait { 118.0 } else { 102.0 };
    let exposure = ((srgb_to_linear(target / 255.0) / srgb_to_linear(median / 255.0)).log2() * 0.5)
        .clamp(-1.5, if portrait { 0.9 } else { 0.6 });
    let gain = exposure.exp2();
    let shifted = |code: f32| {
        super::color::linear_to_srgb((srgb_to_linear(code / 255.0) * gain).min(1.0)) * 255.0
    };
    let (low, high) = (shifted(percentile(0.005)), shifted(percentile(0.995)));
    let spread = shifted(percentile(0.95)) - shifted(percentile(0.05));

    let whites = if high < 245.0 {
        ((245.0 - high) * 0.5).min(40.0)
    } else {
        0.0
    };
    // Blacks taken down to black, and a scene's a little past it.
    let blacks = if low > 8.0 {
        -((low - 5.0) * 1.5).min(40.0)
    } else if portrait {
        0.0
    } else {
        -8.0
    };
    let bright = share(250..=255);
    let highlights = if bright > 0.005 || exposure > 0.2 {
        -(bright * 400.0 + exposure.max(0.0) * 25.0 + if portrait { 0.0 } else { 10.0 }).min(60.0)
    } else {
        0.0
    };
    // Only deep, wide shadows are opened, and not far, so contrast stays.
    let dark = share(0..=30);
    let shadows = if dark > 0.15 {
        (dark * if portrait { 80.0 } else { 50.0 }).min(if portrait { 30.0 } else { 20.0 })
    } else {
        0.0
    };
    let contrast = if portrait {
        (5.0 + (150.0 - spread).max(0.0) * 0.15).min(20.0)
    } else {
        (20.0 + (160.0 - spread).max(0.0) * 0.3).min(40.0)
    };
    vec![
        (Control::EXPOSURE, (exposure * 100.0).round() / 100.0),
        (Control::CONTRAST, contrast.round()),
        (Control::HIGHLIGHTS, highlights.round()),
        (Control::SHADOWS, shadows.round()),
        (Control::WHITES, whites.round()),
        (Control::BLACKS, blacks.round()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::pipeline::white_balance_gains;

    /// A street-like scene: a horizon, two buildings, and windows.
    fn scene(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            let sky = y < h * 2 / 5;
            let building = (w / 6..w / 3).contains(&x) || (w * 3 / 5..w * 4 / 5).contains(&x);
            let window = building && !sky && (x / 12) % 2 == 0 && (y / 16) % 2 == 0;
            let v = if window {
                40
            } else if building && y > h / 5 {
                170
            } else if sky {
                220
            } else {
                90
            };
            image::Rgba([v, v, v, 255])
        })
    }

    #[test]
    fn auto_level_finds_the_tilt_and_turning_by_it_levels_the_photo() {
        use crate::edit::geometry::{warp, Geometry};
        let level = scene(900, 600);
        assert_eq!(
            auto_level(&level).map(|found| found.angle.abs() < 0.3),
            Some(true)
        );
        for tilt in [-8.0f32, -6.0, -4.0, -2.0, 1.5, 2.5, 4.0, 6.0, 8.0] {
            let mut settings = crate::edit::Settings::default();
            settings.set(Control::STRAIGHTEN, tilt);
            // Cropped inside the turned photo, so the empty corners' edges
            // don't give the angle away.
            settings.set_crop(crate::edit::constrain(
                crate::edit::FULL,
                &Geometry::turn_of(&settings),
                900.0,
                600.0,
            ));
            let tilted = warp(&level, &Geometry::from_settings(&settings));
            let found = auto_level(&tilted).expect("lines to go by").angle;
            assert!((found + tilt).abs() < 0.25, "tilted {tilt}, found {found}");
        }
    }

    #[test]
    fn auto_level_moves_the_corners_that_make_converging_verticals_upright() {
        use crate::edit::geometry::{warp, Geometry};
        let level = scene(900, 600);
        assert_eq!(auto_level(&level).map(|found| found.keystone), Some(0.0));
        // Looking up, looking down, and looking up with the camera turned.
        let cases = [
            (-15.0f32, 0.0f32),
            (-8.0, 0.0),
            (8.0, 0.0),
            (15.0, 0.0),
            (-10.0, 4.0),
        ];
        for (tilt, turn) in cases {
            let mut settings = crate::edit::Settings::default();
            settings.set(Control::PERSPECTIVE_V, tilt);
            settings.set(Control::STRAIGHTEN, turn);
            settings.set_crop(crate::edit::constrain(
                crate::edit::FULL,
                &Geometry::turn_of(&settings),
                900.0,
                600.0,
            ));
            let keystoned = warp(&level, &Geometry::from_settings(&settings));
            let found = auto_level(&keystoned).expect("lines to go by");
            assert!(
                (found.angle + turn).abs() < 1.0,
                "turned {turn}, found {found:?}"
            );
            // Looking up narrows the top.
            assert_eq!(
                found.keystone > 0.0,
                tilt < 0.0,
                "tilted {tilt}, found {found:?}"
            );
            // With the corners moved, the verticals are upright.
            let mut fix = crate::edit::Settings::default();
            for (corner, [x, y]) in found.corners().into_iter().enumerate() {
                fix.set(Control::corner(corner, 0), x);
                fix.set(Control::corner(corner, 1), y);
            }
            let (w, h) = (keystoned.width() as f32, keystoned.height() as f32);
            fix.set_crop(crate::edit::constrain(
                crate::edit::FULL,
                &Geometry::turn_of(&fix),
                w,
                h,
            ));
            let upright = warp(&keystoned, &Geometry::from_settings(&fix));
            let after = auto_level(&upright).expect("lines to go by");
            assert_eq!(
                after.keystone, 0.0,
                "tilted {tilt}: {found:?}, then {after:?}"
            );
        }
    }

    #[test]
    fn auto_level_reads_gentle_hard_edged_lines_exactly() {
        for tilt in [1.5f32, 4.0, -8.0] {
            let slope = tilt.to_radians().tan();
            // Edges blurred over a pixel or two, as a lens and a camera's
            // demosaicing leave them.
            let stripes = RgbaImage::from_fn(900, 600, |x, y| {
                let mut sum = 0u32;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let (fx, fy) = (x as f32 + sx as f32 / 4.0, y as f32 + sy as f32 / 4.0);
                        let across = fy - 300.0 - (fx - 450.0) * slope;
                        sum += if ((across / 40.0).floor() as i32).rem_euclid(2) == 0 {
                            60
                        } else {
                            200
                        };
                    }
                }
                let v = (sum / 16) as u8;
                image::Rgba([v, v, v, 255])
            });
            let found = auto_level(&stripes).expect("lines to go by").angle;
            assert!((found + tilt).abs() < 0.2, "tilted {tilt}, found {found}");
        }
    }

    #[test]
    fn auto_level_leaves_photos_without_lines_alone() {
        let flat = RgbaImage::from_pixel(400, 300, image::Rgba([120, 120, 120, 255]));
        assert_eq!(auto_level(&flat), None);
        // Noise has edges every way, none of them lines.
        let mut seed = 7u32;
        let noise = RgbaImage::from_fn(400, 300, |_, _| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let v = (seed >> 16) as u8;
            image::Rgba([v, v, v, 255])
        });
        assert_eq!(auto_level(&noise), None);
        assert_eq!(auto_level(&RgbaImage::new(10, 10)), None);
    }

    #[test]
    fn auto_color_livens_scenes_more_than_portraits_and_calms_garish_ones() {
        let value = |values: &[(Control, f32)], control| {
            values
                .iter()
                .find(|(c, _)| *c == control)
                .map(|(_, v)| *v)
                .unwrap()
        };
        let dull = RgbaImage::from_pixel(32, 32, image::Rgba([130, 120, 115, 255]));
        let scene = auto_color_for(&dull, Subject::Scene);
        let portrait = auto_color_for(&dull, Subject::Portrait);
        assert!(value(&scene, Control::VIBRANCE) > 30.0);
        assert!(value(&scene, Control::SATURATION) > 0.0);
        assert!(value(&portrait, Control::VIBRANCE) < value(&scene, Control::VIBRANCE));
        assert_eq!(
            value(&portrait, Control::SATURATION),
            0.0,
            "skin isn't pushed"
        );

        // Natural colors still get some life in a scene.
        let natural = RgbaImage::from_pixel(32, 32, image::Rgba([200, 150, 110, 255]));
        assert!(value(&auto_color_for(&natural, Subject::Scene), Control::VIBRANCE) >= 15.0);

        let garish = RgbaImage::from_pixel(32, 32, image::Rgba([240, 20, 30, 255]));
        let values = auto_color_for(&garish, Subject::Scene);
        assert_eq!(value(&values, Control::VIBRANCE), 0.0);
        assert!(value(&values, Control::SATURATION) < 0.0);

        let black = RgbaImage::new(8, 8);
        assert!(auto_color(&black).iter().all(|(_, v)| *v == 0.0));
    }

    #[test]
    fn a_face_in_the_middle_is_a_portrait_and_warm_stone_to_the_edges_is_not() {
        let skin = image::Rgba([224, 172, 140, 255]);
        let portrait = RgbaImage::from_fn(600, 800, |x, y| {
            let (dx, dy) = ((x as f32 - 300.0) / 130.0, (y as f32 - 330.0) / 170.0);
            if dx * dx + dy * dy < 1.0 {
                skin
            } else {
                image::Rgba([60, 80, 70, 255])
            }
        });
        assert_eq!(subject(&portrait), Subject::Portrait);
        let stone = RgbaImage::from_pixel(800, 600, skin);
        assert_eq!(subject(&stone), Subject::Scene);
        let sky = RgbaImage::from_pixel(800, 600, image::Rgba([90, 140, 220, 255]));
        assert_eq!(subject(&sky), Subject::Scene);
    }

    #[test]
    fn auto_tone_gives_scenes_depth_and_keeps_portraits_soft() {
        let value = |values: &[(Control, f32)], control| {
            values
                .iter()
                .find(|(c, _)| *c == control)
                .map(|(_, v)| *v)
                .unwrap()
        };
        // A flat, mid-gray photo.
        let flat = RgbaImage::from_fn(64, 64, |x, _| {
            let v = 90 + (x as u8);
            image::Rgba([v, v, v, 255])
        });
        let scene = auto_tone_for(&flat, Subject::Scene);
        let portrait = auto_tone_for(&flat, Subject::Portrait);
        assert!(value(&scene, Control::CONTRAST) > value(&portrait, Control::CONTRAST));
        assert!(value(&scene, Control::CONTRAST) >= 30.0);
        assert!(value(&scene, Control::EXPOSURE) < value(&portrait, Control::EXPOSURE));
        // Never pushed far brighter.
        assert!(value(&scene, Control::EXPOSURE) <= 0.6);
    }

    #[test]
    fn auto_enhance_sets_tone_white_balance_and_color() {
        let image = RgbaImage::from_pixel(32, 32, image::Rgba([90, 80, 120, 255]));
        let controls: Vec<Control> = auto_enhance(&image).into_iter().map(|(c, _)| c).collect();
        for control in [
            Control::EXPOSURE,
            Control::TEMPERATURE,
            Control::TINT,
            Control::VIBRANCE,
            Control::SATURATION,
        ] {
            assert!(controls.contains(&control));
        }
    }

    #[test]
    fn picked_gray_becomes_neutral() {
        let cast = [0.30, 0.22, 0.12];
        let (temperature, tint) = white_balance_for(cast);
        let gains = white_balance_gains(temperature / 100.0, tint / 100.0);
        let fixed: Vec<f32> = cast.iter().zip(gains).map(|(c, g)| c * g).collect();
        assert!(
            (fixed[0] - fixed[1]).abs() < 0.01 && (fixed[1] - fixed[2]).abs() < 0.01,
            "{fixed:?}"
        );
        let dark = RgbaImage::from_fn(32, 32, |x, _| {
            image::Rgba([(x * 2) as u8, (x * 2) as u8, (x * 2) as u8, 255])
        });
        let tone = auto_tone(&dark);
        assert!(tone[0].1 > 0.5, "a dark photo is brightened");
    }
}
