use super::*;
use instruments_gui::ParamAccess;
use instruments_piano::{editor::PianoBackend, params::*};
use instruments_remote_protocol::{ParamValue, PianoInit};
fn app() -> RemoteApp {
    let mut app = RemoteApp::new();
    app.handle_server_message(hello("piano", "Piano"));
    app
}
fn backend(app: &RemoteApp) -> &views::RemotePianoBackend {
    let view: &dyn std::any::Any = app.view.as_ref();
    &view.downcast_ref::<views::PianoView>().unwrap().backend
}
fn hello(id: &str, name: &str) -> S {
    S::Hello {
        models: Default::default(),
        disabled_reasons: vec![],
        protocol_version: PROTOCOL_VERSION,
        instrument_id: id.into(),
        instrument_name: name.into(),
        title: format!("{name} · Test"),
        attribution: "Test".into(),
        paired: false,
        params: vec![],
        values: vec![ParamValue {
            id: GAIN_ID,
            value: -3.,
        }],
        transpose: 0,
        inverted_pedals: [true, false, false],
        piano: Some(PianoInit::default()),
        cjk_font_url: Some("/font".into()),
    }
}
#[test]
fn round_trip() {
    let mut a = app();
    a.params.set(GAIN, 4.);
    assert!(!a.params.set_gesture(GAIN, true));
    assert_eq!(a.params.value(GAIN), -3.);
    backend(&a).set_note_edits(&Default::default());
    assert!(a.take_outgoing().is_empty());
    a.submit_pairing_code("123456");
    assert_eq!(
        a.take_outgoing(),
        [C::Pair {
            code: "123456".into()
        }]
    );
    a.handle_server_message(S::Paired {
        ok: true,
        error: None,
        rate_limited: false,
    });
    a.params.set_gesture(GAIN, true);
    a.params.set(GAIN, 99.);
    a.handle_server_message(S::ParamChanged {
        id: GAIN_ID,
        value: -1.,
    });
    assert_eq!(a.params.value(GAIN), GAIN_MAX_DB);
    a.params.set_gesture(GAIN, false);
    assert_eq!(a.params.value(GAIN), -1.);
    assert_eq!(
        a.take_outgoing(),
        [
            C::GestureBegin { id: GAIN_ID },
            C::SetParam {
                id: GAIN_ID,
                value: GAIN_MAX_DB
            },
            C::GestureEnd { id: GAIN_ID }
        ]
    );
    a.handle_server_message(S::ParamChanged {
        id: GAIN_ID,
        value: -2.,
    });
    assert_eq!(a.params.value(GAIN), -2.);
    a.handle_server_message(S::TransposeChanged { transpose: 12 });
    assert_eq!(a.transpose, 12);
    // T-143: the server's word counts, a click only asks for it
    assert_eq!(a.host.inverted_pedals(), Some([true, false, false]));
    a.host.set_pedal_inverted(Pedal::Soft, true);
    assert_eq!(a.host.inverted_pedals(), Some([true, false, false]));
    assert_eq!(
        a.take_outgoing(),
        [C::SetPedalInverted {
            pedal: Pedal::Soft.into(),
            inverted: true
        }]
    );
    a.handle_server_message(S::InvertedPedalsChanged {
        inverted_pedals: [true, false, true],
    });
    assert_eq!(a.host.inverted_pedals(), Some([true, false, true]));
    a.notes.press(60, 100);
    a.notes.release(60);
    a.drain_notes();
    a.release_notes();
    assert_eq!(
        a.take_outgoing(),
        [
            C::NoteOn {
                key: 60,
                velocity: 100
            },
            C::NoteOff { key: 60 },
            C::ReleaseAllNotes
        ]
    );
    a.handle_server_message(S::Telemetry {
        active_voices: 0,
        active_partials: 0,
        latency_samples: 0,
        sample_rate_hz: 48000,
        cpu_load_percent: 0.,
        held: [1, 0, 0, 0],
        sounding: [1, 0, 0, 0],
        sustain: 50,
        sostenuto: false,
        soft: 12,
        peaks: [0.5, 0.2],
        rotor_hz: None,
    });
    assert_eq!(a.latest_peaks, [0.5, 0.2]);
    a.set_connection_status(ConnectionStatus::Disconnected { retry_in_secs: 1 });
    assert!(!a.paired);
}
#[test]
fn layouts_and_font() {
    let mut a = app();
    for (w, h) in [(360., 740.), (500., 600.), (720., 400.), (1100., 700.)] {
        let ctx = egui::Context::default();
        instruments_gui::configure(&ctx);
        for open in [false, true] {
            a.keys_open_on_phone = open;
            for (tab, details) in [(Tab::Play, false), (Tab::Edit, false), (Tab::Play, true)] {
                a.tab = tab;
                a.details_open = details;
                for _ in 0..2 {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(w, h),
                            )),
                            ..Default::default()
                        },
                        |ui| a.draw(ui),
                    );
                    output.textures_delta.clear();
                    assert!(!output.shapes.is_empty());
                }
            }
            a.pair(true);
        }
    }
    assert!(a.take_cjk_font_request().is_none());
    i18n::set_language(Language::SimplifiedChinese);
    assert_eq!(a.take_cjk_font_request().as_deref(), Some("/font"));
    assert!(a.take_cjk_font_request().is_none());
    let ctx = egui::Context::default();
    a.install_cjk_font_bytes(
        &ctx,
        Ok(include_bytes!("../../gui/assets/fonts/InstrumentsKaiSC-Subset.ttf").to_vec()),
    );
    assert!(i18n::has_cjk_font(&ctx));
    i18n::set_language(Language::English);
}

