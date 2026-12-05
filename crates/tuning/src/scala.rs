//! Scala scale (`.scl`) and keyboard mapping (`.kbm`) files, as the Scala program defines them
//! (<https://www.huygens-fokker.org/scala/scl_format.html>, the *Keyboard mapping* help page),
//! and the MIDI-note frequencies they give (T-049 D5).

use std::fmt;

/// Largest accepted `.scl` or `.kbm` file (T-049 D6).
pub const MAX_FILE_BYTES: usize = 16 * 1024;
/// MIDI notes.
pub const NOTES: usize = 128;

/// A parse or mapping error, with the 1-based line where it applies (0: the file as a whole).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScalaError {
    pub line: usize,
    pub message: String,
}

impl ScalaError {
    fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for ScalaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            f.write_str(&self.message)
        } else {
            write!(f, "line {}: {}", self.line, self.message)
        }
    }
}

impl std::error::Error for ScalaError {}

/// A scale: degree 0 is the implicit 1/1, degrees 1..=N are the file's pitches in cents, and
/// degree N is the period.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    pub description: String,
    cents: Vec<f64>,
}

impl Scale {
    pub fn parse(text: &str) -> Result<Self, ScalaError> {
        check_size(text)?;
        let mut lines = text.lines().enumerate().map(|(i, line)| (i + 1, line));
        let description = lines
            .by_ref()
            .find(|(_, line)| !line.starts_with('!'))
            .ok_or_else(|| ScalaError::new(0, "no description line"))?
            .1
            .trim()
            .to_owned();
        let mut values =
            lines.filter(|(_, line)| !line.starts_with('!') && !line.trim().is_empty());
        let (line, count) = values
            .next()
            .ok_or_else(|| ScalaError::new(0, "no note count"))?;
        let count: usize = first_token(count)
            .parse()
            .map_err(|_| ScalaError::new(line, "the note count is not a whole number"))?;
        if count == 0 {
            return Err(ScalaError::new(line, "the scale has no notes"));
        }
        let mut cents = Vec::with_capacity(count.min(MAX_FILE_BYTES));
        for _ in 0..count {
            let (line, text) = values.next().ok_or_else(|| {
                ScalaError::new(0, format!("{count} notes announced, {} found", cents.len()))
            })?;
            cents.push(pitch_cents(first_token(text)).map_err(|e| ScalaError::new(line, e))?);
        }
        Ok(Self { description, cents })
    }

    /// Number of degrees per period.
    pub fn len(&self) -> usize {
        self.cents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cents.is_empty()
    }

    /// The period (the last degree) in cents.
    pub fn period_cents(&self) -> f64 {
        *self.cents.last().expect("a parsed scale has notes")
    }

    /// Cents of any degree, counting periods for degrees outside 0..N.
    pub fn degree_cents(&self, degree: i64) -> f64 {
        let n = self.cents.len() as i64;
        let (period, index) = (degree.div_euclid(n), degree.rem_euclid(n));
        let within = if index == 0 {
            0.0
        } else {
            self.cents[index as usize - 1]
        };
        period as f64 * self.period_cents() + within
    }
}

/// A keyboard mapping. `map` holds one entry per key of the pattern (`None`: unmapped, `x`);
/// an empty map with `size == 0` is the linear mapping. Map entries and the formal octave
/// are signed 32-bit degrees in the file, with mapping arithmetic widened to `i64`.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyboardMap {
    pub size: usize,
    pub first: u8,
    pub last: u8,
    pub middle: u8,
    pub reference: u8,
    pub frequency: f64,
    pub octave_degree: i64,
    pub map: Vec<Option<i64>>,
}

impl KeyboardMap {
    /// Scala's linear default with degree 0 on MIDI 60, tuned so that 12-TET puts A4 at `a4_hz`
    /// (C4 = 261.63 Hz at 440, as MTS-ESP Mini and Surge default).
    pub fn linear(a4_hz: f64) -> Self {
        Self {
            size: 0,
            first: 0,
            last: 127,
            middle: 60,
            reference: 60,
            frequency: a4_hz * (-9.0_f64 / 12.0).exp2(),
            octave_degree: 0,
            map: Vec::new(),
        }
    }

