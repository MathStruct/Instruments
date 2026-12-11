//! A small rasterizer for filled vector outlines (SVG path data with absolute `M L H V Q Z`
//! commands), used for the wordmark so that it is drawn from the same outlines as the website's,
//! crisp at every scale, without loading a font. Main thread only; it allocates.

/// A polyline outline in the path's own units: closed contours as point lists.
pub(super) struct Outline {
    contours: Vec<Vec<[f32; 2]>>,
}

/// Segments per quadratic curve; at the wordmark's size (≤ ~1 px per unit) this is far below
/// a pixel of error.
const CURVE_STEPS: usize = 10;

impl Outline {
    /// Parses SVG path data, shifted by `offset`. Supports absolute `M`, `L`, `H`, `V`, `Q`, `Z`
    /// (with implicit repetition, an `M` continuing as `L`). Returns `None` on anything else.
    pub fn parse(paths: &[(&str, [f32; 2])]) -> Option<Self> {
        let mut contours = Vec::new();
        for (data, offset) in paths {
            parse_one(data, *offset, &mut contours)?;
        }
        Some(Self { contours })
    }

    /// Coverage (0..=1) per pixel, row-major, for the region `[x0, x0 + width / scale) ×
    /// [y0, y0 + height / scale)` in path units at `scale` pixels per unit; nonzero winding.
    pub fn rasterize(&self, origin: [f32; 2], scale: f32, size: [usize; 2]) -> Vec<f32> {
        const SUB: usize = 5; // sub-scanlines per pixel row
        let [width, height] = size;
        let mut coverage = vec![0.0f32; width * height];
        let edges: Vec<([f32; 2], [f32; 2])> = self
            .contours
            .iter()
            .flat_map(|contour| {
                let to_px = |[x, y]: [f32; 2]| [(x - origin[0]) * scale, (y - origin[1]) * scale];
                contour
                    .iter()
                    .zip(contour.iter().cycle().skip(1))
                    .map(move |(a, b)| (to_px(*a), to_px(*b)))
            })
            .filter(|(a, b)| a[1] != b[1])
            .collect();
        let mut crossings: Vec<(f32, i32)> = Vec::new();
        for row in 0..height {
            for sub in 0..SUB {
                let y = row as f32 + (sub as f32 + 0.5) / SUB as f32;
                crossings.clear();
                for (a, b) in &edges {
                    let (lo, hi, dir) = if a[1] < b[1] { (a, b, 1) } else { (b, a, -1) };
                    if y >= lo[1] && y < hi[1] {
                        let t = (y - lo[1]) / (hi[1] - lo[1]);
                        crossings.push((lo[0] + t * (hi[0] - lo[0]), dir));
                    }
                }
                crossings.sort_by(|p, q| p.0.total_cmp(&q.0));
                let line = &mut coverage[row * width..(row + 1) * width];
                let mut winding = 0;
                for pair in crossings.windows(2) {
                    winding += pair[0].1;
                    if winding != 0 {
                        add_span(line, pair[0].0, pair[1].0, 1.0 / SUB as f32);
                    }
                }
            }
        }
        for value in &mut coverage {
            *value = value.min(1.0);
        }
        coverage
    }
}

/// Adds `weight` × the overlap of `[x0, x1)` with each pixel of `line`.
fn add_span(line: &mut [f32], x0: f32, x1: f32, weight: f32) {
    let width = line.len() as f32;
    let (x0, x1) = (x0.clamp(0.0, width), x1.clamp(0.0, width));
    if x1 <= x0 {
        return;
    }
    let (first, last) = (x0.floor() as usize, (x1.ceil() as usize).min(line.len()));
    for (px, value) in line.iter_mut().enumerate().take(last).skip(first) {
        let overlap = x1.min(px as f32 + 1.0) - x0.max(px as f32);
        *value += overlap.max(0.0) * weight;
    }
}