#[test]
fn header_fits_phone() {
    let ctx = egui::Context::default();
    instruments_gui::configure(&ctx);
    let mut a = app();
    a.models.models = vec![models::ModelEntryView::default(); 2];
    for paired in [false, true] {
        a.pair(paired);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360., 740.),
                )),
                ..Default::default()
            },
            |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        let width = ui.available_width();
                        a.header(ui, Palette::LIGHT);
                        assert!(
                            ui.min_rect().width() <= width + 1.,
                            "{} > {width}",
                            ui.min_rect().width()
                        );
                    });
            },
        );
        output.textures_delta.clear();
    }
}

#[test]
fn hiding_dock_on_resize_releases_keys() {
    let mut a = app();
    a.pair(true);
    let ctx = egui::Context::default();
    instruments_gui::configure(&ctx);
    let draw = |a: &mut RemoteApp, size| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ui| a.draw(ui),
        );
        output.textures_delta.clear();
    };
    draw(&mut a, egui::vec2(720., 400.));
    a.notes.press(60, 100);
    a.drain_notes();
    assert!(a.take_outgoing().contains(&C::NoteOn {
        key: 60,
        velocity: 100
    }));
    draw(&mut a, egui::vec2(360., 740.));
    assert!(a.take_outgoing().contains(&C::ReleaseAllNotes));
}

#[test]
fn local_edit_supersedes_deferred_update() {
    let mut a = app();
    a.pair(true);
    a.params.set_gesture(GAIN, true);
    a.params.apply_server_value(GAIN_ID, -2.);
    a.params.set(GAIN, -4.);
    a.params.set_gesture(GAIN, false);
    assert_eq!(a.params.value(GAIN), -4.);
}

#[test]
fn model_change_replaces_piano_metadata_reasons_and_telemetry() {
    let mut a = app();
    let init = PianoInit {
        undamped: [0, 7],
        string_counts: Some(vec![3; 88]),
        ..Default::default()
    };
    let model = models::ModelEntryView {
        key: "physical".into(),
        display_name: "Grand".into(),
        capabilities: models::ModelCapabilityBadges {
            per_string_edits: true,
            ..Default::default()
        },
        ..Default::default()
    };
    a.handle_server_message(S::ModelsChanged {
        models: ToolboxStateView {
            active_key: model.key.clone(),
            models: vec![model],
            ..Default::default()
        },
        title: "Piano · Grand".into(),
        piano_init: Some(init.clone()),
        attribution: "Credit".into(),
        disabled_reasons: vec![(GAIN_ID, "reason.room_off".into())],
    });
    assert_eq!(backend(&a).state.lock().unwrap().init, init);
    assert_eq!(a.view.editor().title(), "Piano · Grand");
    assert_eq!(a.view.editor().details(), "Credit");
    assert!(a.models.active().unwrap().capabilities.per_string_edits);
    assert_eq!(
        a.params.param_disabled_reason(GAIN).as_deref(),
        Some("reason.room_off")
    );
    a.handle_server_message(S::DisabledReasonsChanged {
        disabled_reasons: vec![],
    });
    assert_eq!(a.params.param_disabled_reason(GAIN), None);
    a.handle_server_message(S::Telemetry {
        active_voices: 3,
        active_partials: 270,
        latency_samples: 40,
        sample_rate_hz: 48000,
        cpu_load_percent: 12.5,
        held: [0; 4],
        sounding: [0; 4],
        sustain: 0,
        sostenuto: false,
        soft: 0,
        peaks: [0.; 2],
        rotor_hz: None,
    });
    assert_eq!(a.telemetry.active_partials, 270);
    assert_eq!(a.telemetry.cpu_load_percent, 12.5);
}