    pub fn parse(text: &str) -> Result<Self, ScalaError> {
        check_size(text)?;
        let mut values = text
            .lines()
            .enumerate()
            .map(|(i, line)| (i + 1, line))
            .filter(|(_, line)| !line.starts_with('!') && !line.trim().is_empty());
        let mut next = |what: &str| {
            values
                .next()
                .map(|(line, text)| (line, first_token(text)))
                .ok_or_else(|| ScalaError::new(0, format!("missing {what}")))
        };
        let size = whole(next("map size")?, "map size", 0, MAX_FILE_BYTES as i64)? as usize;
        let first = whole(next("first note")?, "first note", 0, 127)? as u8;
        let last = whole(next("last note")?, "last note", 0, 127)? as u8;
        let middle = whole(next("middle note")?, "middle note", 0, 127)? as u8;
        let reference = whole(next("reference note")?, "reference note", 0, 127)? as u8;
        let (line, text) = next("reference frequency")?;
        let frequency = text
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite() && *f > 0.0)
            .ok_or_else(|| {
                ScalaError::new(line, "the reference frequency is not a positive number")
            })?;
        let octave_degree = whole(
            next("octave degree")?,
            "octave degree",
            i64::from(i32::MIN),
            i64::from(i32::MAX),
        )?;
        let mut map = Vec::with_capacity(size);
        for (line, text) in values
            .take(size)
            .map(|(line, text)| (line, first_token(text)))
        {
            map.push(if text.eq_ignore_ascii_case("x") {
                None
            } else {
                Some(whole(
                    (line, text),
                    "map entry",
                    i64::from(i32::MIN),
                    i64::from(i32::MAX),
                )?)
            });
        }
        // Scala: unmapped keys at the end of the pattern may be left out.
        map.resize(size, None);
        if first > last {
            return Err(ScalaError::new(0, "the first note is above the last"));
        }
        Ok(Self {
            size,
            first,
            last,
            middle,
            reference,
            frequency,
            octave_degree,
            map,
        })
    }

    /// The scale degree of a MIDI note, `None` if unmapped.
    fn degree(&self, note: u8) -> Option<i64> {
        let offset = i64::from(note) - i64::from(self.middle);
        if self.size == 0 {
            return Some(offset);
        }
        let size = self.size as i64;
        let entry = self.map[offset.rem_euclid(size) as usize]?;
        Some(entry + offset.div_euclid(size) * self.octave_degree)
    }
}

/// What a tuning says about one MIDI note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoteTuning {
    /// Play at this frequency.
    Hz(f64),
    /// Outside the mapping's first..last range: the instrument's own tuning.
    Untuned,
    /// Unmapped (`x`): the note is not played.
    Unmapped,
}

/// Frequencies of all MIDI notes for a scale and mapping.
pub fn note_tunings(scale: &Scale, map: &KeyboardMap) -> Result<[NoteTuning; NOTES], ScalaError> {
    let reference = map
        .degree(map.reference)
        .ok_or_else(|| ScalaError::new(0, "the reference note is unmapped"))?;
    let reference = scale.degree_cents(reference);
    let mut notes = [NoteTuning::Untuned; NOTES];
    for (note, tuning) in notes.iter_mut().enumerate() {
        let note = note as u8;
        if !(map.first..=map.last).contains(&note) {
            continue;
        }
        *tuning = match map.degree(note) {
            None => NoteTuning::Unmapped,
            Some(degree) => {
                let hz = map.frequency * ((scale.degree_cents(degree) - reference) / 1200.0).exp2();
                if hz.is_finite() && hz > 0.0 {
                    NoteTuning::Hz(hz)
                } else {
                    NoteTuning::Untuned
                }
            }
        };
    }
    Ok(notes)
}

fn check_size(text: &str) -> Result<(), ScalaError> {
    if text.len() > MAX_FILE_BYTES {
        return Err(ScalaError::new(0, "the file is larger than 16 KiB"));
    }
    Ok(())
}

/// The value of a line: leading white space skipped, everything after the first blank ignored.
fn first_token(line: &str) -> &str {
    line.split_whitespace().next().unwrap_or("")
}

fn whole((line, text): (usize, &str), what: &str, min: i64, max: i64) -> Result<i64, ScalaError> {
    text.parse::<i64>()
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or_else(|| {
            ScalaError::new(
                line,
                format!("the {what} is not a whole number in {min}..={max}"),
            )
        })
}

/// A pitch line's value: cents if it has a period, otherwise a ratio `p/q` or a whole number.
fn pitch_cents(token: &str) -> Result<f64, String> {
    if token.contains('.') {
        return token
            .parse::<f64>()
            .ok()
            .filter(|c| c.is_finite())
            .ok_or_else(|| format!("{token:?} is not a number of cents"));
    }
    let (p, q) = token.split_once('/').unwrap_or((token, "1"));
    let part = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<f64>().ok())
            .flatten()
            .filter(|v| v.is_finite() && *v > 0.0)
    };
    match (part(p), part(q)) {
        (Some(p), Some(q)) => Ok(1200.0 * (p / q).log2()),
        _ => Err(format!("{token:?} is not a positive ratio")),
    }
}

#[cfg(test)]
mod tests;
