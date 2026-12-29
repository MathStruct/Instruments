//! Tunings from outside the model (O-011): a loaded Scala scale and an MTS-ESP master.
//!
//! The Scala text is parsed on the main thread; the audio thread reads atomics once per block.
//! A master that is connected and followed comes first, then the Scala scale, then the organ's
//! own temperament.

use std::fmt::Debug;
use std::sync::atomic::{
    AtomicBool, AtomicU64, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
    fence,
};
use std::sync::{Arc, Mutex, PoisonError};

use instruments_instrument::tunings::ScalaView;
use instruments_params::TuningFiles;
use instruments_tuning::scala::NOTES;
use instruments_tuning::{KeyboardMap, MtsClient, NoteTuning, Scale, note_tunings};

use crate::keys::{FIRST_MIDI, MANUAL_KEYS};

/// For each key of a manual the ratio of its frequency to equal temperament at A4 = 440 Hz;
/// 0 for the organ's own tuning.
pub type KeyRatios = [f64; MANUAL_KEYS];

/// A tuning that can change at any moment, such as an MTS-ESP master. Every method is real-time
/// safe.
pub trait Master: Send + Sync + Debug {
    /// Writes the frequency of every MIDI note; `false` while no master is connected.
    fn note_frequencies(&self, out: &mut [f64; NOTES]) -> bool;
    /// Whether the master leaves a note unplayed.
    fn should_filter_note(&self, note: u8) -> bool;
    fn is_connected(&self) -> bool;
    /// The scale's name, for the editor. Allocates.
    fn scale_name(&self) -> Option<String> {
        None
    }
}

impl Master for MtsClient {
    fn note_frequencies(&self, out: &mut [f64; NOTES]) -> bool {
        MtsClient::note_frequencies(self, out)
    }

    fn should_filter_note(&self, note: u8) -> bool {
        MtsClient::should_filter_note(self, note)
    }

    fn is_connected(&self) -> bool {
        self.has_master()
    }

    fn scale_name(&self) -> Option<String> {
        MtsClient::scale_name(self)
    }
}

/// The tuning of every note, and whether it is for A4 = 440 Hz and follows the *A4* parameter
/// (a scale without a keyboard mapping).
fn parse(files: &TuningFiles) -> Result<([NoteTuning; NOTES], bool, String), String> {
    let scale = Scale::parse(&files.scl).map_err(|e| format!("{}: {e}", files.scl_name))?;
    let follows_a4 = files.kbm.is_empty();
    let map = if follows_a4 {
        KeyboardMap::linear(440.0)
    } else {
        KeyboardMap::parse(&files.kbm).map_err(|e| format!("{}: {e}", files.kbm_name))?
    };
    let notes = note_tunings(&scale, &map).map_err(|e| e.to_string())?;
    Ok((notes, follows_a4, scale.description))
}

/// Refuses files the organ cannot play from.
pub fn check(files: &TuningFiles) -> Result<(), String> {
    parse(files).map(drop)
}

/// What the notes of a Scala scale hold besides a frequency in Hz.
const UNTUNED: f64 = 0.0;
const UNMAPPED: f64 = -1.0;

/// One loaded scale, or none.
#[derive(Debug)]
struct Slot {
    loaded: AtomicBool,
    follows_a4: AtomicBool,
    /// f64 bits: Hz, [`UNTUNED`] or [`UNMAPPED`].
    notes: [AtomicU64; NOTES],
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            loaded: AtomicBool::new(false),
            follows_a4: AtomicBool::new(false),
            notes: std::array::from_fn(|_| AtomicU64::new(UNTUNED.to_bits())),
        }
    }
}

/// The outside tunings of one organ.
#[derive(Debug)]
pub struct Tuning {
    view: Mutex<ScalaView>,
    /// The scale in force is `slots[epoch % 2]`; the next one is written into the other.
    slots: [Slot; 2],
    epoch: AtomicUsize,
    master: Arc<dyn Master>,
}

fn equal_hz(note: usize) -> f64 {
    440.0 * ((note as f64 - 69.0) / 12.0).exp2()
}

impl Tuning {
    pub fn new(master: Arc<dyn Master>) -> Self {
        Self {
            view: Mutex::default(),
            slots: Default::default(),
            epoch: AtomicUsize::new(0),
            master,
        }
    }