/// *Setup* (T-112 C): opening it asks for the state when paired, the page draws at every
/// width, *Apply* sends the edited choice, and a new state replaces the draft.
#[test]
fn setup_page_asks_draws_and_applies() {
    use instruments_remote_protocol::setup::{AudioSystemWire, SetupChoice, SetupWire};
    let mut a = app();
    a.open_setup();
    assert!(a.take_outgoing().is_empty(), "unpaired: nothing asked");
    a.pair(true);
    a.open_setup();
    assert_eq!(a.take_outgoing(), [C::GetSetup]);
    let wire = SetupWire {
        systems: vec![AudioSystemWire {
            key: "pipewire".into(),
            label: "PipeWire".into(),
            running: true,
            devices: vec![("pipewire:sink_default".into(), "Default sink".into())],
        }],
        midi_ports: vec!["Keystation 88".into()],
        choice: SetupChoice {
            buffer: 128,
            rt_priority: 70,
            ble_name: "Instruments".into(),
            ..Default::default()
        },
        playing: Some((
            "PipeWire".into(),
            "default_output".into(),
            48_000,
            Some(128),
        )),
        ble_available: true,
        overridden: vec!["buffer".into()],
        saved: true,
        error: Some("device busy".into()),
        ..Default::default()
    };
    a.handle_server_message(S::SetupChanged {
        setup: wire.clone(),
    });
    for (w, h) in [(360., 740.), (1100., 700.)] {
        let ctx = egui::Context::default();
        instruments_gui::configure(&ctx);
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, h),
                    )),
                    ..Default::default()
                },
                |ui| a.draw(ui),
            );
            output.textures_delta.clear();
            assert!(!output.shapes.is_empty());
        }
    }
    assert!(a.setup_open);
    // A draft change becomes a SetSetup.
    a.setup.draft_mut().buffer = 256;
    let sent = a.setup.apply();
    assert_eq!(
        sent,
        Some(C::SetSetup {
            base: wire.choice.clone(),
            choice: SetupChoice {
                buffer: 256,
                ..wire.choice.clone()
            }
        })
    );
    // The answer replaces the draft; switching tabs closes the page.
    a.handle_server_message(S::SetupChanged { setup: wire });
    assert_eq!(a.setup.draft_mut().buffer, 128);
    a.select_tab(Tab::Play);
    assert!(!a.setup_open);
}

