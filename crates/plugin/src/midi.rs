//! Main-thread map ownership and lock-free handoff to the CLAP processor.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
};

use instruments_instrument::midi_map_file;
use instruments_params::{
    ParamTable,
    midi_map::{
        CcTable, InvertedPedals, Mapper, Mapping, Message, MidiMap, Pedal, PedalPolarity, Source,
        TargetCursor,
    },
};
use rtrb::{Consumer, Producer, RingBuffer};

const NO_LEARN: u32 = u32::MAX;
type Learned = (u64, Source, u8);

pub(crate) struct MidiState {
    params: ParamTable,
    path: Option<PathBuf>,
    maps: Mutex<Maps>,
    /// The player's pedal polarities (T-143), read by the audio thread each block.
    pub pedals: PedalPolarity,
    learning: AtomicU32,
    learn_session: AtomicU64,
    close_menu: AtomicBool,
}

struct Maps {
    user: MidiMap,
    project: Option<MidiMap>,
    user_edits: BTreeMap<u32, Option<Mapping>>,
    pedal_edits: [Option<bool>; 3],
    publish: bool,
    audio: Option<MainRings>,
}

impl Maps {
    fn active(&self) -> &MidiMap {
        self.project.as_ref().unwrap_or(&self.user)
    }

    fn set(&mut self, id: u32, mapping: Option<Mapping>) -> bool {
        let map = self.project.as_mut().unwrap_or(&mut self.user);
        if map.get(&id).copied() == mapping {
            return false;
        }
        if let Some(mapping) = mapping {
            map.insert(id, mapping);
        } else {
            map.remove(&id);
        }
        self.publish = true;
        if self.project.is_none() {
            self.user_edits.insert(id, mapping);
        }
        true
    }
}

struct MainRings {
    pending: Producer<Box<CcTable>>,
    retired: Consumer<Box<CcTable>>,
    learned: Consumer<Learned>,
}

pub(crate) struct AudioMidi {
    table: Box<CcTable>,
    mapper: Mapper,
    pending: Consumer<Box<CcTable>>,
    retired: Producer<Box<CcTable>>,
    learned: Producer<Learned>,
}

impl MidiState {
    pub fn new(params: ParamTable, instrument: &str) -> Self {
        let path = if testing::skip_user_map() {
            None
        } else {
            midi_map_file::path(instrument)
        };
        Self::with_user_path(params, path)
    }

    fn with_user_path(params: ParamTable, path: Option<PathBuf>) -> Self {
        let user = path
            .as_deref()
            .map_or_else(MidiMap::new, |path| midi_map_file::load(path, params));
        let pedals = path
            .as_deref()
            .map_or_else(InvertedPedals::default, midi_map_file::load_pedals);
        Self {
            params,
            path,
            pedals: PedalPolarity::new(pedals),
            maps: Mutex::new(Maps {
                user,
                project: None,
                user_edits: BTreeMap::new(),
                pedal_edits: [None; 3],
                publish: false,
                audio: None,
            }),
            learning: AtomicU32::new(NO_LEARN),
            learn_session: AtomicU64::new(0),
            close_menu: AtomicBool::new(false),
        }
    }

    pub fn activate(&self) -> AudioMidi {
        let (send, pending) = RingBuffer::new(2);
        let (retired, receive) = RingBuffer::new(2);
        let (learned, reports) = RingBuffer::new(64);
        let mut maps = self.maps.lock().unwrap();
        maps.audio = Some(MainRings {
            pending: send,
            retired: receive,
            learned: reports,
        });
        maps.publish = false;
        AudioMidi {
            table: Box::new(CcTable::new(maps.active(), self.params)),
            mapper: Mapper::new(self.params),
            pending,
            retired,
            learned,
        }
    }

    pub fn deactivate(&self) {
        self.maps.lock().unwrap().audio = None;
    }

    /// Called only on the CLAP main thread. A full ring leaves the newest map pending
    /// until the audio thread consumes entries and requests another callback.
    pub fn service(&self) -> bool {
        let mut maps = self.maps.lock().unwrap();
        let mut wake = false;
        if !maps.user_edits.is_empty() {
            if let Some(path) = self.path.as_deref() {
                match midi_map_file::merge_edits(path, &maps.user_edits, self.params) {
                    Ok(merged) => {
                        maps.publish |= maps.project.is_none() && merged != maps.user;
                        maps.user = merged;
                        maps.user_edits.clear();
                    }
                    Err(error) => eprintln!("{}: {error}", path.display()),
                }
            } else {
                eprintln!("MIDI map: no user data directory");
                maps.user_edits.clear();
            }
        }
        if maps.pedal_edits != [None; 3] {
            if let Some(path) = self.path.as_deref() {
                match midi_map_file::merge_pedals(path, maps.pedal_edits, self.params) {
                    Ok(merged) => {
                        // Another instance's change moves a pedal here, also while asleep.
                        wake = merged != self.pedals.load();
                        self.pedals.store(merged);
                        maps.pedal_edits = [None; 3];
                    }
                    Err(error) => eprintln!("{}: {error}", path.display()),
                }
            } else {
                eprintln!("MIDI map: no user data directory");
                maps.pedal_edits = [None; 3];
            }
        }
        let ready = if let Some(audio) = &mut maps.audio {
            while audio.retired.pop().is_ok() {}
            audio.pending.slots() > 0
        } else {
            maps.publish = false;
            false
        };
        if maps.publish && ready {
            let table = Box::new(CcTable::new(maps.active(), self.params));
            // The producer is held under this mutex. Only the consumer can change free space.
            let _ = maps.audio.as_mut().unwrap().pending.push(table);
            maps.publish = false;
            return true;
        }
        wake
    }

