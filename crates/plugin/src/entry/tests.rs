use std::{cell::Cell, path::Path, time::Duration};

use clack_extensions::{
    gui::PluginGui,
    params::PluginParams,
    preset_discovery::prelude::PresetDiscoveryFactory,
    render::{PluginRender, RenderMode},
    state::PluginState,
};
use clack_host::{
    events::event_types::{NoteOnEvent, ParamValueEvent},
    factory::plugin::PluginFactory,
    prelude::*,
};
use instruments_dsp::{Event, Processor, SineVoices, parallel::ExternalPoolHandle};
use instruments_instrument::{Engine, Instrument, InstrumentInfo, presets::ApplyReport, state};
use instruments_params::{Class, EditLimits, ParamDesc, ParamStore, ParamTable, Scale, Snapshot};
use instruments_piano::Piano;

use super::{Factories, Registration};
use crate::gui::Editor;
use clack_host::events::Match;
use clack_plugin::entry::prelude::{Entry, EntryFactories, EntryLoadError};
use std::ffi::CStr;

pub(crate) struct Sine(ParamStore);

thread_local! {
    /// The mode the host's thread last set, and whether the instrument says its worker died.
    static OFFLINE: Cell<bool> = const { Cell::new(false) };
    static WORKER_FAILED: Cell<bool> = const { Cell::new(false) };
    /// How often the engine was told of a change of its first parameter.
    static TOUCHED: Cell<u32> = const { Cell::new(0) };
}

impl Instrument for Sine {
    const INFO: InstrumentInfo = InstrumentInfo {
        id: "sine",
        name: "Sine",
        description: "Test sine instrument",
        preset_extension: "insine",
        factory_presets: &[],
    };
    const GAIN: usize = 1;
    const PARAMETERS: ParamTable = ParamTable::new(&[
        ParamDesc {
            id: 21,
            name: "Touch",
            key: "touch",
            short: "Touch",
            description: "Test setting for touch.",
            group: "",
            unit: "",
            labels: &[],
            min: 0.0,
            max: 1.0,
            default: 1.0,
            scale: Scale::Linear,
            class: Class::AtStrike,
            decimals: 2,
            automatable: true,
        },
        ParamDesc {
            id: 42,
            name: "Gain",
            key: "gain",
            short: "Gain",
            description: "Test setting for gain.",
            group: "",
            unit: "dB",
            labels: &[],
            min: -48.0,
            max: 6.0,
            default: 0.0,
            scale: Scale::Linear,
            class: Class::Smoothed,
            decimals: 1,
            automatable: true,
        },
    ]);
    const EDIT_LIMITS: EditLimits = EditLimits {
        first_note: 0,
        last_note: 127,
        strings_per_note: 0,
        note_records: 0,
        string_records: 0,
    };
    type Engine = SineEngine;
    type LoadedModel = ();
    fn set_loaded_model(&self, _: ()) {}
    fn engine_for_model(&self, _: &()) -> Result<Self::Engine, String> {
        self.engine()
    }

    fn new() -> Result<Self, String> {
        Ok(Self(ParamStore::new(Self::PARAMETERS)))
    }
    fn with_model_directory(_path: &Path) -> Result<Self, String> {
        Err("Sine has no model files".into())
    }
    fn store(&self) -> &ParamStore {
        &self.0
    }
    fn sync_params(&self) {}
    fn param_changed(&self, _index: usize) {}
    fn snapshot(&self) -> Snapshot {
        self.store().snapshot(None)
    }
    fn apply(&self, snapshot: &Snapshot) -> Result<(ApplyReport, Vec<String>), String> {
        self.store().apply_snapshot(snapshot);
        Ok((ApplyReport::default(), Vec::new()))
    }
    fn set_offline(&self, offline: bool, _wait: Duration) {
        OFFLINE.set(offline);
    }
    fn worker_failed(&self) -> bool {
        WORKER_FAILED.get()
    }
    fn validate_preset(_snapshot: &Snapshot) -> Result<(), String> {
        Ok(())
    }
    fn accepts_key(&self, _key: u8) -> bool {
        true
    }
    fn shape_velocity(&self, velocity: f32) -> f32 {
        velocity * self.store().cells()[0].applied_value()
    }
    fn engine(&self) -> Result<Self::Engine, String> {
        Ok(SineEngine(SineVoices::default()))
    }
}

impl Editor for Sine {
    // The existing CLAP fixture still advertises an audio-only plugin.
    const HAS_EDITOR: bool = false;

    type EditorState = ();

    fn editor_state(&self) {}