#[test]
fn remote_physical_values_refresh_immediately_and_ignore_stale_replies() {
    use instruments_piano::{
        dsp::readouts::{InstrumentReadout, KeyReadout, PhysicalValues},
        dsp::{NoteEdits, NoteField, StringEdits, StringField},
        editor::PianoBackend,
    };
    let make_values = |f0_hz: f64| {
        serde_json::to_value(PhysicalValues {
            instrument: InstrumentReadout::default(),
            key: KeyReadout {
                midi: 60,
                f0_hz: Some(f0_hz),
                free_t60_s: Some(5.0),
                damped_t60_s: Some(1.0),
                inharmonicity_b: None,
                contact_mf_ms: 2.0,
                hammer: None,
                modal_mass_g: None,
                unison_beat_hz: None,
                geometry: None,
                strings: Vec::new(),
            },
            baseline: None,
            brightness_factor: 1.0,
            felt_k_neutral_n_mm_p: None,
            felt_stiffness_exponent: None,
        })
        .unwrap()
    };

    let mut a = app();
    a.pair(true);
    let _ = backend(&a).physical_values(60);
    assert_eq!(a.take_outgoing(), [C::GetPhysicalValues { note: 60 }]);

    // Without any edit, a second query inside 500 ms does not re-send.
    let _ = backend(&a).physical_values(60);
    assert!(a.take_outgoing().is_empty());

    // Unrelated parameters (e.g. Gain) do not invalidate physical readouts.
    a.handle_server_message(S::ParamChanged {
        id: GAIN_ID,
        value: -3.0,
    });
    let _ = backend(&a).physical_values(60);
    assert!(a.take_outgoing().is_empty());

    // A readout-affecting ParamChanged invalidates, sends a fresh request, and ignores the
    // older in-flight reply for the same note.
    a.handle_server_message(S::ParamChanged {
        id: SUSTAIN_ID,
        value: 1.5,
    });
    let _ = backend(&a).physical_values(60);
    assert_eq!(a.take_outgoing(), [C::GetPhysicalValues { note: 60 }]);
    // Reply #1 (stale, from before Sustain changed) is ignored.
    a.handle_server_message(S::PhysicalValues {
        note: 60,
        values: make_values(261.6),
    });
    assert!(backend(&a).physical_values(60).is_none());
    // Reply #2 (fresh) is accepted.
    a.handle_server_message(S::PhysicalValues {
        note: 60,
        values: make_values(262.0),
    });
    assert_eq!(
        backend(&a).physical_values(60).unwrap().key.f0_hz,
        Some(262.0)
    );

    // ParamsChanged with a readout-affecting parameter invalidates too.
    a.handle_server_message(S::ParamsChanged {
        values: vec![instruments_remote_protocol::ParamValue {
            id: A4_ID,
            value: 442.0,
        }],
    });
    let _ = backend(&a).physical_values(60);
    assert_eq!(a.take_outgoing(), [C::GetPhysicalValues { note: 60 }]);

    // Local Note and String edits both invalidate immediately.
    let mut notes = NoteEdits::default();
    notes.set(60, NoteField::HammerMass, 1.2);
    backend(&a).set_note_edits(&notes);
    let _ = a.take_outgoing();
    let _ = backend(&a).physical_values(60);
    assert_eq!(a.take_outgoing(), [C::GetPhysicalValues { note: 60 }]);

    let mut strings = StringEdits::default();
    strings.set(60, 0, StringField::Detune, 2.0);
    backend(&a).set_string_edits(&strings);
    let _ = a.take_outgoing();
    let _ = backend(&a).physical_values(60);
    assert_eq!(a.take_outgoing(), [C::GetPhysicalValues { note: 60 }]);

    // Server PianoEditsChanged invalidates immediately.
    a.handle_server_message(S::PianoEditsChanged {
        note_edits: Some(vec![]),
        string_edits: None,
        mts_has_master: None,
        mts_scale_name: None,
        scala_name: None,
        scala_description: None,
        scala_has_mapping: None,
    });
    let _ = backend(&a).physical_values(60);
    assert_eq!(a.take_outgoing(), [C::GetPhysicalValues { note: 60 }]);

    // Before Hello / while disconnected, no GetPhysicalValues is queued; disconnect resets state.
    let mut disconnected = RemoteApp::new();
    assert!(backend(&disconnected).physical_values(60).is_none());
    assert!(disconnected.take_outgoing().is_empty());
    a.set_connection_status(ConnectionStatus::Disconnected { retry_in_secs: 1 });
    assert!(backend(&a).physical_values(60).is_none());
    assert!(a.take_outgoing().is_empty());
}

/// T-143: the page tells that a protocol 4 server is another version, instead of dropping its
/// greeting and waiting forever.
#[test]
fn older_servers_greeting_is_understood_as_incompatible() {
    let mut json = serde_json::to_value(hello("piano", "Piano")).unwrap();
    let hello = json.as_object_mut().unwrap();
    let hello = match hello.get_mut("data") {
        Some(data) => data.as_object_mut().unwrap(),
        None => hello,
    };
    hello.insert("protocol_version".into(), 4.into());
    assert!(hello.remove("inverted_pedals").is_some());
    let mut a = RemoteApp::new();
    a.handle_server_message(serde_json::from_value(json).unwrap());
    assert!(a.pairing_error.as_deref().unwrap().contains("Incompatible"));
}