    /// Reads the scale in force as a whole. It never waits for a writer that is under way; it reads
    /// again if another scale came into force during these few hundred loads. A person loads scales
    /// one at a time, each parsed first, so one more round is the most to expect.
    fn read<T>(&self, get: impl Fn(&Slot) -> T) -> T {
        let mut epoch = self.epoch.load(Acquire);
        loop {
            let value = get(&self.slots[epoch % 2]);
            fence(Acquire);
            let now = self.epoch.load(Relaxed);
            if now == epoch {
                return value;
            }
            epoch = self.epoch.load(Acquire);
        }
    }

    /// Loads `files`, or unloads with `None`. On an error nothing changes. Off the audio thread,
    /// which sees either the old or the new scale.
    pub fn install(&self, files: Option<TuningFiles>) -> Result<(), String> {
        let parsed = files.as_ref().map(parse).transpose()?;
        let mut view = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        let mut description = String::new();
        let epoch = self.epoch.load(Relaxed).wrapping_add(1);
        let slot = &self.slots[epoch % 2];
        // A reader that finds any of the values written below also finds the epoch of this slot
        // gone (it was `epoch - 2`), and reads again.
        fence(Release);
        if let Some((notes, follows_a4, text)) = parsed {
            description = text;
            for (cell, note) in slot.notes.iter().zip(notes) {
                let value = match note {
                    NoteTuning::Hz(hz) => hz,
                    NoteTuning::Untuned => UNTUNED,
                    NoteTuning::Unmapped => UNMAPPED,
                };
                cell.store(value.to_bits(), Relaxed);
            }
            slot.follows_a4.store(follows_a4, Relaxed);
        }
        slot.loaded.store(files.is_some(), Relaxed);
        self.epoch.store(epoch, Release);
        *view = ScalaView {
            has_mapping: files.as_ref().is_some_and(|files| !files.kbm.is_empty()),
            description,
            files,
        };
        Ok(())
    }

    pub fn files(&self) -> Option<TuningFiles> {
        self.view().files
    }

