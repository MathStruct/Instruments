use instruments_dsp::{Event, db_to_gain};
use instruments_instrument::{
    AudioEngineSlot, Engine, Instrument, VelocityPrefix, midi_map_file::UserPedals, pedal_event,
};
use instruments_params::{
    ParamTable,
    midi_map::{CcTable, Mapper, Message as Controller, MidiMap, Pedal, PedalInputs},
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub const MAX_PORTS: usize = 8;
const NO_KEY: u8 = 255;
const CAPACITY: usize = 1024;
type Message = [u8; 3];

fn parse(bytes: &[u8]) -> Option<Message> {
    if let &[status @ 0xd0..=0xdf, value @ 0..=127] = bytes {
        return Some([status, value, 0]);
    }
    let &[status, key @ 0..=127, value @ 0..=127] = bytes else {
        return None;
    };
    match status & 0xf0 {
        0x80 | 0x90 => Some([status, key, value]),
        0xe0 => Some([status, key, value]),
        0xb0 if matches!(key, 0..=121 | 123..=127) => Some([status, key, value]),
        _ => None,
    }
}

pub struct Input {
    messages: Producer<Message>,
    overflow: Arc<AtomicBool>,
}
impl Input {
    pub fn send(&mut self, bytes: &[u8]) {
        if let Some(message) = parse(bytes)
            && self.messages.push(message).is_err()
        {
            self.overflow.store(true, Ordering::Release);
        }
    }
}
struct Port {
    slot: usize,
    /// Keys on a screen play what they show; only MIDI is transposed.
    transposed: bool,
    messages: Consumer<Message>,
    overflow: Arc<AtomicBool>,
}
pub struct Ports {
    occupied: [bool; MAX_PORTS],
    pending: Producer<Port>,
    retired: Consumer<Port>,
}
impl Ports {
    pub fn collect_retired(&mut self) {
        while let Ok(port) = self.retired.pop() {
            self.occupied[port.slot] = false;
        }
    }
    pub fn add(&mut self) -> Option<Input> {
        self.add_port(true)
    }
    /// An input whose keys are not transposed, for keys on a screen.
    pub fn add_screen(&mut self) -> Option<Input> {
        self.add_port(false)
    }
    fn add_port(&mut self, transposed: bool) -> Option<Input> {
        self.collect_retired();
        let slot = self.occupied.iter().position(|v| !v)?;
        let (producer, messages) = RingBuffer::new(CAPACITY);
        let overflow = Arc::new(AtomicBool::new(false));
        self.pending
            .push(Port {
                slot,
                transposed,
                messages,
                overflow: overflow.clone(),
            })
            .ok()?;
        self.occupied[slot] = true;
        Some(Input {
            messages: producer,
            overflow,
        })
    }
}
pub(crate) struct Midi {
    ports: [Option<Port>; MAX_PORTS],
    pending: Consumer<Port>,
    retired: Producer<Port>,
    pub(crate) transpose: i8,
    // Sounding key codes by port, channel and played key. NO_KEY means the address is free.
    sounding: [[[u8; 128]; 16]; MAX_PORTS],
    // A bit per channel, indexed by sounding key and port.
    held: [[u16; MAX_PORTS]; 256],
    pedals: PedalInputs<MAX_PORTS>,
    polarity: Arc<UserPedals>,
    velocity_prefix: [VelocityPrefix; MAX_PORTS],
    table: CcTable,
    mapper: Mapper,
}
impl Midi {
    pub fn new(map: &MidiMap, params: ParamTable, polarity: Arc<UserPedals>) -> (Self, Ports) {
        let (added, pending) = RingBuffer::new(MAX_PORTS);
        let (retired, removed) = RingBuffer::new(MAX_PORTS);
        (
            Self {
                ports: Default::default(),
                pending,
                retired,
                transpose: 0,
                sounding: [[[NO_KEY; 128]; 16]; MAX_PORTS],
                held: [[0; MAX_PORTS]; 256],
                pedals: PedalInputs::new(polarity.polarity.load()),
                polarity,
                velocity_prefix: Default::default(),
                table: CcTable::new(map, params),
                mapper: Mapper::new(params),
            },
            Ports {
                occupied: [false; MAX_PORTS],
                pending: added,
                retired: removed,
            },
        )
    }
    pub fn drain<I: Instrument>(&mut self, instrument: &I, engine: &mut AudioEngineSlot<I>) {
        while let Ok(port) = self.pending.pop() {
            let i = port.slot;
            self.ports[i] = Some(port);
        }
        // The ports that went away first: a changed polarity must not move their pedals.
        for slot in 0..MAX_PORTS {
            if let Some(port) = self.ports[slot].take_if(|port| port.messages.is_abandoned()) {
                self.release_port(slot, engine);
                // Each reserved slot has exactly one consumer in flight.
                self.retired
                    .push(port)
                    .unwrap_or_else(|_| unreachable!("retirement ring full"));
            }
        }
        // A polarity the player changed (T-143) moves a pedal that has reported its state.
        let inverted = self.polarity.polarity.load();
        for pedal in Pedal::ALL {
            if let Some(position) = self.pedals.set_inverted(pedal, inverted[pedal as usize]) {
                engine.event(pedal_event(pedal, position));
            }
        }
        for slot in 0..MAX_PORTS {
            let Some(mut port) = self.ports[slot].take() else {
                continue;
            };
            let overflow = port.overflow.swap(false, Ordering::AcqRel);
            for _ in 0..port.messages.slots() {
                let Ok(msg) = port.messages.pop() else { break };
                if !overflow {
                    let transpose = if port.transposed { self.transpose } else { 0 };
                    self.event(slot, msg, transpose, instrument, engine);
                }
            }
            if overflow {
                self.release_port(slot, engine);
            }
            self.ports[slot] = Some(port);
        }
    }
    fn release_port(&mut self, slot: usize, engine: &mut AudioEngineSlot<impl Instrument>) {
        self.velocity_prefix[slot].clear();
        self.sounding[slot].fill([NO_KEY; 128]);
        for (key, holders) in self.held.iter_mut().enumerate() {
            if std::mem::take(&mut holders[slot]) != 0 && holders.iter().all(|&h| h == 0) {
                engine.event(Event::NoteOff { key: key as u8 });
            }
        }
        for pedal in Pedal::ALL {
            if let Some(position) = self.pedals.release(pedal, slot) {
                engine.event(pedal_event(pedal, position));
            }
        }
    }
    fn release(
        &mut self,
        slot: usize,
        channel: usize,
        played: u8,
        engine: &mut AudioEngineSlot<impl Instrument>,
    ) {
        let keys = &mut self.sounding[slot][channel];
        let key = std::mem::replace(&mut keys[usize::from(played)], NO_KEY);
        // Two played keys may converge on one sounding key after a transpose change.
        if key == NO_KEY || keys.contains(&key) {
            return;
        }
        let holders = &mut self.held[usize::from(key)];
        holders[slot] &= !(1 << channel);
        if holders.iter().all(|&h| h == 0) {
            engine.event(Event::NoteOff { key });
        }
    }

    fn event<I: Instrument>(
        &mut self,
        slot: usize,
        [status, key, value]: Message,
        transpose: i8,
        instrument: &I,
        engine: &mut AudioEngineSlot<I>,
    ) {
        let channel = usize::from(status & 15);
        match status & 0xf0 {
            0x90 if value > 0 => {
                let velocity = self.velocity_prefix[slot].take(status & 15, value);
                let next = instrument.route_key(status & 15, key, transpose);
                // A re-strike on the key it already sounds strikes again without a release,
                // as before; one that moved (a transpose change) releases the old key first.
                if next != Some(self.sounding[slot][channel][usize::from(key)]) {
                    self.release(slot, channel, key, engine);
                }
                let Some(sounding) = next else {
                    return;
                };
                self.sounding[slot][channel][usize::from(key)] = sounding;
                let key = sounding;
                self.held[usize::from(key)][slot] |= 1 << channel;
                let velocity = instrument.shape_velocity(velocity).max(f32::MIN_POSITIVE);
                engine.event(Event::NoteOn { key, velocity });
            }
            0x80 | 0x90 => {
                self.velocity_prefix[slot].take(status & 15, value);
                self.release(slot, channel, key, engine);
            }
            0xb0 => match key {
                88 => self.velocity_prefix[slot].set(status & 15, value),
                64 | 66 | 67 => {
                    let pedal = Pedal::from_cc(key).expect("a pedal controller");
                    let position = self.pedals.set(pedal, slot, value);
                    engine.event(pedal_event(pedal, position));
                }
                121 => {
                    for vp in &mut self.velocity_prefix {
                        vp.clear();
                    }
                    self.pedals.clear();
                    for pedal in Pedal::ALL {
                        engine.event(pedal_event(pedal, 0));
                    }
                }
                // all sound off: silence at once, the pedals up and velocity prefix cleared
                120 => {
                    for vp in &mut self.velocity_prefix {
                        vp.clear();
                    }
                    engine.event(Event::AllNotesOff);
                    self.sounding.fill([[NO_KEY; 128]; 16]);
                    self.held.fill([0; MAX_PORTS]);
                    self.pedals.clear();
                }
                // all notes off, also implied by the omni and mono/poly modes (T-119): the
                // keys go up and ring on as the pedals let them
                123..=127 => {
                    self.sounding.fill([[NO_KEY; 128]; 16]);
                    for (key, holders) in self.held.iter_mut().enumerate() {
                        if std::mem::take(holders).iter().any(|&h| h != 0) {
                            engine.event(Event::NoteOff { key: key as u8 });
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
        if let Some(message) = Controller::from_bytes([status, key, value]) {
            let mut mapped = false;
            for index in self.table.targets(message) {
                mapped = true;
                let cell = &instrument.store().cells()[index];
                let epoch = cell.host_epoch();
                if let Some(mapped) =
                    self.mapper
                        .apply(&self.table, index, message, cell.applied_value())
                {
                    cell.publish_from_audio(mapped, epoch);
                    if index == I::GAIN {
                        engine.event(Event::Gain(db_to_gain(mapped)));
                    } else {
                        instrument.param_changed(index);
                        engine.engine_mut().param_changed(instrument, index);
                    }
                }
            }
            if !mapped
                && let Some((index, value)) = instruments_instrument::expression::<I>(message)
            {
                let cell = &instrument.store().cells()[index];
                cell.publish_from_audio(value, cell.host_epoch());
                instrument.param_changed(index);
                engine.engine_mut().param_changed(instrument, index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed() {
        for bytes in [
            &[][..],
            &[0x90, 60],
            &[0x90, 128, 64],
            &[0x90, 60, 128],
            &[0xf0, 60, 64],
            &[0x90, 60, 64, 0],
            &[0xb0, 122, 12],
        ] {
            assert_eq!(parse(bytes), None);
        }
        assert_eq!(parse(&[0x91, 60, 0]), Some([0x91, 60, 0]));
    }
}

#[cfg(test)]
mod playing_tests {
    use super::*;
    use crate::Player;
    use instruments_piano::{Piano, model::model, params::SharedParams};

    fn setup() -> (Player<Piano>, Ports) {
        Player::with_midi_map(
            Piano::from_model(model().unwrap(), SharedParams::default()),
            48000,
            64,
            1,
            0,
            &MidiMap::new(),
        )
        .unwrap()
    }
    fn held(player: &Player<Piano>, key: u8) -> bool {
        player
            .slot
            .engine()
            .key_states()
            .nth(usize::from(key - 21))
            .unwrap()
            .held
    }
    #[test]
    fn transpose_remembers_each_port_channel_and_played_key() {
        let (mut player, mut ports) = setup();
        let mut a = ports.add().unwrap();
        let mut b = ports.add().unwrap();
        a.send(&[0x90, 60, 100]);
        player.render(&mut [], 2);
        player.set_transpose(2);
        a.send(&[0x91, 60, 100]);
        b.send(&[0x90, 60, 100]);
        a.send(&[0x90, 58, 100]); // another address now shares sounding 60
        player.render(&mut [], 2);
        a.send(&[0x90, 60, 100]); // re-strike moves this holder to 62
        player.render(&mut [], 2);
        assert!(held(&player, 60) && held(&player, 62));
        a.send(&[0x80, 58, 0]);
        a.send(&[0x90, 60, 0]);
        player.render(&mut [], 2);
        assert!(!held(&player, 60) && held(&player, 62));
        player.set_transpose(-12);
        b.send(&[0x80, 60, 0]);
        player.render(&mut [], 2);
        assert!(held(&player, 62));
        a.send(&[0x81, 60, 0]);
        player.render(&mut [], 2);
        assert!(!held(&player, 62));
    }

    #[test]
    fn holders_across_ports_and_channels() {
        let (mut player, mut ports) = setup();
        let mut a = ports.add().unwrap();
        let mut b = ports.add().unwrap();
        for status in [0x90, 0x90, 0x91] {
            a.send(&[status, 60, 80]);
        }
        b.send(&[0x90, 60, 80]);
        player.render(&mut [], 2);
        assert!(held(&player, 60));
        a.send(&[0x80, 60, 7]);
        b.send(&[0x90, 60, 0]);
        player.render(&mut [], 2);
        assert!(held(&player, 60));
        a.send(&[0x91, 60, 0]);
        player.render(&mut [], 2);
        assert!(!held(&player, 60));
    }
    #[test]
    fn pedal_travel_and_controllers() {
        let (mut player, mut ports) = setup();
        let mut a = ports.add().unwrap();
        let mut b = ports.add().unwrap();
        for cc in [121, 120, 123, 124, 125, 126, 127] {
            a.send(&[0x90, 60, 100]);
            b.send(&[0x91, 64, 100]);
            for (pedal, value) in [(64, 50), (66, 64), (67, 99)] {
                a.send(&[0xb2, pedal, value]);
            }
            player.render(&mut [], 2);
            let p = player.slot.engine().pedals();
            assert_eq!(p.sustain, 50. / 127.);
            assert!(p.sostenuto);
            assert_eq!(p.soft, 99. / 127.);
            b.send(&[0xb1, cc, 0]);
            player.render(&mut [], 2);
            // T-119: all notes off (123, implied by 124-127) lifts the keys, not the pedals
            let lifted = player.slot.engine().pedals() == Default::default();
            assert_eq!(lifted, cc <= 121, "CC {cc}");
            assert_eq!(held(&player, 60), cc == 121);
            assert_eq!(held(&player, 64), cc == 121);
            assert_eq!(player.slot.engine().active_keys() > 0, cc != 120, "CC {cc}");
            a.send(&[0xb0, 120, 0]);
            player.render(&mut [], 2);
        }
    }
    /// T-143: the pedals the player holds stay down in the engine of a new audio setup.
    #[test]
    fn held_pedals_survive_a_new_setup() {
        for inverted in [false, true] {
            let (mut player, mut ports) = setup();
            let pedals = player.pedals().clone();
            for pedal in Pedal::ALL {
                pedals.set(pedal, inverted).unwrap();
            }
            let mut a = ports.add().unwrap();
            for cc in [64, 66, 67] {
                a.send(&[0xb0, cc, if inverted { 0 } else { 127 }]);
            }
            player.render(&mut [], 2);
            let mut player = match player.reconfigure(48_000, 128, 1, 0) {
                Ok(player) => player,
                Err((error, _)) => panic!("{error}"),
            };
            let down = |player: &Player<Piano>| {
                let p = player.slot.engine().pedals();
                (p.sustain, p.sostenuto, p.soft)
            };
            assert_eq!(down(&player), (1., true, 1.));
            assert!(player.slot.engine().sustain_engaged());
            let mut out = [0.; 256];
            player.render(&mut out, 2);
            assert!(out.iter().all(|&v| v == 0.), "the switch is silent");
            for cc in [64, 66, 67] {
                a.send(&[0xb0, cc, if inverted { 127 } else { 0 }]);
            }
            player.render(&mut [], 2);
            assert_eq!(down(&player), (0., false, 0.));
        }
    }
    /// T-143: turning round the pedal of an input that has just gone does not press it.
    #[test]
    fn a_disconnected_pedal_does_not_move_when_turned_round() {
        let heard = |turn: bool| {
            let (mut player, mut ports) = setup();
            let pedals = player.pedals().clone();
            let mut a = ports.add().unwrap();
            a.send(&[0xb0, 64, 0]);
            player.render(&mut [], 2);
            drop(a);
            if turn {
                pedals.set(Pedal::Sustain, true).unwrap();
            }
            let mut all = Vec::new();
            for _ in 0..200 {
                let mut out = [0.; 128];
                player.render(&mut out, 2);
                all.extend(out);
            }
            assert_eq!(player.slot.engine().pedals().sustain, 0.);
            all
        };
        assert!(heard(true) == heard(false));
    }
    /// T-143: an inverted pedal mirrors its travel and is up until it moves (D1); turning it
    /// round takes effect at once.
    #[test]
    fn inverted_pedals() {
        use assert_no_alloc::assert_no_alloc;

        let (mut player, mut ports) = setup();
        let pedals = player.pedals().clone();
        let mut a = ports.add().unwrap();
        for pedal in Pedal::ALL {
            pedals.set(pedal, true).unwrap();
        }
        player.render(&mut [], 2);
        assert_eq!(player.slot.engine().pedals(), Default::default());
        for (value, travel, down) in [(0, 1., true), (127, 0., false), (27, 100. / 127., true)] {
            for cc in [64, 66, 67] {
                a.send(&[0xb0, cc, value]);
            }
            assert_no_alloc(|| player.render(&mut [], 2));
            let p = player.slot.engine().pedals();
            assert_eq!((p.sustain, p.sostenuto, p.soft), (travel, down, travel));
        }
        // CC 121, CC 120 and a port that goes away mean up, not value 0.
        for cc in [121, 120] {
            a.send(&[0xb0, 64, 0]);
            a.send(&[0xb0, cc, 0]);
            player.render(&mut [], 2);
            assert_eq!(player.slot.engine().pedals(), Default::default(), "CC {cc}");
        }
        let mut b = ports.add().unwrap();
        b.send(&[0xb0, 64, 0]);
        player.render(&mut [], 2);
        assert_eq!(player.slot.engine().pedals().sustain, 1.);
        drop(b);
        player.render(&mut [], 2);
        assert_eq!(player.slot.engine().pedals().sustain, 0.);
        // A pedal that rests at 127 lifts the dampers until its polarity is put right.
        pedals.set(Pedal::Sustain, false).unwrap();
        a.send(&[0xb0, 64, 127]);
        player.render(&mut [], 2);
        assert_eq!(player.slot.engine().pedals().sustain, 1.);
        pedals.set(Pedal::Sustain, true).unwrap();
        assert_no_alloc(|| player.render(&mut [], 2));
        assert_eq!(player.slot.engine().pedals().sustain, 0.);
    }
    /// T-119: after an All Notes Off the key can be struck and released again as usual.
    #[test]
    fn all_notes_off_forgets_the_holders() {
        let (mut player, mut ports) = setup();
        let mut a = ports.add().unwrap();
        let mut b = ports.add().unwrap();
        a.send(&[0x90, 60, 100]);
        b.send(&[0x91, 60, 100]);
        player.render(&mut [], 2);
        b.send(&[0xb0, 123, 0]);
        player.render(&mut [], 2);
        assert!(!held(&player, 60));
        a.send(&[0x90, 60, 100]);
        player.render(&mut [], 2);
        assert!(held(&player, 60));
        a.send(&[0x80, 60, 0]);
        player.render(&mut [], 2);
        assert!(!held(&player, 60));
    }
    /// T-119: CC 88 refines the next strike of its own port and channel, once.
    #[test]
    fn high_resolution_velocity_prefix() {
        let strike = |messages: &[(usize, [u8; 3])]| {
            let (mut player, mut ports) = setup();
            let mut inputs = [ports.add().unwrap(), ports.add().unwrap()];
            for (port, message) in messages {
                inputs[*port].send(message);
            }
            let mut out = vec![0f32; 2 * 4800];
            player.render(&mut out, 2);
            out
        };
        let on = (0, [0x90, 60, 64]);
        let plain = strike(&[on]);
        let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
        assert!(energy(&plain) > 0.);
        assert!(energy(&strike(&[(0, [0xb0, 88, 64]), on])) > energy(&plain));
        assert!(strike(&[(1, [0xb0, 88, 64]), on]) == plain);
        assert!(strike(&[(0, [0xb1, 88, 64]), on]) == plain);
        assert!(strike(&[(0, [0xb0, 88, 64]), (0, [0x80, 72, 0]), on]) == plain);
        // Review L1: CC 121 (Reset All Controllers) and CC 120 (All Sound Off) clear pending CC 88,
        // including across channels and across ports (matching global pedal/panic semantics).
        assert!(strike(&[(0, [0xb0, 88, 64]), (0, [0xb0, 121, 0]), on]) == plain);
        assert!(strike(&[(0, [0xb0, 88, 64]), (0, [0xb1, 121, 0]), on]) == plain);
        assert!(strike(&[(0, [0xb0, 88, 64]), (0, [0xb0, 120, 0]), on]) == plain);
        assert!(strike(&[(0, [0xb0, 88, 64]), (0, [0xb1, 120, 0]), on]) == plain);
        for cc in [120u8, 121] {
            let (mut player, mut ports) = setup();
            let mut p0 = ports.add().unwrap();
            let mut p1 = ports.add().unwrap();
            p0.send(&[0xb0, 88, 64]);
            p1.send(&[0xb1, cc, 0]);
            player.render(&mut [], 2); // drains port 0 then port 1 (CC 120/121 clears port 0's prefix)
            p0.send(&on.1);
            let mut out = vec![0f32; 2 * 4800];
            player.render(&mut out, 2);
            assert!(out == plain, "cross-port CC {cc} left port 0 prefix");
        }
    }
    /// Review finding 7: a pedal is up once no port holds it down.
    #[test]
    fn one_pedal_on_two_ports() {
        let (mut player, mut ports) = setup();
        let mut a = ports.add().unwrap();
        let mut b = ports.add().unwrap();
        a.send(&[0xb0, 64, 127]);
        b.send(&[0xb0, 64, 60]);
        player.render(&mut [], 2);
        assert_eq!(player.slot.engine().pedals().sustain, 1.);
        b.send(&[0xb0, 64, 0]);
        player.render(&mut [], 2);
        assert_eq!(player.slot.engine().pedals().sustain, 1.);
        b.send(&[0xb0, 64, 60]);
        drop(b);
        player.render(&mut [], 2);
        assert_eq!(player.slot.engine().pedals().sustain, 1.);
        a.send(&[0xb0, 64, 0]);
        player.render(&mut [], 2);
        assert_eq!(player.slot.engine().pedals().sustain, 0.);
    }
    #[test]
    fn overflow_and_removal_release_only_owned_keys_and_pedals() {
        for overflow in [true, false] {
            let (mut player, mut ports) = setup();
            let mut a = ports.add().unwrap();
            let mut b = ports.add().unwrap();
            for key in [60, 62] {
                a.send(&[0x90, key, 100]);
            }
            b.send(&[0x93, 62, 100]);
            a.send(&[0xb0, 64, 127]);
            b.send(&[0xb0, 67, 127]);
            player.render(&mut [], 2);
            if overflow {
                for _ in 0..1025 {
                    a.send(&[0x91, 70, 100]);
                }
            } else {
                drop(a);
            }
            player.render(&mut [], 2);
            assert!(!held(&player, 60));
            assert!(held(&player, 62));
            assert!(!held(&player, 70));
            assert_eq!(player.slot.engine().pedals().sustain, 0.);
            assert_eq!(player.slot.engine().pedals().soft, 1.);
        }
    }
}

#[cfg(test)]
mod tuning_tests {
    use super::*;
    use crate::Player;
    use instruments_params::TuningFiles;
    use instruments_piano::dsp::{ExternalTuning, Settings};
    use instruments_piano::{
        Piano,
        model::model,
        params::{MTS, SharedParams, TUNING},
    };

    #[derive(Debug)]
    struct Master;
    impl ExternalTuning for Master {
        fn note_frequencies(&self, out: &mut [f64; 128]) -> bool {
            for (note, f) in out.iter_mut().enumerate() {
                *f = 440. * 2f64.powf((note as f64 - 69.) / 12.);
            }
            true
        }
        fn has_master(&self) -> bool {
            true
        }
        fn should_filter_note(&self, note: u8) -> bool {
            note == 60
        }
        fn scale_name(&self) -> Option<String> {
            None
        }
    }

    #[test]
    fn followed_master_overrides_scala_key_map() {
        for follow in [false, true] {
            let params = SharedParams::default();
            let files = TuningFiles {
                scl_name: "equal.scl".into(),
                scl: "Equal\n12\n100.\n200.\n300.\n400.\n500.\n600.\n700.\n800.\n900.\n1000.\n1100.\n2/1\n".into(),
                kbm_name: "white.kbm".into(),
                kbm: "12\n0\n127\n60\n69\n440\n7\n0\nx\n1\nx\n2\n3\nx\n4\nx\n5\nx\n6\n".into(),
            };
            params
                .scala
                .install(&params.recompute, Some(files))
                .unwrap();
            params.store.cells()[TUNING].set_from_host(Settings::TUNING_SCALA as f32);
            params.store.cells()[MTS].set_from_host(u8::from(follow) as f32);
            params.recompute.set_external(Arc::new(Master));
            let (mut player, mut ports) = Player::with_midi_map(
                Piano::from_model(model().unwrap(), params),
                48000,
                32,
                1,
                0,
                &MidiMap::new(),
            )
            .unwrap();
            let mut input = ports.add().unwrap();
            for key in [60, 61] {
                input.send(&[0x90, key, 100]);
            }
            player.render(&mut [], 2);
            let mut states = player.slot.engine().key_states().skip(60 - 21);
            assert_eq!(states.next().unwrap().held, !follow);
            assert_eq!(states.next().unwrap().held, follow);
        }
    }
}

#[cfg(test)]
mod organ_tests {
    use crate::Player;
    use instruments_instrument::Instrument;
    use instruments_params::midi_map::{Mapping, MidiMap, Source};
    use instruments_pipe_organ::{PipeOrgan, keys::Division, params::EXPRESSION};

    /// O-005: the channel chooses the keyboard, and controller 11 is the swell pedal unless the
    /// MIDI map gives it another task.
    #[test]
    fn channels_play_the_keyboards_and_controller_11_the_swell_box() {
        let mut mapped = MidiMap::new();
        mapped.insert(1, Mapping::new(Source::Cc(11), 0));
        for (map, moves) in [(MidiMap::new(), true), (mapped, false)] {
            let (mut player, mut ports) =
                Player::with_midi_map(PipeOrgan::new().unwrap(), 48_000, 64, 1, 0, &map).unwrap();
            let mut port = ports.add().unwrap();
            let held = |player: &Player<PipeOrgan>| {
                Division::ALL.map(|division| player.slot.engine().held_keys(division))
            };
            let mut out = vec![0.0; 256];
            for channel in 0..3 {
                port.send(&[0x90 | channel, 48, 100]);
            }
            player.render(&mut out, 2);
            assert_eq!(held(&player), [1 << 12; 3]);
            port.send(&[0x81, 48, 0]);
            port.send(&[0xb0, 11, 0]);
            player.render(&mut out, 2);
            let on = |division| held(&player)[division as usize] != 0;
            assert!(on(Division::Great) && on(Division::Pedal) && !on(Division::Swell));
            let cell = &player.instrument().store().cells()[EXPRESSION];
            assert_eq!(cell.applied_value() == 0.0, moves);
        }
    }
}