/// O-008: the server's `Hello` picks the editor, with its parameters and its keyboards.
#[test]
fn hello_shows_the_editor_of_the_instrument_that_plays() {
    use instruments_pipe_organ::{keys::Division, params as organ};
    let mut a = app();
    a.pair(true);
    a.notes.press(60, 100);
    a.handle_server_message(hello("pipe-organ", "Pipe Organ"));
    assert!(!a.paired, "this greeting pairs nobody");
    a.drain_notes();
    assert!(a.take_outgoing().is_empty(), "the piano's key is let go");
    a.pair(true);
    assert_eq!(a.view.editor().title(), "Pipe Organ · Test");
    let desc = &organ::PARAMETERS.entries()[organ::EXPRESSION];
    a.handle_server_message(S::ParamChanged {
        id: desc.id,
        value: desc.min,
    });
    assert_eq!(a.params.value(organ::EXPRESSION), desc.min);

    let swell = Division::Swell.code(0).unwrap();
    let mut held = [0; 4];
    held[usize::from(swell / 64)] = 1 << (swell % 64);
    a.handle_server_message(S::Telemetry {
        active_voices: 7,
        active_partials: 0,
        latency_samples: 0,
        sample_rate_hz: 48000,
        cpu_load_percent: 0.,
        held,
        sounding: held,
        sustain: 0,
        sostenuto: false,
        soft: 0,
        peaks: [0.; 2],
        rotor_hz: None,
    });
    assert!(a.view.editor_mut().update(), "a key is down");

    lowest_key_plays(&mut a, Division::Pedal.code(0).unwrap());

    a.handle_server_message(hello("piano", "Piano"));
    assert_eq!(a.view.editor().title(), "Piano · Test");
    assert_eq!(a.params.value(GAIN), -3.);
}

/// The lowest key of the lowest keyboard, at every width, plays `code`.
fn lowest_key_plays(a: &mut RemoteApp, code: u8) {
    a.keys_open_on_phone = true;
    for (w, h) in [(360., 740.), (720., 400.), (1100., 700.)] {
        let ctx = egui::Context::default();
        instruments_gui::configure(&ctx);
        let draw = |a: &mut RemoteApp, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| a.draw(ui)).textures_delta.clear();
        };
        for tab in [Tab::Edit, Tab::Play] {
            a.tab = tab;
            draw(a, vec![]);
            draw(a, vec![]);
        }
        a.take_outgoing();
        let pos = egui::pos2(16. + 76. + 3., h - 8. - 16. - 6.);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        draw(a, vec![egui::Event::PointerMoved(pos)]);
        draw(a, vec![button(true)]);
        draw(a, vec![button(false)]);
        draw(a, vec![]);
        let sent = a.take_outgoing();
        assert!(
            matches!(sent[..], [C::NoteOn { key, .. }, C::NoteOff { key: up }]
                if key == code && up == code),
            "{w}: {sent:?}"
        );
    }
}

/// T-133: the electric organs draw and play on the remote, and show what the server holds.
#[test]
fn electric_organs_draw_and_play() {
    for (id, name, lowest) in [
        ("tonewheel-organ", "Tonewheel Organ", 192),
        ("drawbar-combo-organ", "Drawbar Combo Organ", 48),
        ("tab-combo-organ", "Tab Combo Organ", 36),
    ] {
        let mut a = app();
        a.handle_server_message(hello(id, name));
        a.pair(true);
        assert_eq!(a.view.editor().title(), name);
        let mut held = [0; 4];
        held[usize::from(lowest / 64)] = 1 << (lowest % 64);
        let telemetry = |held| S::Telemetry {
            active_voices: 1,
            active_partials: 0,
            latency_samples: 0,
            sample_rate_hz: 48000,
            cpu_load_percent: 0.,
            held,
            sounding: held,
            sustain: 0,
            sostenuto: false,
            soft: 0,
            peaks: [0.; 2],
            rotor_hz: Some([6.6, 5.7]),
        };
        a.handle_server_message(telemetry(held));
        assert!(a.view.editor_mut().update(), "{id}: a key is down");
        a.handle_server_message(telemetry([0; 4]));
        a.view.editor_mut().update();
        assert!(!a.view.editor_mut().update(), "{id}: nothing moves");
        lowest_key_plays(&mut a, lowest);
    }
}