fn parse_one(data: &str, offset: [f32; 2], contours: &mut Vec<Vec<[f32; 2]>>) -> Option<()> {
    let mut tokens = Tokens { rest: data };
    let mut command = None;
    let mut current = [0.0f32; 2];
    let mut contour: Vec<[f32; 2]> = Vec::new();
    let mut finish = |contour: &mut Vec<[f32; 2]>| {
        if contour.len() > 2 {
            contours.push(std::mem::take(contour));
        } else {
            contour.clear();
        }
    };
    while let Some(token) = tokens.peek() {
        let letter = match token {
            Token::Command(letter) => {
                tokens.next();
                command = Some(letter);
                if letter == 'Z' {
                    finish(&mut contour);
                    continue;
                }
                letter
            }
            // Implicit repetition: numbers after an `M` are line-to.
            Token::Number(_) => match command? {
                'M' => 'L',
                'Z' => return None,
                other => other,
            },
        };
        let mut number = || match tokens.next()? {
            Token::Number(value) => Some(value),
            Token::Command(_) => None,
        };
        match letter {
            'M' => {
                finish(&mut contour);
                current = [number()? + offset[0], number()? + offset[1]];
                contour.push(current);
            }
            'L' => {
                current = [number()? + offset[0], number()? + offset[1]];
                contour.push(current);
            }
            'H' => {
                current[0] = number()? + offset[0];
                contour.push(current);
            }
            'V' => {
                current[1] = number()? + offset[1];
                contour.push(current);
            }
            'Q' => {
                let control = [number()? + offset[0], number()? + offset[1]];
                let end = [number()? + offset[0], number()? + offset[1]];
                for step in 1..=CURVE_STEPS {
                    let t = step as f32 / CURVE_STEPS as f32;
                    let u = 1.0 - t;
                    contour.push([
                        u * u * current[0] + 2.0 * u * t * control[0] + t * t * end[0],
                        u * u * current[1] + 2.0 * u * t * control[1] + t * t * end[1],
                    ]);
                }
                current = end;
            }
            _ => return None,
        }
    }
    finish(&mut contour);
    Some(())
}

#[derive(Clone, Copy)]
enum Token {
    Command(char),
    Number(f32),
}

struct Tokens<'a> {
    rest: &'a str,
}

impl Tokens<'_> {
    fn next(&mut self) -> Option<Token> {
        self.rest = self.rest.trim_start_matches([' ', ',', '\n', '\t']);
        let first = self.rest.chars().next()?;
        if first.is_ascii_alphabetic() {
            self.rest = &self.rest[1..];
            return Some(Token::Command(first));
        }
        // A number: optional sign, digits, at most one '.'; a second '.' or a sign starts the next.
        let bytes = self.rest.as_bytes();
        let mut end = usize::from(matches!(bytes[0], b'-' | b'+'));
        let mut dot = false;
        while end < bytes.len() {
            match bytes[end] {
                b'0'..=b'9' => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            end += 1;
        }
        let value = self.rest[..end].parse().ok()?;
        self.rest = &self.rest[end..];
        Some(Token::Number(value))
    }

    fn peek(&self) -> Option<Token> {
        Tokens { rest: self.rest }.next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_covers_its_pixels_and_nothing_else() {
        let outline = Outline::parse(&[("M1 1H3V3H1Z", [0.0, 0.0])]).unwrap();
        let cov = outline.rasterize([0.0, 0.0], 1.0, [4, 4]);
        for y in 0..4 {
            for x in 0..4 {
                let inside = (1..3).contains(&x) && (1..3).contains(&y);
                let expected = if inside { 1.0 } else { 0.0 };
                assert!((cov[y * 4 + x] - expected).abs() < 1e-5, "({x},{y})");
            }
        }
    }

    #[test]
    fn a_hole_with_opposite_winding_stays_empty_and_half_pixels_are_half_covered() {
        // Outer square 0..4 clockwise, inner square 1..3 counter-clockwise (a hole).
        let outline = Outline::parse(&[("M0 0H4V4H0ZM1 1V3H3V1Z", [0.0, 0.0])]).unwrap();
        let cov = outline.rasterize([0.0, 0.0], 1.0, [4, 4]);
        assert!(cov[4 + 1] < 1e-5 && cov[2 * 4 + 2] < 1e-5);
        assert!((cov[0] - 1.0).abs() < 1e-5);
        let half = Outline::parse(&[("M0 0H1.5V1H0Z", [0.0, 0.0])]).unwrap();
        let cov = half.rasterize([0.0, 0.0], 1.0, [2, 1]);
        assert!((cov[0] - 1.0).abs() < 1e-5 && (cov[1] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn parses_implicit_line_to_compact_numbers_and_rejects_other_commands() {
        assert!(
            Outline::parse(&[("M104.9 48 98.5 48.2Q91.9 48.4 89.6 50.7Z", [0.0, 0.0])]).is_some()
        );
        assert!(Outline::parse(&[("M-.5.5L1 1Z", [0.0, 0.0])]).is_some());
        assert!(Outline::parse(&[("M0 0C1 1 2 2 3 3Z", [0.0, 0.0])]).is_none());
        assert!(Outline::parse(&[("M0 0l1 1Z", [0.0, 0.0])]).is_none());
    }

    #[test]
    fn the_wordmark_parses() {
        assert!(super::super::wordmark::outline().contours.len() > 10);
    }
}