    fn create_editor(
        _shared: &crate::InstrumentShared<Self>,
        _host: std::sync::Arc<dyn instruments_gui::EditorHost>,
    ) -> Box<dyn instruments_gui::InstrumentEditor> {
        Box::new(SineEditor)
    }
}

struct SineEditor;

impl instruments_gui::InstrumentEditor for SineEditor {
    fn title(&self) -> &str {
        "Sine"
    }

    fn details(&self) -> &str {
        "Test sine instrument"
    }

    fn update(&mut self) -> bool {
        false
    }

    fn dock_height(&self) -> f32 {
        0.0
    }

    fn dock(&mut self, _ui: &mut egui::Ui, _frame: instruments_gui::Frame<'_>) {}

    fn play(&mut self, ui: &mut egui::Ui, frame: instruments_gui::Frame<'_>) {
        instruments_gui::control(ui, frame.params, 0, &|_| true, frame.host, frame.palette);
    }

    fn edit(&mut self, _ui: &mut egui::Ui, _frame: instruments_gui::Frame<'_>) {}

    fn release_notes(&mut self) {}
}

pub(crate) struct SineEngine(SineVoices);

impl Processor for SineEngine {
    fn prepare(&mut self, rate: f64, block: usize) {
        self.0.prepare(rate, block);
    }
    fn reset(&mut self) {
        self.0.reset();
    }
    fn event(&mut self, event: Event) {
        self.0.event(event);
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.0.render(left, right);
    }
    fn is_active(&self) -> bool {
        self.0.is_active()
    }
}

impl Engine for SineEngine {
    type Instrument = Sine;

    fn activate(&mut self, _instrument: &Sine, rate: f64, block: usize) -> Result<(), String> {
        self.prepare(rate, block);
        Ok(())
    }
    fn begin_block(&mut self) {}
    fn end_block(&mut self) {}
    fn choke(&mut self, key: u8) {
        self.event(Event::NoteOff { key });
    }
    fn set_gain(&mut self, gain: f32) {
        self.event(Event::Gain(gain));
        self.reset();
    }
    fn caught(&self, _key: u8) -> bool {
        false
    }
    fn rings_released(&self, _key: u8) -> bool {
        false
    }
    fn threads(&self) -> usize {
        1
    }
    fn set_threads(&mut self, _threads: usize) -> std::io::Result<()> {
        Ok(())
    }
    fn render_segment(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.render(left, right);
    }
    fn render_segment_with_external(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        _handle: &ExternalPoolHandle,
        _request: impl FnMut(usize) -> bool,
    ) {
        self.render_segment(left, right);
    }
    fn initialize_params(&mut self, _instrument: &Sine) {}
    fn apply_params(&mut self, _instrument: &Sine) {}
    fn param_changed(&mut self, _instrument: &Sine, index: usize) {
        if index == 0 {
            TOUCHED.set(TOUCHED.get() + 1);
        }
    }
}

struct TestEntry(Factories);

impl Entry for TestEntry {
    fn new(_path: Option<&CStr>) -> Result<Self, EntryLoadError> {
        Ok(Self(Factories::new([
            Registration::of::<Piano>(),
            Registration::of::<Sine>(),
        ])))
    }

    fn declare_factories<'a>(&'a self, builder: &mut EntryFactories<'a>) {
        self.0.declare(builder);
    }
}

struct Host;

impl HostHandlers for Host {
    type Shared<'a> = ();
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

/// A bounce must not run on live settings unnoticed.
#[test]
fn a_dead_worker_refuses_the_bounce_and_keeps_the_mode() {
    let entry = PluginEntry::load_from_clack::<TestEntry>(c"").unwrap();
    let host = HostInfo::new("instruments-test", "", "", "").unwrap();
    let id = c"org.mathstruct.instruments.sine";
    let mut plugin =
        clack_host::plugin::PluginInstance::<Host>::new(|_| (), |_| (), &entry, id, &host).unwrap();
    let handle = plugin.plugin_handle();
    let render = handle.get_extension::<PluginRender>().unwrap();
    render.set(&handle, RenderMode::Offline).unwrap();
    assert!(OFFLINE.get());
    render.set(&handle, RenderMode::Realtime).unwrap();
    WORKER_FAILED.set(true);
    assert!(render.set(&handle, RenderMode::Offline).is_err());
    assert!(!OFFLINE.get());
    WORKER_FAILED.set(false);
    render.set(&handle, RenderMode::Offline).unwrap();
    assert!(OFFLINE.get());
    WORKER_FAILED.set(true);
    for mode in [RenderMode::Realtime, RenderMode::Offline] {
        assert!(render.set(&handle, mode).is_err());
        assert!(OFFLINE.get());
    }
    WORKER_FAILED.set(false);
}

#[test]
fn second_instrument_renders_and_keeps_its_own_state() {
    let entry = PluginEntry::load_from_clack::<TestEntry>(c"").unwrap();
    let factory = entry.get_factory::<PluginFactory>().unwrap();
    let sine_id = c"org.mathstruct.instruments.sine";
    assert_eq!(factory.plugin_count(), 2);
    assert_eq!(factory.plugin_descriptor(1).unwrap().id(), Some(sine_id));
    let presets = entry.get_factory::<PresetDiscoveryFactory>().unwrap();
    assert_eq!(presets.provider_count(), 2);
    assert_eq!(
        presets.get_provider_descriptor(1).unwrap().id(),
        Some(c"org.mathstruct.instruments.sine.presets"),
    );
    let host = HostInfo::new("instruments-test", "", "", "").unwrap();
    let instantiate = |id| {
        clack_host::plugin::PluginInstance::<Host>::new(|_| (), |_| (), &entry, id, &host).unwrap()
    };
    let mut piano = instantiate(c"org.mathstruct.instruments.piano");
    let piano_handle = piano.plugin_handle();
    let mut piano_state = Vec::new();
    piano_handle
        .get_extension::<PluginState>()
        .unwrap()
        .save(&piano_handle, &mut piano_state)
        .unwrap();

    let mut sine = instantiate(sine_id);
    let handle = sine.plugin_handle();
    let state = handle.get_extension::<PluginState>().unwrap();
    let params = handle.get_extension::<PluginParams>().unwrap();
    assert!(handle.get_extension::<PluginGui>().is_none());
    assert_eq!(params.count(&handle), 2);

    let input = |gain| {
        let mut events = EventBuffer::new();
        events.push(&ParamValueEvent::new(
            0,
            ClapId::new(42),
            Pckn::match_all(),
            gain,
        ));
        events
    };
    let flush = |plugin: &mut clack_host::plugin::PluginInstance<Host>, gain| {
        params.flush(
            &mut plugin.inactive_plugin_handle().unwrap(),
            &input(gain).as_input(),
            &mut EventBuffer::new().as_output(),
        );
    };
    flush(&mut sine, -6.0);
    let handle = sine.plugin_handle();
    let mut saved = Vec::new();
    state.save(&handle, &mut saved).unwrap();
    let Ok(state::State::Wrapped("sine", payload)) = state::unwrap(&saved) else {
        panic!("expected sine state");
    };
    flush(&mut sine, 3.0);
    let handle = sine.plugin_handle();
    for mut invalid in [piano_state.as_slice(), payload] {
        assert!(state.load(&handle, &mut invalid).is_err());
        assert_eq!(params.get_value(&handle, ClapId::new(42)), Some(3.0));
    }
    state.load(&handle, &mut saved.as_slice()).unwrap();
    assert_eq!(params.get_value(&handle, ClapId::new(42)), Some(-6.0));

    let processor = sine
        .activate(
            |_, _| (),
            PluginAudioConfiguration {
                sample_rate: 48_000.0,
                min_frames_count: 1,
                max_frames_count: 64,
            },
        )
        .unwrap();
    let mut processor = processor.start_processing().unwrap();
    let mut out = [[0.0; 64]; 2];
    let mut ports = AudioPorts::with_capacity(2, 1);
    let mut buffers = ports.with_output_buffers([AudioPortBuffer {
        channels: AudioPortBufferType::f32_output_only(out.iter_mut().map(|b| b.as_mut_slice())),
        latency: 0,
    }]);
    let mut events = input(-12.0);
    events.push(&NoteOnEvent::new(
        0,
        Pckn::new(0_u16, 0_u16, 69_u16, Match::All),
        0.9,
    ));
    TOUCHED.set(0);
    let status = processor
        .process(
            &InputAudioBuffers::empty(),
            &mut buffers,
            &events.as_input(),
            &mut EventBuffer::new().as_output(),
            None,
            None,
        )
        .unwrap();
    assert_eq!(status, ProcessStatus::Continue);
    assert!(out[0].iter().any(|sample| sample.abs() > 0.001));
    assert_eq!(out[0], out[1]);
    // The loaded state holds the value the engine had, but it is a command all the same: a pedal
    // may have moved in the meantime what the parameter sets.
    assert_eq!(TOUCHED.get(), 1);
}