/// E-013: the electric piano's keyboard has the keys of the model that plays, from the greeting
/// on and after a switch.
#[test]
fn the_electric_piano_shows_the_keys_of_its_model() {
    use instruments_remote_protocol::{ModelEntryWire, ModelsStateWire};
    let models = |active: &str| {
        let model = |key: &str, keys| {
            let mut entry = ModelEntryWire {
                key: key.into(),
                ..Default::default()
            };
            entry.capabilities.key_range = Some(keys);
            entry
        };
        ModelsStateWire {
            active_key: active.into(),
            models: vec![model("tine", (28, 73)), model("reed", (33, 64))],
            ..Default::default()
        }
    };
    let mut a = app();
    let mut greeting = hello("electric-piano", "Electric Piano");
    if let S::Hello { models: list, .. } = &mut greeting {
        *list = models("reed");
    }
    a.handle_server_message(greeting);
    a.pair(true);
    assert_eq!(a.view.editor().title(), "Electric Piano · Test");
    lowest_key_plays(&mut a, 33);
    a.handle_server_message(S::ModelsChanged {
        models: models("tine"),
        title: "Electric Piano · Tine Piano".into(),
        attribution: String::new(),
        piano_init: None,
        disabled_reasons: vec![],
    });
    assert_eq!(a.view.editor().title(), "Electric Piano · Tine Piano");
    lowest_key_plays(&mut a, 28);
    let telemetry = |held| S::Telemetry {
        active_voices: 1,
        active_partials: 0,
        latency_samples: 7,
        sample_rate_hz: 48000,
        cpu_load_percent: 0.,
        held,
        sounding: held,
        sustain: 0,
        sostenuto: false,
        soft: 0,
        peaks: [0.; 2],
        rotor_hz: None,
    };
    a.handle_server_message(telemetry([0, 1 << (100 - 64), 0, 0]));
    assert!(a.view.editor_mut().update(), "the highest key is down");
    a.handle_server_message(telemetry([0; 4]));
    assert!(!a.view.editor_mut().update());
}

#[test]
fn an_instrument_without_an_editor_is_refused_by_name() {
    let mut a = app();
    a.handle_server_message(hello("theremin", "Theremin"));
    assert!(!a.paired);
    assert!(a.pairing_error.as_deref().unwrap().contains("Theremin"));
}

/// The window and every phone can show whatever the standalone plays: each view opens, and
/// its table is the instrument's own.
#[test]
fn every_view_opens() {
    for known in KNOWN {
        let mut a = RemoteApp::new();
        a.handle_server_message(hello(known.id, known.id));
        assert_eq!(a.instrument, known.id);
        assert_eq!(
            a.params.table().entries().len(),
            known.params.entries().len()
        );
    }
}

/// Nothing a finger can touch lies past the edge of a phone's page, on any instrument.
#[test]
fn every_page_fits_a_phone() {
    let mut outside = Vec::new();
    for known in KNOWN {
        for width in [360., 390., 430., 500.] {
            let mut a = RemoteApp::new();
            a.handle_server_message(hello(known.id, known.id));
            a.pair(true);
            let ctx = egui::Context::default();
            instruments_gui::configure(&ctx);
            for tab in [Tab::Play, Tab::Edit] {
                a.tab = tab;
                for _ in 0..3 {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 3000.),
                        )),
                        ..Default::default()
                    };
                    ctx.run_ui(input, |ui| a.draw(ui)).textures_delta.clear();
                }
                let widest = ctx.viewport(|viewport| {
                    let layers = viewport.prev_pass.widgets.layers();
                    layers
                        .flat_map(|(_, widgets)| widgets)
                        .filter(|widget| widget.sense.interactive())
                        .map(|widget| widget.rect.right())
                        .fold(0f32, f32::max)
                });
                if widest > width {
                    outside.push(format!("{} {tab:?} {width}: {widest}", known.id));
                }
            }
        }
    }
    assert!(outside.is_empty(), "{outside:#?}");
}