    pub fn mapping(&self, id: u32) -> Option<Mapping> {
        self.maps.lock().unwrap().active().get(&id).copied()
    }

    pub fn set(&self, id: u32, mapping: Option<Mapping>) -> Option<bool> {
        self.params.index(id)?;
        if mapping.is_some_and(|mapping| !mapping.is_valid()) {
            return None;
        }
        let mut maps = self.maps.lock().unwrap();
        maps.set(id, mapping).then_some(maps.project.is_some())
    }

    /// Heard from the next block on. `service` saves it.
    pub fn set_pedal_inverted(&self, pedal: Pedal, inverted: bool) {
        let mut maps = self.maps.lock().unwrap();
        self.pedals.set(pedal, inverted);
        maps.pedal_edits[pedal as usize] = Some(inverted);
    }

    pub fn project_override(&self) -> bool {
        self.maps.lock().unwrap().project.is_some()
    }

    pub fn set_project_override(&self, enabled: bool) -> bool {
        let mut maps = self.maps.lock().unwrap();
        if maps.project.is_some() == enabled {
            return false;
        }
        maps.project = enabled.then(|| maps.user.clone());
        maps.publish = true;
        true
    }

    pub fn project(&self) -> Option<MidiMap> {
        self.maps.lock().unwrap().project.clone()
    }

    pub fn restore(&self, project: Option<MidiMap>) {
        let mut maps = self.maps.lock().unwrap();
        maps.project = project.map(|mut map| {
            map.retain(|id, _| {
                let known = self.params.index(*id).is_some();
                if !known {
                    eprintln!("MIDI state: unknown parameter id {id}");
                }
                known
            });
            map
        });
        maps.publish = true;
    }

    pub fn learn(&self, id: u32) {
        if id == NO_LEARN || self.params.index(id).is_none() {
            return;
        }
        let mut maps = self.maps.lock().unwrap();
        self.cancel_learn();
        self.learn_session.fetch_add(1, Ordering::AcqRel);
        if let Some(audio) = &mut maps.audio {
            while audio.learned.pop().is_ok() {}
        }
        self.learning.store(id, Ordering::Release);
    }

    pub fn learning(&self) -> Option<u32> {
        let target = self.learning.load(Ordering::Acquire);
        (target != NO_LEARN).then_some(target)
    }

    pub fn cancel_learn(&self) {
        self.learning.store(NO_LEARN, Ordering::Release);
    }

    pub fn close_menu(&self) {
        self.cancel_learn();
        self.close_menu.store(true, Ordering::Release);
    }

    pub fn take_menu_close(&self) -> bool {
        self.close_menu.swap(false, Ordering::AcqRel)
    }

    pub fn poll_learn(&self) -> Option<(Source, u8)> {
        let mut maps = self.maps.lock().unwrap();
        self.learning()?;
        let session = self.learn_session.load(Ordering::Acquire);
        let audio = maps.audio.as_mut()?;
        let mut first = None;
        for _ in 0..audio.learned.slots() {
            if let Ok((generation, source, channel)) = audio.learned.pop()
                && generation == session
                && first.is_none()
            {
                first = Some((source, channel));
            }
        }
        let learned = first?;
        (self.learning.swap(NO_LEARN, Ordering::AcqRel) != NO_LEARN).then_some(learned)
    }
}

impl AudioMidi {
    /// Retire the skipped tables as well as the previous active table. Limit the drain
    /// to the available retirement slots so no box can be destroyed on this thread.
    pub fn swap_table(&mut self) -> bool {
        let count = self.pending.slots().min(self.retired.slots());
        if count == 0 {
            return false;
        }
        let mut newest = self.pending.pop().expect("observed a pending table");
        for _ in 1..count {
            let next = self.pending.pop().expect("observed a pending table");
            self.retire(newest);
            newest = next;
        }
        self.mapper.replace_table(&self.table, &newest);
        let old = std::mem::replace(&mut self.table, newest);
        self.retire(old);
        true
    }

    fn retire(&mut self, table: Box<CcTable>) {
        self.retired
            .push(table)
            .unwrap_or_else(|_| unreachable!("reserved retirement slot"));
    }

    pub fn report(&mut self, state: &MidiState, message: Message) -> bool {
        if state.learning().is_none() {
            return false;
        }
        // Acquire the active learn target before reading the session published with it.
        let session = state.learn_session.load(Ordering::Acquire);
        self.learned
            .push((session, message.source, message.channel))
            .is_ok()
    }