    /// What the editor shows about the loaded scale.
    pub fn view(&self) -> ScalaView {
        self.view
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The master's scale name while one is connected. Off the audio thread.
    pub fn master_name(&self) -> Option<Option<String>> {
        self.master.is_connected().then(|| self.master.scale_name())
    }

    /// Whether a master supplies the pitches, given the *MTS-ESP* parameter.
    pub fn follows_master(&self, mts: bool) -> bool {
        mts && self.master.is_connected()
    }

    /// Whether a Scala scale is loaded, and whether its mapping sets the reference pitch.
    pub fn scala(&self) -> (bool, bool) {
        self.read(|slot| {
            let loaded = slot.loaded.load(Relaxed);
            (loaded, loaded && !slot.follows_a4.load(Relaxed))
        })
    }

    /// The tuning of the manuals' keys. Real-time safe.
    pub fn ratios(&self, mts: bool, a4: f64) -> KeyRatios {
        let mut ratios = [0.0; MANUAL_KEYS];
        let mut hz = [0.0; NOTES];
        let mut reference = 1.0;
        if !(mts && self.master.note_frequencies(&mut hz)) {
            let (loaded, follows_a4, notes) = self.read(|slot| {
                (
                    slot.loaded.load(Relaxed),
                    slot.follows_a4.load(Relaxed),
                    slot.notes
                        .each_ref()
                        .map(|bits| f64::from_bits(bits.load(Relaxed))),
                )
            });
            if !loaded {
                return ratios;
            }
            hz = notes;
            if follows_a4 {
                reference = a4 / 440.0;
            }
        }
        for (key, ratio) in ratios.iter_mut().enumerate() {
            let note = usize::from(FIRST_MIDI) + key;
            let hz = hz[note];
            // a master may write anything; such a note keeps the organ's own tuning
            if hz.is_finite() && hz > 0.0 {
                *ratio = hz * reference / equal_hz(note);
            }
        }
        ratios
    }

    /// Whether the tuning leaves a MIDI note unplayed. Real-time safe.
    pub fn is_filtered(&self, mts: bool, note: u8) -> bool {
        if self.follows_master(mts) {
            return self.master.should_filter_note(note);
        }
        self.read(|slot| {
            slot.loaded.load(Relaxed)
                && f64::from_bits(slot.notes[usize::from(note & 127)].load(Relaxed)) == UNMAPPED
        })
    }
}

impl Default for Tuning {
    /// With a client of the installed libMTS. Off the audio thread.
    fn default() -> Self {
        Self::new(Arc::new(MtsClient::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Broken;
    impl Master for Broken {
        fn note_frequencies(&self, out: &mut [f64; NOTES]) -> bool {
            out.fill(440.0);
            (out[60], out[61], out[62]) = (f64::NAN, 0.0, f64::INFINITY);
            true
        }
        fn should_filter_note(&self, note: u8) -> bool {
            note == 64
        }
        fn is_connected(&self) -> bool {
            true
        }
    }

    fn files(scl: &str, kbm: &str) -> TuningFiles {
        TuningFiles {
            scl_name: "scale.scl".into(),
            scl: scl.into(),
            kbm_name: if kbm.is_empty() { "" } else { "map.kbm" }.into(),
            kbm: kbm.into(),
        }
    }

    const NINETEEN: &str = "19\n19\n63.15789\n126.31579\n189.47368\n252.63158\n315.78947\n378.94737\n442.10526\n505.26316\n568.42105\n631.57895\n694.73684\n757.89474\n821.05263\n884.21053\n947.36842\n1010.52632\n1073.68421\n1136.84211\n2/1\n";

    #[test]
    fn a_scale_without_a_mapping_follows_a4_and_unloads() {
        let t = Tuning::new(Arc::new(MtsClient::with_library(None)));
        assert_eq!(t.ratios(true, 440.0), [0.0; MANUAL_KEYS]);
        t.install(Some(files(NINETEEN, ""))).unwrap();
        assert_eq!(t.scala(), (true, false));
        // C4 keeps its place, and 19 keys above it is the octave
        let at = |note: usize, a4| {
            t.ratios(true, a4)[note - usize::from(FIRST_MIDI)] * equal_hz(note) / equal_hz(60)
        };
        assert!((at(60, 440.0) - 1.0).abs() < 1e-9);
        assert!((at(60, 415.0) - 415.0 / 440.0).abs() < 1e-9);
        assert!((at(79, 440.0) - 2.0).abs() < 1e-9);
        assert!(t.install(Some(files("nonsense", ""))).is_err());
        assert!(t.files().is_some());
        t.install(None).unwrap();
        assert_eq!(t.ratios(true, 440.0), [0.0; MANUAL_KEYS]);
        assert_eq!(t.scala(), (false, false));
    }

    #[test]
    fn a_reader_never_sees_two_scales_mixed() {
        let t = Tuning::new(Arc::new(MtsClient::with_library(None)));
        let mapped = files(NINETEEN, "0\n0\n127\n60\n69\n300.0\n0\n");
        let plain = files("5\n5\n200.\n400.\n700.\n900.\n2/1\n", "");
        // Three, so that each slot holds every scale in turn.
        let third = files("3\n3\n300.\n800.\n2/1\n", "");
        let scales = [&mapped, &plain, &third].map(|files| {
            t.install(Some(files.clone())).unwrap();
            t.ratios(false, 415.0)
        });
        assert_ne!(scales[0], scales[1]);
        let done = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                for _ in 0..3_000 {
                    t.install(Some(mapped.clone())).unwrap();
                    t.install(Some(plain.clone())).unwrap();
                    t.install(Some(third.clone())).unwrap();
                }
                done.store(true, Release);
            });
            while !done.load(Acquire) {
                assert!(scales.contains(&t.ratios(false, 415.0)));
            }
        });
    }

    #[test]
    fn a_master_comes_first_and_cannot_send_nonsense() {
        let t = Tuning::new(Arc::new(Broken));
        t.install(Some(files(NINETEEN, ""))).unwrap();
        let ratios = t.ratios(true, 415.0);
        let first = usize::from(FIRST_MIDI);
        assert_eq!(ratios[60 - first..63 - first], [0.0; 3]);
        assert!((ratios[69 - first] - 1.0).abs() < 1e-12);
        assert!(t.is_filtered(true, 64) && !t.is_filtered(true, 65));
        assert!(!t.is_filtered(false, 64));
        assert!(t.ratios(false, 440.0)[60 - first] > 0.0);
    }
}