    pub fn targets(&self, message: Message) -> TargetCursor {
        self.table.cursor(message)
    }

    pub fn next_target(&self, cursor: &mut TargetCursor) -> Option<usize> {
        self.table.next_target(cursor)
    }

    pub fn value(&mut self, index: usize, message: Message, current: f32) -> Option<f32> {
        self.mapper.apply(&self.table, index, message, current)
    }
}

#[doc(hidden)]
pub mod testing {
    use super::*;
    use std::{
        cell::{Cell, RefCell},
        sync::Arc,
    };

    thread_local! {
        static SKIP_USER_MAP: Cell<bool> = const { Cell::new(false) };
        static LAST: RefCell<Option<Arc<MidiState>>> = const { RefCell::new(None) };
    }

    /// Keep a test host's parameter traffic independent of the player's saved map.
    pub fn skip_user_midi_map_for_next_instance() {
        SKIP_USER_MAP.set(true);
    }

    pub(crate) fn skip_user_map() -> bool {
        SKIP_USER_MAP.replace(false)
    }

    pub(crate) fn created(midi: &Arc<MidiState>) {
        LAST.with_borrow_mut(|last| *last = Some(Arc::clone(midi)));
    }

    pub struct MidiControls(Arc<MidiState>);

    impl MidiControls {
        pub fn of_last_instance() -> Self {
            Self(
                LAST.with_borrow(Clone::clone)
                    .expect("a plugin instance on this thread"),
            )
        }

        pub fn set_project_override(&self, enabled: bool) {
            self.0.set_project_override(enabled);
        }

        pub fn set(&self, id: u32, mapping: Mapping) {
            self.0.set(id, Some(mapping));
        }

        pub fn set_pedal_inverted(&self, pedal: Pedal, inverted: bool) {
            self.0.set_pedal_inverted(pedal, inverted);
        }

        pub fn learn(&self, id: u32) {
            self.0.learn(id);
        }

        pub fn poll_learn(&self) -> Option<(Source, u8)> {
            self.0.poll_learn()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use instruments_piano::params::{A4_ID, GAIN_ID, PARAMETERS, SUSTAIN_ID};

    #[test]
    fn midi_instances_merge_user_edits_and_publish_the_merged_map() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("MIDI map.toml");
        let removed = Mapping::new(Source::Cc(10), 0);
        midi_map_file::save(
            &path,
            &MidiMap::from([(A4_ID, removed)]),
            [false; 3],
            PARAMETERS,
        )
        .unwrap();
        let first = MidiState::with_user_path(PARAMETERS, Some(path.clone()));
        let second = MidiState::with_user_path(PARAMETERS, Some(path.clone()));

        let gain = Mapping::new(Source::Cc(11), 0);
        assert_eq!(first.set(GAIN_ID, Some(gain)), Some(false));
        first.service();
        let sustain = Mapping::new(Source::Cc(12), 0);
        assert_eq!(second.set(SUSTAIN_ID, Some(sustain)), Some(false));
        assert_eq!(second.set(A4_ID, None), Some(false));
        let mut audio = second.activate();
        let published = second.service();

        let merged = MidiMap::from([(GAIN_ID, gain), (SUSTAIN_ID, sustain)]);
        assert_eq!(midi_map_file::load(&path, PARAMETERS), merged);
        assert!(published);
        assert_eq!(second.mapping(GAIN_ID), Some(gain));
        assert_eq!(second.mapping(A4_ID), None);
        assert!(audio.swap_table());
        let message = Message {
            source: gain.source,
            channel: 0,
            value: 127,
        };
        assert_eq!(
            audio.next_target(&mut audio.targets(message)),
            PARAMETERS.index(GAIN_ID)
        );

        // The first instance still has its old copy of A4. Its next unrelated edit
        // must not bring that mapping back.
        assert_eq!(first.set(GAIN_ID, None), Some(false));
        first.service();
        assert_eq!(
            midi_map_file::load(&path, PARAMETERS),
            MidiMap::from([(SUSTAIN_ID, sustain)])
        );
        assert_eq!(first.mapping(SUSTAIN_ID), Some(sustain));
    }

    /// T-143: a polarity is heard at once and saved on the main thread, beside the map.
    #[test]
    fn pedal_polarity_is_saved_beside_the_map() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("MIDI map.toml");
        let open = || MidiState::with_user_path(PARAMETERS, Some(path.clone()));
        let (first, second) = (open(), open());
        first.set_pedal_inverted(Pedal::Sustain, true);
        assert_eq!(first.pedals.load(), [true, false, false]);
        assert_eq!(open().pedals.load(), [false; 3]);
        first.service();
        second.set_pedal_inverted(Pedal::Soft, true);
        let gain = Mapping::new(Source::Cc(11), 0);
        second.set(GAIN_ID, Some(gain));
        // Without an audio side no table is published: the sustain pedal alone wakes the host.
        assert!(second.service());
        assert!(!second.service());
        assert_eq!(second.pedals.load(), [true, false, true]);
        assert_eq!(open().pedals.load(), [true, false, true]);
        assert_eq!(open().mapping(GAIN_ID), Some(gain));
    }
}
