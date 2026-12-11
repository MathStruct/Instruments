use super::*;
use instruments_piano::params::EDIT_LIMITS;
use instruments_piano::params::SharedParams;

#[test]
fn layout_has_one_control_per_parameter_in_spec_order() {
    let params = SharedParams::default();
    let cells = params.store.cells();
    let sections = play_sections(cells).collect::<Vec<_>>();
    assert_eq!(
        sections.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        ["Tuning", "Hammer", "Strings", "Output"]
    );

    assert_eq!(
        control_sections(cells, &EDIT_GROUPS)
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        ["Microtuning", "Resonance & noises", "Quality"]
    );

    // T-047 D3: *Voicing* is only in the inspector's Instrument scope (with *Strings*).
    assert_eq!(inspector::INSTRUMENT_GROUPS, ["Strings", "Voicing"]);
    let mut ids = Vec::new();
    let mut all: Vec<(&str, Vec<&ParamCell>)> = sections
        .into_iter()
        .map(|(g, c)| (g, c.collect()))
        .collect();
    all.extend(control_sections(cells, &EDIT_GROUPS).map(|(g, c)| (g, c.collect())));
    all.extend(control_sections(cells, &["Voicing"]).map(|(g, c)| (g, c.collect())));
    for (group, controls) in all {
        for control in controls {
            assert_eq!(control.desc().group, group);
            ids.push(control.desc().id);
        }
    }
    ids.sort_unstable();
    let mut expected = cells
        .iter()
        .map(|param| param.desc().id)
        .collect::<Vec<_>>();
    expected.sort_unstable();
    assert_eq!(ids, expected);
}

#[test]
fn layout_orders_all_six_groups_even_if_table_order_is_reversed() {
    use instruments_params::{ParamDesc, ParamStore, ParamTable};

    const BASE: ParamDesc = instruments_piano::params::PARAMETERS.entries()[0];
    const TABLE: ParamTable = ParamTable::new(&[
        BASE,
        ParamDesc {
            id: 21,
            group: "Resonance & noises",
            ..BASE
        },
        ParamDesc {
            id: 22,
            group: "Soundboard & mics",
            ..BASE
        },
        ParamDesc {
            id: 23,
            group: "Strings",
            ..BASE
        },
        ParamDesc {
            id: 24,
            group: "Hammer",
            ..BASE
        },
        ParamDesc {
            id: 25,
            group: "Tuning",
            ..BASE
        },
        ParamDesc {
            id: 26,
            group: "Tuning",
            ..BASE
        },
    ]);
    let store = ParamStore::new(TABLE);
    assert_eq!(
        control_sections(store.cells(), &GROUPS)
            .map(|(group, controls)| (group, controls.count()))
            .collect::<Vec<_>>(),
        [
            ("Tuning", 2),
            ("Hammer", 1),
            ("Strings", 1),
            ("Soundboard & mics", 1),
            ("Resonance & noises", 1),
            ("Output", 1),
        ]
    );
}

#[test]
fn editor_accepts_typed_values_and_resets_the_clicked_parameter() {
    use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
    use instruments_params::GuiEvent;

    let model = crate::model::model().unwrap();
    let pending_import = Arc::new(Mutex::new(None));
    let import_feedback = Arc::new(Mutex::new(None));
    let mut editor = EditorApp {
        host: Arc::new(Mutex::new(None)),
        params: Arc::new(SharedParams::default()),
        view: Arc::new(EngineView::new(model)),
        meters: Default::default(),
        theme: Arc::new(AtomicU8::new(Theme::System as u8)),
        state_dirty: Arc::new(AtomicBool::new(false)),
        system_theme: Arc::new(AtomicU8::new(Theme::Light as u8)),
        tab: Tab::Play,
        details_open: false,
        presets_open: crate::testing::editor_presets_open(),
        presets_panel: presets::PresetsPanel::scan(model, &import_feedback),
        pending_import,
        import_feedback,
        model_name: model.manifest().name.clone(),
        wordmark: None,
        attribution: crate::model::attribution(model),
        tunings: tunings::TuningsPanel::scan(None),
        grip: Grip::new(Arc::default()),
        dock: test_dock(),
        string_counts: None,
        selected_string: Default::default(),
        inspector: inspector::Inspector::default(),
    };
    let params = Arc::clone(&editor.params);
    let ctx = Context::default();
    EditorApp::configure(&ctx);
    let screen = Rect::from_min_size(
        Pos2::ZERO,
        vec2(size::DEFAULT[0] as f32, size::DEFAULT[1] as f32),
    );
    let mut time = 0.0;
    let mut frame = |delay, events| {
        time += delay;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| editor.draw(ui),
        );
        output.textures_delta.clear();
        if time == 0.01 {
            for label in ["L", "R", "+6", "OUTPUT AFTER GAIN", "Undamped"] {
                assert!(
                    output.shapes.iter().any(|clipped| {
                        matches!(&clipped.shape, egui::Shape::Text(text)
                            if text.galley.text() == label
                            && clipped.clip_rect.contains_rect(text.visual_bounding_rect()))
                    }),
                    "{label} must fit in the initial Play viewport",
                );
            }
        }
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let rects_with_width = |width: f32| {
        let mut rects = ctx.interactive_rects_last_pass();
        rects.retain(|rect| (rect.width() - width).abs() < 0.5);
        rects.sort_by(|a, b| {
            a.left()
                .total_cmp(&b.left())
                .then(a.top().total_cmp(&b.top()))
        });
        rects
    };

    frame(0.0, vec![]);
    frame(0.01, vec![]);
    let fields = rects_with_width(VALUE_WIDTH);
    let sliders = rects_with_width(SLIDER_WIDTH);
    assert_eq!(fields.len(), sliders.len());
    assert_eq!(fields.len(), 6); // All continuous controls fit in the Play viewport.
    assert!(
        fields
            .iter()
            .chain(&sliders)
            .all(|rect| screen.contains_rect(*rect))
    );

    let a4_index = instruments_piano::params::PARAMETERS.index(3).unwrap();
    let a4 = params.store.cell(a4_index).unwrap();
    let tuning_field = fields[0].center();
    frame(
        0.40,
        vec![
            Event::PointerMoved(tuning_field),
            button(tuning_field, true),
        ],
    );
    frame(0.04, vec![button(tuning_field, false)]);
    frame(0.04, vec![Event::Text("452.25 Hz".into())]);
    frame(
        0.04,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );

    assert_eq!(a4.value(), 452.25);
    let mut edits = Vec::new();
    params.store.emit_gui_changes(
        |index, event| {
            assert_eq!(index, a4_index);
            edits.push(event);
            true
        },
        |_, _| {},
    );
    assert_eq!(
        edits,
        [GuiEvent::Begin, GuiEvent::Value(452.25), GuiEvent::End]
    );

    let tuning_rail = sliders[0].left_center() + vec2(20.0, 0.0);
    frame(
        0.40,
        vec![Event::PointerMoved(tuning_rail), button(tuning_rail, true)],
    );
    frame(0.04, vec![button(tuning_rail, false)]);
    assert_ne!(a4.value(), a4.desc().default);
    frame(0.04, vec![button(tuning_rail, true)]);
    frame(0.04, vec![button(tuning_rail, false)]);
    assert_eq!(a4.value(), a4.desc().default);
    for other in params
        .store
        .cells()
        .iter()
        .filter(|cell| cell.desc().id != a4.desc().id)
    {
        assert_eq!(other.value(), other.desc().default);
        assert!(!other.needs_gui_flush());
    }
}

#[test]
fn palette_text_meets_wcag_contrast_on_editor_surfaces() {
    fn luminance(color: egui::Color32) -> f64 {
        let linear = |channel| {
            let channel = f64::from(channel) / 255.0;
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    }
    for palette in [Palette::LIGHT, Palette::DARK] {
        let visuals = palette.visuals();
        for surface in [
            visuals.panel_fill,
            visuals.window_fill,
            visuals.extreme_bg_color,
            visuals.faint_bg_color,
            visuals.widgets.inactive.bg_fill,
            visuals.widgets.hovered.bg_fill,
            visuals.widgets.active.bg_fill,
            visuals.widgets.open.bg_fill,
            visuals.selection.bg_fill,
        ] {
            for color in [palette.ink, palette.secondary] {
                let (a, b) = (luminance(color), luminance(surface));
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(ratio >= 4.5, "{color:?} on {surface:?}: {ratio}");
            }
        }
    }
}

#[test]
fn repaint_is_fast_for_meters_keys_or_pointer_and_slow_at_rest() {
    use instruments_dsp::Event;

    let model = crate::model::model().unwrap();
    let view = EngineView::new(model);
    let mut engine = instruments_piano::PianoEngine::new(model).unwrap();
    let idle = view.keys();
    let fast = Duration::from_millis(33);
    assert_eq!(
        repaint_interval([false; 2], &idle, false),
        Duration::from_millis(250)
    );
    assert_eq!(repaint_interval([true, false], &idle, false), fast);
    assert_eq!(repaint_interval([false, true], &idle, false), fast);
    assert_eq!(repaint_interval([false; 2], &idle, true), fast);

    engine.event(Event::NoteOn {
        key: 84,
        velocity: 0.7,
    });
    view.publish_keys(&engine);
    let mut notes = view.keys();
    let sounding = notes.sounding;
    notes.sounding = Default::default();
    assert_eq!(repaint_interval([false; 2], &notes, false), fast);
    notes.held = Default::default();
    notes.sounding = sounding;
    assert_eq!(repaint_interval([false; 2], &notes, false), fast);
}

/// T-010 D6: Sustain and Soft show Up, Down or Half with the travel; Sostenuto Up or Down.
#[test]
fn pedal_slots_follow_the_view_with_travel() {
    use instruments_dsp::Event;
    use keyboard::Pedal;

    let model = crate::model::model().unwrap();
    let view = EngineView::new(model);
    let mut engine = instruments_piano::PianoEngine::new(model).unwrap();
    for (events, slots) in [
        (
            [
                Event::Sustain(0.0),
                Event::Sostenuto(false),
                Event::Soft(0.0),
            ],
            [Pedal::Up, Pedal::Up, Pedal::Up],
        ),
        (
            [
                Event::Sustain(1.0),
                Event::Sostenuto(true),
                Event::Soft(1.0),
            ],
            [Pedal::Down, Pedal::Down, Pedal::Down],
        ),
        (
            [
                Event::Sustain(0.5),
                Event::Sostenuto(false),
                Event::Soft(0.25),
            ],
            [Pedal::Half(50), Pedal::Up, Pedal::Half(25)],
        ),
        // within half a percent of an end it shows that end
        (
            [
                Event::Sustain(0.996),
                Event::Sostenuto(false),
                Event::Soft(0.004),
            ],
            [Pedal::Down, Pedal::Up, Pedal::Up],
        ),
    ] {
        for e in events {
            engine.event(e);
        }
        view.publish_keys(&engine);
        assert_eq!(
            keyboard::pedal_slots(&view.keys()),
            [
                ("Sustain", slots[0]),
                ("Sostenuto", slots[1]),
                ("Soft", slots[2]),
            ]
        );
    }
}

/// T-049: the Edit tab shows the MTS-ESP switch and status and the Scala choosers, and a
/// followed master greys the Play tab's tuning controls.
#[test]
fn edit_tab_shows_microtuning_and_a_master_greys_the_tuning_controls() {
    use egui::{Context, Pos2, RawInput, Rect, vec2};

    let model = crate::model::model().unwrap();
    let params = Arc::new(SharedParams::default());
    let import_feedback = Arc::new(Mutex::new(None));
    let mut editor = EditorApp {
        host: Arc::new(Mutex::new(None)),
        params: Arc::clone(&params),
        view: Arc::new(EngineView::new(model)),
        meters: Default::default(),
        theme: Arc::new(AtomicU8::new(Theme::System as u8)),
        state_dirty: Arc::new(AtomicBool::new(false)),
        system_theme: Arc::new(AtomicU8::new(Theme::Light as u8)),
        tab: Tab::Edit,
        details_open: false,
        presets_open: crate::testing::editor_presets_open(),
        presets_panel: presets::PresetsPanel::scan(model, &import_feedback),
        pending_import: Arc::new(Mutex::new(None)),
        import_feedback,
        model_name: model.manifest().name.clone(),
        wordmark: None,
        attribution: crate::model::attribution(model),
        tunings: tunings::TuningsPanel::scan(None),
        grip: Grip::new(Arc::default()),
        dock: test_dock(),
        string_counts: None,
        selected_string: Default::default(),
        inspector: inspector::Inspector::default(),
    };
    let ctx = Context::default();
    EditorApp::configure(&ctx);
    let screen = Rect::from_min_size(
        Pos2::ZERO,
        // tall: Microtuning sits under the inspector (T-047)
        vec2(size::DEFAULT[0] as f32, 1000.0),
    );
    let texts = |editor: &mut EditorApp| {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| editor.draw(ui),
        );
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    Some((text.galley.text().to_owned(), text.fallback_color))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let shown = texts(&mut editor);
    for label in [
        "MICROTUNING",
        "MTS-ESP",
        "On",
        "MTS-ESP: no master",
        "Scala scale",
        "None",
        "Scala mapping",
        "Default",
        "Rescan",
        "No user data directory for Scala files",
    ] {
        assert!(
            shown.iter().any(|(text, _)| text == label),
            "{label:?} missing from {shown:?}"
        );
    }

    // A followed master: Play shows Temperament greyed (its colour changes), Gain not.
    editor.tab = Tab::Play;
    let colour = |shown: &[(String, egui::Color32)], label: &str| {
        shown.iter().find(|(text, _)| text == label).unwrap().1
    };
    let before = texts(&mut editor);
    #[derive(Debug)]
    struct Connected;
    impl instruments_piano::dsp::ExternalTuning for Connected {
        fn note_frequencies(&self, _: &mut [f64; 128]) -> bool {
            false
        }
        fn should_filter_note(&self, _: u8) -> bool {
            false
        }
        fn has_master(&self) -> bool {
            true
        }
        fn scale_name(&self) -> Option<String> {
            Some("Test".into())
        }
    }
    params.recompute.set_external(Arc::new(Connected));
    let after = texts(&mut editor);
    assert_ne!(
        colour(&before, "Temperament"),
        colour(&after, "Temperament")
    );
    assert_eq!(colour(&before, "Gain"), colour(&after, "Gain"));
    editor.tab = Tab::Edit;
    assert!(
        texts(&mut editor)
            .iter()
            .any(|(text, _)| text == "MTS-ESP: following the master — Test")
    );
}

/// The texts drawn by one frame of `editor` at a logical window size, with their clip rects.
fn draw_at(
    editor: &mut EditorApp,
    ctx: &egui::Context,
    size: [u32; 2],
) -> Vec<(String, egui::Rect)> {
    use egui::{Pos2, RawInput, Rect, vec2};
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32));
    let mut texts = Vec::new();
    // Two frames: egui sizes panels from the previous frame.
    for _ in 0..2 {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| editor.draw(ui),
        );
        output.textures_delta.clear();
        texts = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    text.visual_bounding_rect().intersect(clipped.clip_rect),
                )),
                _ => None,
            })
            .collect();
    }
    texts
}

fn test_editor(tab: Tab) -> EditorApp {
    let model = crate::testing::active_model().unwrap();
    let import_feedback = Arc::new(Mutex::new(None));
    EditorApp {
        host: Arc::new(Mutex::new(None)),
        params: Arc::new(SharedParams::default()),
        view: Arc::new(EngineView::new(model)),
        meters: Default::default(),
        theme: Arc::new(AtomicU8::new(Theme::System as u8)),
        state_dirty: Arc::new(AtomicBool::new(false)),
        system_theme: Arc::new(AtomicU8::new(Theme::Light as u8)),
        tab,
        details_open: false,
        presets_open: crate::testing::editor_presets_open(),
        presets_panel: presets::PresetsPanel::scan(model, &import_feedback),
        pending_import: Arc::new(Mutex::new(None)),
        import_feedback,
        model_name: model.manifest().name.clone(),
        wordmark: None,
        attribution: crate::model::attribution(model),
        tunings: tunings::TuningsPanel::scan(None),
        grip: Grip::new(Arc::default()),
        dock: test_dock(),
        string_counts: instruments_piano::params::string_counts(model),
        selected_string: Default::default(),
        inspector: inspector::Inspector::default(),
    }
}

fn test_dock() -> keyboard::Dock {
    keyboard::Dock::new(
        keyboard::Player::new(Arc::default(), Arc::new(Mutex::new(None))),
        Arc::new(AtomicU8::new(DEFAULT_SELECTED_NOTE)),
    )
}

#[test]
fn every_width_class_shows_each_play_control_once_and_microtuning_only_when_wide() {
    let mut editor = test_editor(Tab::Play);
    let ctx = egui::Context::default();
    EditorApp::configure(&ctx);
    let names: Vec<&str> = play_sections(editor.params.store.cells())
        .flat_map(|(_, controls)| controls.map(|cell| cell.desc().name))
        .collect();
    // The resonance controls are on Edit, and on Play only when wide.
    let resonance_names: Vec<&str> =
        control_sections(editor.params.store.cells(), &["Resonance & noises"])
            .flat_map(|(_, controls)| controls.map(|cell| cell.desc().name))
            .collect();
    assert_eq!(resonance_names.len(), 6);
    for name in ["Sympathetic resonance", "Key release noise", "Pedal noise"] {
        assert!(resonance_names.contains(&name));
    }
    // Tall windows, so nothing is scrolled out of view (the middle region scrolls on its own).
    for (size, class) in [
        ([480, 1600], WidthClass::Narrow),
        ([720, 1600], WidthClass::Standard),
        ([1100, 1600], WidthClass::Wide),
    ] {
        assert_eq!(WidthClass::of(size[0] as f32), class);
        let texts = draw_at(&mut editor, &ctx, size);
        let count = |label: &str| texts.iter().filter(|(text, _)| text == label).count();
        for name in &names {
            assert_eq!(count(name), 1, "{name} at {size:?}: {texts:?}");
        }
        for label in ["L", "R", "OUTPUT AFTER GAIN"] {
            assert!(count(label) >= 1, "{label} at {size:?}");
        }
        let microtuning = usize::from(class == WidthClass::Wide);
        assert_eq!(count("MICROTUNING"), microtuning, "at {size:?}");
        assert_eq!(count("MTS-ESP"), microtuning, "at {size:?}");
        assert_eq!(count("Scala scale"), microtuning, "at {size:?}");
        for name in &resonance_names {
            assert_eq!(count(name), microtuning, "{name} at {size:?}");
        }
        // Nothing drawn outside the window.
        let window =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size[0] as f32, size[1] as f32));
        for (text, rect) in &texts {
            assert!(
                !rect.is_positive() || window.contains_rect(*rect),
                "{text:?} at {rect:?} leaves the {size:?} window"
            );
        }
    }
}

#[test]
fn the_header_fits_at_every_size_and_drops_the_model_name_when_narrow() {
    let mut editor = test_editor(Tab::Play);
    let ctx = egui::Context::default();
    EditorApp::configure(&ctx);
    for size in [size::MIN, size::DEFAULT, [1100, 600], size::MAX] {
        let texts = draw_at(&mut editor, &ctx, size);
        for label in ["Play", "Edit", "Details", "Presets"] {
            let rect = texts
                .iter()
                .find(|(text, _)| text == label)
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("{label} missing at {size:?}"));
            assert!(
                rect.width() > 10.0 && rect.right() <= size[0] as f32,
                "{label} clipped at {size:?}: {rect:?}"
            );
        }
        let narrow = WidthClass::of(size[0] as f32) == WidthClass::Narrow;
        assert_eq!(
            texts.iter().any(|(text, _)| text.starts_with("PIANO · ")),
            !narrow,
            "model name in the header at {size:?}"
        );
    }
}

#[test]
fn dragging_the_corner_grip_requests_the_new_size() {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};

    let mut editor = test_editor(Tab::Play);
    let request = Arc::clone(&editor.grip.request);
    let ctx = egui::Context::default();
    EditorApp::configure(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(720.0, 400.0));
    let mut time = 0.0;
    let mut frame = |events: Vec<Event>| {
        time += 0.02;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| editor.draw(ui),
        );
        output.textures_delta.clear();
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let grab = Pos2::new(714.0, 394.0);
    frame(vec![]);
    frame(vec![Event::PointerMoved(grab)]);
    frame(vec![button(grab, true)]);
    for step in 1..=4 {
        let pos = grab + vec2(95.0, 50.0) * step as f32;
        frame(vec![Event::PointerMoved(pos)]);
    }
    // The corner was 6 × 6 points beyond the pointer: 720 + 380, 400 + 200.
    assert_eq!(request.take(), Some([1100, 600]));
    frame(vec![Event::PointerMoved(Pos2::new(10.0, 10.0))]);
    assert_eq!(request.take(), Some(size::MIN));
    frame(vec![button(Pos2::new(10.0, 10.0), false)]);
    frame(vec![Event::PointerMoved(Pos2::new(300.0, 200.0))]);
    assert_eq!(request.take(), None, "no request after the drag");
}

/// T-046 D4: black keys win where they overlap; white keys own their gap; the same geometry
/// at every zoom step and width.
#[test]
fn the_keyboard_hit_test_prefers_black_keys_at_every_zoom_and_width() {
    use egui::{Pos2, vec2};
    use keyboard::{Geometry, Zoom, is_black};

    assert_eq!((0..88).filter(|&i| !is_black(i)).count(), 52);
    for width in [448.0, 688.0, 2528.0] {
        for zoom in Zoom::ALL {
            let geometry = Geometry::new(Pos2::new(16.0, 300.0), width, zoom);
            assert!((geometry.width() - width * 52.0 / zoom.white_keys()).abs() < 1e-3);
            for index in 0..88 {
                let rect = geometry.rect(index);
                // Near the back of each key's own middle, the key itself is hit.
                let probe = Pos2::new(rect.center().x, rect.top() + 2.0);
                assert_eq!(geometry.hit(probe).map(|(i, _)| i), Some(index));
                if is_black(index) {
                    // Inside the black key at its left edge: black, though over a white key.
                    let edge = Pos2::new(rect.left() + 0.5, rect.top() + 2.0);
                    assert_eq!(geometry.hit(edge).map(|(i, _)| i), Some(index));
                    // Just below it: the white key underneath.
                    let below = Pos2::new(rect.center().x, rect.bottom() + 2.0);
                    let (under, _) = geometry.hit(below).unwrap();
                    assert!(!is_black(under) && under.abs_diff(index) == 1);
                }
            }
            let first = geometry.rect(0);
            assert_eq!(geometry.hit(first.left_top() - vec2(0.5, 0.0)), None);
            let last = geometry.rect(87);
            assert_eq!(geometry.hit(last.right_top() + vec2(1.5, 2.0)), None);
            assert_eq!(geometry.hit(first.left_bottom() + vec2(1.0, 0.5)), None);
            // Depth runs from the back (0) to the front edge (1).
            let (_, back) = geometry.hit(first.center_top() + vec2(0.0, 0.1)).unwrap();
            let (_, front) = geometry
                .hit(first.center_bottom() - vec2(0.0, 0.1))
                .unwrap();
            assert!(back < 0.01 && front > 0.99);
        }
    }
}

/// T-046 D5: soft at the back of the key, loud at the front edge, monotonic.
#[test]
fn editor_velocity_runs_from_soft_at_the_back_to_loud_at_the_front() {
    assert_eq!(keyboard::velocity(0.0), 40);
    assert_eq!(keyboard::velocity(1.0), 120);
    assert_eq!(keyboard::velocity(-1.0), 40);
    assert_eq!(keyboard::velocity(2.0), 120);
    let mut last = 0;
    for step in 0..=100 {
        let v = keyboard::velocity(step as f32 / 100.0);
        assert!(v >= last);
        last = v;
    }
}

#[test]
fn the_note_picker_reads_names_and_midi_numbers_of_the_88_keys() {
    use keyboard::{note_name, parse_note};
    for (text, note) in [
        ("C4", 60),
        ("c4", 60),
        (" C#4 ", 61),
        ("Db4", 61),
        ("A0", 21),
        ("C8", 108),
        ("Bb0", 22),
        ("B#3", 60),
        ("Cb4", 59),
        ("60", 60),
        ("21", 21),
        ("108", 108),
    ] {
        assert_eq!(parse_note(text), Some(note), "{text}");
    }
    for text in [
        "", "H4", "C", "#4", "C##4", "Ab0", "C#8", "20", "109", "-1", "C-1", "C4x", "60.5", "C 4",
        "♯4",
    ] {
        assert_eq!(parse_note(text), None, "{text}");
    }
    for note in 21..=108 {
        assert_eq!(parse_note(&note_name(note)), Some(note));
        assert!(note_name(note).is_ascii());
    }
    assert_eq!(note_name(61), "C#4");
    assert_eq!(note_name(70), "Bb4");
}

/// An editor with its own note path, a frame runner and pointer events.
struct KeyboardHarness {
    editor: EditorApp,
    notes: Arc<crate::notes::EditorNotes>,
    cursor: crate::notes::EditorCursor,
    ctx: egui::Context,
    time: f64,
    focused: bool,
    size: egui::Vec2,
}

impl KeyboardHarness {
    fn new(tab: Tab) -> Self {
        let mut editor = test_editor(tab);
        let notes = Arc::new(crate::notes::EditorNotes::default());
        editor.dock = keyboard::Dock::new(
            keyboard::Player::new(Arc::clone(&notes), Arc::new(Mutex::new(None))),
            Arc::new(AtomicU8::new(DEFAULT_SELECTED_NOTE)),
        );
        let cursor = notes.cursor();
        let ctx = egui::Context::default();
        EditorApp::configure(&ctx);
        let mut harness = Self {
            editor,
            notes,
            cursor,
            ctx,
            time: 0.0,
            focused: true,
            size: egui::vec2(720.0, 400.0),
        };
        harness.frame(vec![]);
        harness.frame(vec![]);
        harness
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.02;
        let editor = &mut self.editor;
        let mut output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                time: Some(self.time),
                focused: self.focused,
                events,
                ..Default::default()
            },
            |ui| editor.draw(ui),
        );
        output.textures_delta.clear();
    }

    fn button(&mut self, pos: egui::Pos2, pressed: bool) {
        self.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }

    fn move_to(&mut self, pos: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
    }

    /// A point on key `note` (MIDI), `depth` down the key.
    fn key(&self, note: u8, depth: f32) -> egui::Pos2 {
        let rect = self
            .editor
            .dock
            .geometry
            .unwrap()
            .rect(usize::from(note - 21));
        egui::pos2(rect.center().x, rect.top() + depth * rect.height())
    }

    fn changes(&mut self) -> Vec<crate::notes::EditorChange> {
        let mut out = Vec::new();
        self.notes
            .drain(&mut self.cursor, |change| out.push(change));
        out
    }
}

fn change(key: u8, strike: Option<u8>, held: bool) -> crate::notes::EditorChange {
    crate::notes::EditorChange { key, strike, held }
}

/// T-046: in Play a press strikes the key under the pointer (velocity from depth), a drag moves
/// the note across keys, and leaving the keyboard, a tab switch or losing focus let go.
#[test]
fn play_keyboard_strikes_glides_and_lets_go() {
    let mut h = KeyboardHarness::new(Tab::Play);
    assert!(h.changes().is_empty(), "drawing alone plays nothing");

    let c4 = h.key(60, 0.95);
    h.move_to(c4);
    h.button(c4, true);
    let strike = h.changes();
    assert_eq!(strike.len(), 1);
    assert_eq!((strike[0].key, strike[0].held), (60, true));
    assert!(strike[0].strike.unwrap() > 110, "near the front: loud");

    // A black key, near the back: soft, and the white key is released.
    let cs4 = h.key(61, 0.05);
    h.move_to(cs4);
    let glide = h.changes();
    assert_eq!(glide.len(), 2);
    assert_eq!(glide[0], change(60, None, false));
    assert_eq!((glide[1].key, glide[1].held), (61, true));
    assert!(glide[1].strike.unwrap() < 50, "near the back: soft");

    // Moving on the same key does not strike again.
    h.move_to(h.key(61, 0.3));
    assert!(h.changes().is_empty());

    // Leaving the keyboard while pressed lets go; pointer up anywhere is quiet then.
    h.move_to(egui::pos2(360.0, 150.0));
    assert_eq!(h.changes(), [change(61, None, false)]);
    h.button(egui::pos2(360.0, 150.0), false);
    assert!(h.changes().is_empty());

    // Press and release on a key.
    let e4 = h.key(64, 0.5);
    h.move_to(e4);
    h.button(e4, true);
    assert_eq!(h.changes().len(), 1);
    h.button(e4, false);
    assert_eq!(h.changes(), [change(64, None, false)]);

    // Switching to Edit while holding a key lets go.
    h.button(e4, true);
    assert_eq!(h.changes().len(), 1);
    h.editor.tab = Tab::Edit;
    h.frame(vec![]);
    assert_eq!(h.changes(), [change(64, None, false)]);
    h.button(e4, false);
    h.editor.tab = Tab::Play;
    h.frame(vec![]);

    // Losing the window's focus lets go.
    h.move_to(e4);
    h.button(e4, true);
    assert_eq!(h.changes().len(), 1);
    h.focused = false;
    h.frame(vec![]);
    assert_eq!(h.changes(), [change(64, None, false)]);
}

/// T-046 D6: in Edit a click selects without sound, Audition plays the selected note while
/// pressed, and the note picker selects (and in Play also strikes).
#[test]
fn edit_keyboard_selects_and_audition_plays_while_pressed() {
    use egui::{Event, Key, Modifiers};

    let mut h = KeyboardHarness::new(Tab::Edit);
    assert_eq!(h.editor.dock.selected(), 60);
    let g5 = h.key(79, 0.5);
    h.move_to(g5);
    h.button(g5, true);
    h.button(g5, false);
    assert!(h.changes().is_empty(), "selecting makes no sound");
    assert_eq!(h.editor.dock.selected(), 79);

    // Audition: find the button by its text and hold it.
    let audition = button_rect(&mut h, "Audition");
    h.move_to(audition.center());
    h.button(audition.center(), true);
    let held = h.changes();
    assert_eq!(held, [change(79, Some(keyboard::FIXED_VELOCITY), true)]);
    h.frame(vec![]);
    assert!(h.changes().is_empty(), "held while pressed");
    h.button(audition.center(), false);
    assert_eq!(h.changes(), [change(79, None, false)]);

    // The picker: type a name, Enter selects it (Edit: no sound).
    let picker = button_rect(&mut h, "G5");
    h.move_to(picker.center());
    h.button(picker.center(), true);
    h.button(picker.center(), false);
    let key = |key, pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let select_all = Event::Key {
        key: Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    h.frame(vec![select_all.clone(), Event::Text("Db3".into())]);
    h.frame(vec![key(Key::Enter, true), key(Key::Enter, false)]);
    assert_eq!(h.editor.dock.selected(), 49);
    assert!(h.changes().is_empty());

    // In Play, Enter in the picker selects and strikes for a moment.
    h.editor.tab = Tab::Play;
    h.frame(vec![]);
    let picker = button_rect(&mut h, "C#3");
    h.move_to(picker.center());
    h.button(picker.center(), true);
    h.button(picker.center(), false);
    h.frame(vec![select_all, Event::Text("a0".into())]);
    h.frame(vec![key(Key::Enter, true), key(Key::Enter, false)]);
    assert_eq!(h.editor.dock.selected(), 21);
    assert_eq!(
        h.changes(),
        [change(21, Some(keyboard::FIXED_VELOCITY), true)]
    );
    std::thread::sleep(keyboard::PICKER_HOLD);
    h.frame(vec![]);
    assert_eq!(h.changes(), [change(21, None, false)]);
}

/// The rectangle of the text `label` drawn in the last frame.
fn button_rect(h: &mut KeyboardHarness, label: &str) -> egui::Rect {
    let mut found = None;
    let editor = &mut h.editor;
    let mut output = h.ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, h.size)),
            time: Some(h.time + 0.01),
            focused: h.focused,
            ..Default::default()
        },
        |ui| editor.draw(ui),
    );
    h.time += 0.01;
    output.textures_delta.clear();
    for clipped in &output.shapes {
        if let egui::Shape::Text(text) = &clipped.shape
            && text.galley.text() == label
        {
            found = Some(text.visual_bounding_rect());
        }
    }
    found.unwrap_or_else(|| panic!("{label} is drawn"))
}

/// The keyboard stays inside the window at every size and zoom step, spans its width, and a
/// zoomed keyboard scrolls to the selected note (T-046 D7).
#[test]
fn the_keyboard_fits_the_window_at_every_size_and_follows_the_selection_when_zoomed() {
    for size in [
        [480.0, 360.0],
        [720.0, 400.0],
        [1100.0, 600.0],
        [2560.0, 1600.0],
    ] {
        for zoom in keyboard::Zoom::ALL {
            let mut h = KeyboardHarness::new(Tab::Edit);
            h.size = egui::vec2(size[0], size[1]);
            h.editor.dock.selected.store(96, Ordering::Relaxed); // C7
            h.editor.dock.set_zoom(zoom);
            for _ in 0..4 {
                h.frame(vec![]);
            }
            let geometry = h.editor.dock.geometry.unwrap();
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, h.size);
            let selected = geometry.rect(96 - 21);
            assert!(
                window.contains_rect(selected),
                "{size:?} {zoom:?}: the selected key {selected:?} is in view"
            );
            let all = geometry.rect(0).union(geometry.rect(87));
            assert!(all.bottom() < size[1] - 12.0, "{size:?} {zoom:?}: {all:?}");
            let expected = 52.0 / zoom.white_keys() * (size[0] - 32.0);
            assert!(
                (all.width() + 1.0 - expected).abs() < 2.0,
                "{size:?} {zoom:?}: width {} vs {expected}",
                all.width()
            );
        }
    }
}

/// The pedal slots keep their places when a state word changes (Up, Down, Half n %).
#[test]
fn pedal_slots_stay_put_when_the_pedal_states_change() {
    use instruments_dsp::Event;

    let model = crate::model::model().unwrap();
    let mut engine = instruments_piano::PianoEngine::new(model).unwrap();
    let mut positions = Vec::new();
    for (sustain, sostenuto, soft, word) in [
        (0.0, false, 0.0, "Up"),
        (1.0, true, 1.0, "Down"),
        (0.47, false, 0.88, "Half 47 %"),
        (0.0, false, 0.11, "Half 11 %"),
    ] {
        let mut editor = test_editor(Tab::Play);
        for e in [
            Event::Sustain(sustain),
            Event::Sostenuto(sostenuto),
            Event::Soft(soft),
        ] {
            engine.event(e);
        }
        editor.view.publish_keys(&engine);
        let ctx = egui::Context::default();
        EditorApp::configure(&ctx);
        let texts = draw_at(&mut editor, &ctx, [720, 400]);
        let left = |label: &str| {
            texts
                .iter()
                .find(|(text, _)| text == label)
                .map(|(_, rect)| rect.left())
                .unwrap_or_else(|| panic!("{label} is drawn"))
        };
        assert!(texts.iter().any(|(text, _)| text == word), "{word}");
        positions.push([left("Sostenuto"), left("Soft")]);
    }
    for p in &positions[1..] {
        assert_eq!(*p, positions[0]);
    }
}

// T-047: the inspector.

fn inspector_harness(size: egui::Vec2) -> KeyboardHarness {
    let mut h = KeyboardHarness::new(Tab::Edit);
    h.size = size;
    h.frame(vec![]);
    h.frame(vec![]);
    h
}

fn click(h: &mut KeyboardHarness, pos: egui::Pos2) {
    h.move_to(pos);
    h.button(pos, true);
    h.button(pos, false);
}

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Types `text` into the field showing `shown` and ends with `end` (Enter or Escape).
fn type_into(h: &mut KeyboardHarness, shown: &str, text: &str, end: egui::Key) {
    let field = button_rect(h, shown).center();
    click(h, field);
    h.frame(vec![
        key_event(egui::Key::A, egui::Modifiers::COMMAND),
        egui::Event::Text(text.into()),
    ]);
    h.frame(vec![key_event(end, egui::Modifiers::NONE)]);
    h.frame(vec![]);
}

fn drawn(h: &mut KeyboardHarness) -> Vec<String> {
    let editor = &mut h.editor;
    h.time += 0.01;
    let mut output = h.ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, h.size)),
            time: Some(h.time),
            focused: h.focused,
            ..Default::default()
        },
        |ui| editor.draw(ui),
    );
    output.textures_delta.clear();
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

fn edits(h: &KeyboardHarness) -> instruments_piano::dsp::NoteEdits {
    h.editor.params.recompute.note_edits()
}

/// D7: the note list, the keyboard and the inspector's target share one selection.
#[test]
fn the_note_list_and_the_keyboard_select_the_same_note() {
    let mut h = inspector_harness(egui::vec2(720.0, 1000.0));
    let shown = drawn(&mut h);
    assert!(shown.iter().any(|t| t == "C4 · MIDI 60"), "{shown:?}");
    // a row of the list: name, number, edits
    let row = shown
        .iter()
        .find(|t| t.starts_with("D4 "))
        .cloned()
        .expect("D4 in the list");
    let pos = button_rect(&mut h, &row).center();
    click(&mut h, pos);
    assert_eq!(h.editor.dock.selected(), 62);
    assert!(drawn(&mut h).iter().any(|t| t == "D4 · MIDI 62"));
    assert!(
        h.changes().is_empty(),
        "selecting from the list plays nothing"
    );
    // a click on the keyboard in Edit selects too, and the target follows
    let key = h.key(64, 0.8);
    click(&mut h, key);
    assert_eq!(h.editor.dock.selected(), 64);
    assert!(drawn(&mut h).iter().any(|t| t == "E4 · MIDI 64"));
}

/// D9, D2: a typed value commits on Enter and marks the state dirty; Escape restores; text
/// that is no number stays with a message and changes nothing; the source line follows.
#[test]
fn typed_note_values_commit_restore_and_report_invalid_text() {
    use instruments_piano::dsp::NoteField;
    let mut h = inspector_harness(egui::vec2(720.0, 1000.0));
    assert!(drawn(&mut h).iter().any(|t| t == "inherits Gain"));
    type_into(&mut h, "0.0 dB", "6", egui::Key::Enter);
    assert_eq!(edits(&h).get(60, NoteField::Level), Some(6.0));
    assert!(h.editor.state_dirty.load(Ordering::Acquire));
    let shown = drawn(&mut h);
    assert!(shown.iter().any(|t| t == "6.0 dB"), "{shown:?}");
    assert!(shown.iter().any(|t| t == "on top of Gain"));
    assert!(
        shown
            .iter()
            .any(|t| t.starts_with("C4") && t.contains("1 edit"))
    );

    type_into(&mut h, "6.0 dB", "-3", egui::Key::Escape);
    assert_eq!(
        edits(&h).get(60, NoteField::Level),
        Some(6.0),
        "Escape restores"
    );
    assert!(drawn(&mut h).iter().any(|t| t == "6.0 dB"));

    type_into(&mut h, "6.0 dB", "loud", egui::Key::Enter);
    assert_eq!(edits(&h).get(60, NoteField::Level), Some(6.0));
    let shown = drawn(&mut h);
    assert!(
        shown.iter().any(|t| t == "loud"),
        "the draft stays: {shown:?}"
    );
    assert!(shown.iter().any(|t| t.starts_with("Not a number")));

    // a factor shows its effective value with the instrument's (the last "1.00 ×" field is
    // Hammer contact's)
    h.editor.params.store.cells()[instruments_piano::params::CONTACT].set_from_gui(1.5);
    type_into(&mut h, "1.00 ×", "0.8", egui::Key::Enter);
    assert_eq!(edits(&h).get(60, NoteField::Contact), Some(0.8));
    let shown = drawn(&mut h);
    assert!(
        shown
            .iter()
            .any(|t| t == "effective 1.20 × with Hammer contact 1.50 ×"),
        "{shown:?}"
    );
    assert!(
        shown
            .iter()
            .any(|t| t == "inherits 1.00 × from String sustain")
    );
}

/// D8: per-row reset, *Reset note*, *Reset all notes* after a confirmation, the *Modified*
/// filter.
#[test]
fn resets_and_the_modified_filter() {
    use instruments_piano::dsp::NoteField;
    let mut h = inspector_harness(egui::vec2(720.0, 1000.0));
    type_into(&mut h, "0.0 cents", "5", egui::Key::Enter);
    type_into(&mut h, "0.0 dB", "-2", egui::Key::Enter);
    let mut other = edits(&h);
    other.set(72, NoteField::Release, 2.0);
    h.editor.params.recompute.set_note_edits(&other);
    assert_eq!(edits(&h).count(60), 2);

    // Modified: only the edited rows and notes
    let pos = button_rect(&mut h, "Modified").center();
    click(&mut h, pos);
    let shown = drawn(&mut h);
    assert!(shown.iter().any(|t| t == "Tune") && shown.iter().any(|t| t == "Level"));
    assert!(!shown.iter().any(|t| t == "Brightness"), "{shown:?}");
    assert!(shown.iter().any(|t| t.starts_with("C5 ")));
    assert!(!shown.iter().any(|t| t.starts_with("D4 ")));

    // one row's reset
    let reset = button_rect(&mut h, "Reset").center();
    click(&mut h, reset);
    assert_eq!(edits(&h).count(60), 1);
    // the note's reset
    let pos = button_rect(&mut h, "Reset note").center();
    click(&mut h, pos);
    assert_eq!(edits(&h).count(60), 0);
    assert!(drawn(&mut h).iter().any(|t| t == "This note has no edits."));
    // all notes, after a confirmation
    let pos = button_rect(&mut h, "Reset all notes").center();
    click(&mut h, pos);
    assert_eq!(edits(&h).count(72), 1, "asks first");
    let pos = button_rect(&mut h, "No").center();
    click(&mut h, pos);
    assert_eq!(edits(&h).count(72), 1);
    let pos = button_rect(&mut h, "Reset all notes").center();
    click(&mut h, pos);
    let pos = button_rect(&mut h, "Yes").center();
    click(&mut h, pos);
    assert!(edits(&h).is_empty());
}

/// D7, D3: the list beside the rows when standard or wide, a selector when narrow; the
/// Instrument scope shows *String sustain* and the *Voicing* parameters once each.
#[test]
fn the_inspector_lays_out_per_width_class_and_scope() {
    for (width, list) in [(480.0, false), (720.0, true), (1100.0, true)] {
        let mut h = inspector_harness(egui::vec2(width, 1200.0));
        let shown = drawn(&mut h);
        let rows = shown.iter().filter(|t| t.starts_with("C4    60")).count();
        assert_eq!(rows, usize::from(list), "list at {width}: {shown:?}");
        assert_eq!(shown.iter().any(|t| t == "«"), !list, "selector at {width}");
        for name in [
            "Tune",
            "Level",
            "Brightness",
            "Sustain",
            "Release",
            "Hammer contact",
        ] {
            // the dock's pedal slot is labelled *Sustain* too
            let dock = usize::from(name == "Sustain");
            assert_eq!(
                shown.iter().filter(|t| *t == name).count(),
                1 + dock,
                "{name} at {width}"
            );
        }
        if !list {
            let next = button_rect(&mut h, "»").center();
            click(&mut h, next);
            assert_eq!(h.editor.dock.selected(), 61);
        }
        let pos = button_rect(&mut h, "Instrument").center();
        click(&mut h, pos);
        let shown = drawn(&mut h);
        for name in ["String sustain", "Brightness", "Release", "Hammer contact"] {
            assert_eq!(
                shown.iter().filter(|t| *t == name).count(),
                1,
                "{name} at {width}"
            );
        }
        assert!(!shown.iter().any(|t| t == "Tune"));
    }
}

fn click_label(h: &mut KeyboardHarness, label: &str) {
    let pos = button_rect(h, label).center();
    click(h, pos);
}

fn physical_inspector(width: f32) -> KeyboardHarness {
    struct PhysicalGuard;
    impl Drop for PhysicalGuard {
        fn drop(&mut self) {
            crate::testing::use_physical_model(false);
        }
    }
    let _guard = PhysicalGuard;
    crate::testing::use_physical_model(true);
    let mut h = inspector_harness(egui::vec2(width, 1000.0));
    click_label(&mut h, "String");
    h
}

#[test]
fn measured_string_scope_explains_the_model_and_preserves_state() {
    let mut h = inspector_harness(egui::vec2(720.0, 400.0));
    click_label(&mut h, "String");
    let shown = drawn(&mut h);
    assert!(
        shown.iter().any(|t| t
            == "String edits require a physical model; this model uses fitted modal components.")
    );
    assert!(!shown.iter().any(|t| t == "Detune"));
    assert!(h.editor.params.recompute.string_edits().is_empty());
    assert!(!h.editor.state_dirty.load(Ordering::Acquire));
}

#[test]
fn physical_string_selection_follows_the_keyboard_at_each_width() {
    for width in [480.0, 720.0, 1100.0] {
        let mut h = physical_inspector(width);
        let shown = drawn(&mut h);
        assert!(
            shown.iter().any(|s| s == "C4 · MIDI 60 · String 1 of 3"),
            "{width}: {shown:?}"
        );
        assert_eq!(shown.iter().any(|s| s == "«"), width == 480.0);
        assert_eq!(
            shown.iter().any(|s| s.starts_with("C4    60")),
            width != 480.0
        );
        for pill in ["1", "2", "3"] {
            assert!(shown.iter().any(|s| s == pill));
        }
        click_label(&mut h, "3");
        click_label(&mut h, "Play");
        click_label(&mut h, "Edit");
        assert!(
            drawn(&mut h)
                .iter()
                .any(|s| s == "C4 · MIDI 60 · String 3 of 3")
        );
        for (midi, label, index) in [
            (29, "F1 · MIDI 29 · String 2 of 2", 1),
            (21, "A0 · MIDI 21 · String 1 of 1", 0),
        ] {
            let key = h.key(midi, 0.8);
            click(&mut h, key);
            let shown = drawn(&mut h);
            assert!(shown.iter().any(|s| s == label), "{width}: {shown:?}");
            assert_eq!(h.editor.selected_string.load(Ordering::Relaxed), index);
            assert!(!shown.iter().any(|s| s == "3"));
        }
    }
}

#[test]
fn string_drafts_compose_with_note_and_instrument_and_reset_independently() {
    use instruments_piano::dsp::{NoteField, StringField};
    let mut h = physical_inspector(720.0);
    let mut parents = edits(&h);
    parents.set(60, NoteField::Tune, 2.0);
    parents.set(60, NoteField::Release, 1.5);
    h.editor.params.recompute.set_note_edits(&parents);
    h.editor.params.store.cells()[instruments_piano::params::RELEASE].set_from_gui(2.0);
    let shown = drawn(&mut h);
    assert!(
        shown
            .iter()
            .any(|s| s == "inherits +2.0 cents from Note Tune")
    );
    assert!(
        shown
            .iter()
            .any(|s| s == "inherits 3.00 × from Note Release")
    );
    type_into(&mut h, "0.0 cents", "3", egui::Key::Enter);
    assert!(h.editor.state_dirty.load(Ordering::Acquire));
    assert!(
        drawn(&mut h)
            .iter()
            .any(|s| s == "effective +5.0 cents (Note Tune +2.0 cents, on top of the tuning)")
    );
    type_into(&mut h, "3.0 cents", "7", egui::Key::Escape);
    type_into(&mut h, "3.0 cents", "bad", egui::Key::Enter);
    let shown = drawn(&mut h);
    assert!(
        shown.iter().any(|s| s == "bad") && shown.iter().any(|s| s.starts_with("Not a number"))
    );
    let mut strings = h.editor.params.recompute.string_edits();
    assert_eq!(strings.get(60, 0, StringField::Detune), Some(3.0));
    strings.set(60, 0, StringField::Release, 0.5);
    strings.set(60, 1, StringField::BridgeCoupling, 2.0);
    strings.set(29, 1, StringField::Sustain, 1.2);
    h.editor.params.recompute.set_string_edits(&strings);
    click_label(&mut h, "Modified");
    let shown = drawn(&mut h);
    assert!(
        shown
            .iter()
            .any(|s| s == "effective 1.50 × with Note Release 1.50 × and Release 2.00 ×"),
        "{shown:?}"
    );
    assert!(
        shown
            .iter()
            .any(|s| s.starts_with("F1 ") && s.contains("1 edit"))
    );
    assert!(
        !shown
            .iter()
            .any(|s| s == "Inharmonicity" || s.starts_with("D4 "))
    );
    click_label(&mut h, "Reset");
    assert_eq!(h.editor.params.recompute.string_edits().count(60, 0), 1);
    click_label(&mut h, "Reset string");
    assert_eq!(h.editor.params.recompute.string_edits().count_note(60), 1);
    click_label(&mut h, "Reset note's strings");
    assert_eq!(h.editor.params.recompute.string_edits().count_note(60), 0);
    click_label(&mut h, "Reset all strings");
    click_label(&mut h, "No");
    assert_eq!(h.editor.params.recompute.string_edits().count_note(29), 1);
    click_label(&mut h, "Reset all strings");
    click_label(&mut h, "Yes");
    assert!(h.editor.params.recompute.string_edits().is_empty());
}

#[test]
fn inspector_search_follows_scope_and_matches_field_names_and_groups() {
    let mut h = physical_inspector(720.0);
    type_into(&mut h, "Search...", "cOuPLing", egui::Key::Enter);
    let shown = drawn(&mut h);
    assert!(shown.iter().any(|s| s == "Bridge coupling") && !shown.iter().any(|s| s == "Detune"));
    click_label(&mut h, "Instrument");
    assert!(
        drawn(&mut h)
            .iter()
            .any(|s| s == "No matching instrument controls.")
    );
    click_label(&mut h, "×");
    type_into(&mut h, "Search...", "VOICING", egui::Key::Enter);
    let shown = drawn(&mut h);
    assert!(
        shown.iter().any(|s| s == "Brightness") && !shown.iter().any(|s| s == "String sustain")
    );
    click_label(&mut h, "Note");
    assert!(drawn(&mut h).iter().any(|s| s == "No matching fields."));
    click_label(&mut h, "×");
    type_into(&mut h, "Search...", "tUnE", egui::Key::Enter);
    let shown = drawn(&mut h);
    assert!(shown.iter().any(|s| s == "Tune") && !shown.iter().any(|s| s == "Level"));
}

#[test]
fn string_slider_drag_edits_only_the_selected_string() {
    use instruments_piano::dsp::StringField;
    let mut h = physical_inspector(720.0);
    click_label(&mut h, "2");
    let field = button_rect(&mut h, "0.0 cents");
    let rail = field.left_center() - egui::vec2(60.0, 0.0);
    h.move_to(rail);
    h.button(rail, true);
    h.move_to(rail - egui::vec2(25.0, 0.0));
    h.button(rail - egui::vec2(25.0, 0.0), false);
    let strings = h.editor.params.recompute.string_edits();
    assert_eq!(strings.count_note(60), 1);
    assert_ne!(strings.value(60, 1, StringField::Detune), 0.0);
    assert!(h.editor.state_dirty.load(Ordering::Acquire));
}

// T-030: the Presets overlay.

/// A unique, empty directory per test, pointed at as this thread's user presets directory and
/// removed on drop (also on panic).
struct PresetDir(std::path::PathBuf);

impl PresetDir {
    fn new(tag: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "instruments-t030-editor-{tag}-{n}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        crate::testing::use_preset_dir(Some(path.clone()));
        Self(path)
    }

    fn join(&self, name: &str) -> std::path::PathBuf {
        self.0.join(name)
    }
}

impl Drop for PresetDir {
    fn drop(&mut self) {
        crate::testing::use_preset_dir(None);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes a small user preset with A4 = `a4`.
fn write_user_preset(dir: &PresetDir, file_name: &str, name: &str, a4: f32) -> std::path::PathBuf {
    let snapshot = instruments_params::Snapshot {
        params: vec![(3, a4)],
        ..Default::default()
    };
    let metadata = instruments_params::PresetMetadata {
        name: name.into(),
        creator: "Editor test".into(),
        description: String::new(),
    };
    let text = snapshot
        .to_preset(
            instruments_piano::PRESET_FORMAT,
            EDIT_LIMITS,
            &metadata,
            instruments_params::ParamTable::new(&[]),
            crate::testing::NOTE_FIELDS,
            crate::testing::STRING_FIELDS,
        )
        .unwrap();
    let path = dir.join(file_name);
    std::fs::write(&path, text).unwrap();
    path
}

/// An editor on the Presets overlay, opened through the header pill, in a tall window so the
/// whole panel stays in view.
fn presets_view(width: f32) -> KeyboardHarness {
    let mut h = KeyboardHarness::new(Tab::Play);
    h.size = egui::vec2(width, 1400.0);
    h.frame(vec![]);
    h.frame(vec![]);
    click_label(&mut h, "Presets");
    h
}

/// The texts of one frame of `h`'s editor with their clip-intersected rects.
fn drawn_clipped(h: &mut KeyboardHarness) -> Vec<(String, egui::Rect)> {
    let editor = &mut h.editor;
    h.time += 0.01;
    let time = h.time;
    let mut output = h.ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, h.size)),
            time: Some(time),
            ..Default::default()
        },
        |ui| editor.draw(ui),
    );
    output.textures_delta.clear();
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some((
                text.galley.text().to_owned(),
                text.visual_bounding_rect().intersect(clipped.clip_rect),
            )),
            _ => None,
        })
        .collect()
}

/// D3: the header's *Presets* pill opens the overlay at every size without anything leaving
/// the window (the dock stays visible); *Play*, *Edit* and *Details* close it, and a second
/// click on the pill does too.
#[test]
fn the_presets_pill_opens_and_closes_the_view_at_every_size() {
    let _dir = PresetDir::new("pill");
    for (width, height) in [(480.0, 360.0), (720.0, 400.0), (1100.0, 600.0)] {
        let mut h = KeyboardHarness::new(Tab::Play);
        h.size = egui::vec2(width, height);
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(!h.editor.presets_open);
        click_label(&mut h, "Presets");
        assert!(h.editor.presets_open && !h.editor.details_open);
        let texts = drawn_clipped(&mut h);
        assert!(
            texts.iter().any(|(text, _)| text == "FACTORY PRESETS"),
            "{width} x {height}: {texts:?}"
        );
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
        for (text, rect) in &texts {
            assert!(
                !rect.is_positive() || window.contains_rect(*rect),
                "{text:?} at {rect:?} leaves the {width} x {height} window"
            );
        }
        assert!(
            texts.iter().any(|(text, _)| text == "Sustain"),
            "the dock stays visible"
        );

        click_label(&mut h, "Edit");
        assert!(!h.editor.presets_open && h.editor.tab == Tab::Edit);
        click_label(&mut h, "Presets");
        assert!(h.editor.presets_open);
        click_label(&mut h, "Play");
        assert!(!h.editor.presets_open && h.editor.tab == Tab::Play);
        click_label(&mut h, "Presets");
        assert!(h.editor.presets_open);
        click_label(&mut h, "Details");
        assert!(!h.editor.presets_open && h.editor.details_open);
        click_label(&mut h, "Presets");
        assert!(h.editor.presets_open && !h.editor.details_open);
        click_label(&mut h, "Presets");
        assert!(!h.editor.presets_open);
    }
}

/// D4, D5: a factory preset click queues the import for the main thread and finishes active
/// gestures; the state changes only in `on_main_thread`.
#[test]
fn a_factory_preset_click_queues_the_import_and_finishes_gestures() {
    let _dir = PresetDir::new("factory");
    let mut h = presets_view(720.0);
    let a4 = instruments_piano::params::PARAMETERS.index(3).unwrap();
    assert!(h.editor.params.store.cells()[a4].set_gesture(true));
    let before = h.editor.params.store.cells()[a4].value();
    click_label(&mut h, "Baroque pitch");
    assert!(
        !h.editor.params.store.cells()[a4].set_gesture(false),
        "the click finishes active gestures"
    );
    let pending = h.editor.pending_import.lock().unwrap();
    let pending = pending.as_ref().expect("the import is queued");
    assert_eq!(pending.label, "Baroque pitch");
    assert!(
        pending.snapshot.params.contains(&(3, 415.0)),
        "{:?}",
        pending.snapshot.params
    );
    assert_eq!(
        h.editor.params.store.cells()[a4].value(),
        before,
        "applied only on the main thread"
    );
}

/// D3, D5: the user list scans the directory, a click loads through the queue (with or
/// without the `.inpiano` extension typed), and *Rescan* picks up new files; an empty
/// directory shows its path.
#[test]
fn user_presets_scan_load_and_rescan() {
    let dir = PresetDir::new("user");
    write_user_preset(&dir, "studio.inpiano", "Studio Bright", 442.0);
    write_user_preset(&dir, "warm.inpiano", "Warm Intimate", 415.0);
    let mut h = presets_view(720.0);
    let shown = drawn(&mut h);
    assert!(shown.iter().any(|t| t == "Studio Bright"), "{shown:?}");
    assert!(shown.iter().any(|t| t == "Warm Intimate"), "{shown:?}");

    click_label(&mut h, "Studio Bright");
    let queued = {
        let pending = h.editor.pending_import.lock().unwrap();
        let pending = pending.as_ref().expect("the click queues the load");
        (
            pending.label.clone(),
            pending.snapshot.params.contains(&(3, 442.0)),
        )
    };
    assert_eq!(queued.0, "Studio Bright");
    assert!(queued.1, "{:?}", queued.0);

    // a path without the extension still loads
    let night = write_user_preset(&dir, "night.inpiano", "Night Piano", 432.0);
    h.editor.presets_panel.import_path = night.with_extension("").display().to_string();
    click_label(&mut h, "Import");
    let queued = {
        let pending = h.editor.pending_import.lock().unwrap();
        let pending = pending.as_ref().expect("the extensionless path loads");
        pending.label.clone()
    };
    assert_eq!(queued, "Night Piano");

    // Rescan picks up a file written after the scan
    write_user_preset(&dir, "late.inpiano", "Late Keeper", 428.0);
    assert!(
        !drawn(&mut h).iter().any(|t| t == "Late Keeper"),
        "not listed before the rescan"
    );
    click_label(&mut h, "Rescan");
    assert!(drawn(&mut h).iter().any(|t| t == "Late Keeper"));

    // an empty directory names itself
    let empty = PresetDir::new("empty-note");
    let mut h = presets_view(480.0);
    let shown = drawn(&mut h);
    let expected_dir = empty.0.display().to_string();
    assert!(
        shown
            .iter()
            .any(|t| t.starts_with("No .inpiano presets in ") && t.contains(&expected_dir)),
        "{shown:?}"
    );
    let _ = empty;
}

/// D1, D6: Export writes a valid preset to the auto-derived path and refreshes the user list;
/// exporting over an existing file asks first - Cancel keeps the original bytes, Overwrite
/// replaces them.
#[test]
fn export_writes_a_valid_preset_and_confirms_before_overwriting() {
    let dir = PresetDir::new("export");
    let mut h = presets_view(720.0);
    let a4 = instruments_piano::params::PARAMETERS.index(3).unwrap();
    h.editor.params.store.cells()[a4].set_from_gui(435.0);
    click_label(&mut h, "Export");
    let target = dir.join("my-piano.inpiano");
    let (snapshot, metadata) = instruments_piano::presets::read_preset_file(&target).unwrap();
    assert_eq!(metadata.name, "My Piano");
    assert!(
        snapshot.params.contains(&(3, 435.0)),
        "{:?}",
        snapshot.params
    );
    let shown = drawn(&mut h);
    assert!(
        shown.iter().any(|t| t.starts_with("Saved to ")),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|t| t == "My Piano"),
        "the user list refreshed: {shown:?}"
    );
    let first = std::fs::read(&target).unwrap();

    // exporting over the existing file asks first, naming the target
    h.editor.params.store.cells()[a4].set_from_gui(442.0);
    click_label(&mut h, "Export");
    assert!(
        drawn(&mut h)
            .iter()
            .any(|t| t == "File my-piano.inpiano exists. Overwrite?"),
        "asks before overwriting, naming the target"
    );
    click_label(&mut h, "Cancel");
    assert_eq!(std::fs::read(&target).unwrap(), first, "Cancel keeps it");
    assert!(
        !drawn(&mut h)
            .iter()
            .any(|t| t == "File my-piano.inpiano exists. Overwrite?")
    );

    click_label(&mut h, "Export");
    click_label(&mut h, "Overwrite");
    let shown = drawn(&mut h);
    assert!(
        !shown
            .iter()
            .any(|t| t == "File my-piano.inpiano exists. Overwrite?"),
        "{shown:?}"
    );
    let (snapshot, _) = instruments_piano::presets::read_preset_file(&target).unwrap();
    assert!(
        snapshot.params.contains(&(3, 442.0)),
        "Overwrite replaces it: {:?}",
        snapshot.params
    );
}

/// D5: importing an invalid file shows an inline error, queues nothing and changes nothing.
#[test]
fn an_invalid_import_shows_an_inline_error_and_queues_nothing() {
    let dir = PresetDir::new("invalid");
    let path = dir.join("broken.inpiano");
    std::fs::write(
        &path,
        "format = \"other\"\nformat_version = 1\n[preset]\nname = \"x\"\ncreator = \"y\"\ndescription = \"z\"\n",
    )
    .unwrap();
    let mut h = presets_view(720.0);
    let a4 = instruments_piano::params::PARAMETERS.index(3).unwrap();
    let before = h.editor.params.store.cells()[a4].value();
    h.editor.presets_panel.import_path = path.display().to_string();
    click_label(&mut h, "Import");
    let shown = drawn(&mut h);
    assert!(
        shown
            .iter()
            .any(|t| t == "Unsupported Instruments Piano preset format or version"),
        "{shown:?}"
    );
    assert!(
        h.editor.pending_import.lock().unwrap().is_none(),
        "an invalid file queues nothing"
    );
    assert_eq!(h.editor.params.store.cells()[a4].value(), before);
}

/// D5: the applied import's report shows as a confirmation with its compatibility warnings,
/// and an error shows as the error.
#[test]
fn applied_import_feedback_renders_confirmation_and_warnings() {
    use instruments_params::ModelId;

    let _dir = PresetDir::new("feedback");
    let mut h = presets_view(720.0);
    *h.editor.import_feedback.lock().unwrap() = Some(crate::ImportFeedback {
        seq: 1,
        label: "Other Piano".into(),
        result: Ok(instruments_piano::presets::ApplyReport {
            model_mismatch: Some((
                ModelId {
                    name: "other-piano".into(),
                    version: "older".into(),
                },
                ModelId {
                    name: "this-piano".into(),
                    version: "newer".into(),
                },
            )),
            kept_note_edits: 1,
            kept_string_edits: 0,
            dropped_note_edits: 2,
            dropped_string_edits: 3,
        }),
    });
    let shown = drawn(&mut h);
    for line in [
        "Loaded Other Piano.",
        "Saved for other-piano (older), loaded on this-piano (newer).",
        "Dropped incompatible note edits: 2.",
        "Dropped incompatible string edits: 3.",
    ] {
        assert!(shown.iter().any(|t| t == line), "{line} in {shown:?}");
    }

    *h.editor.import_feedback.lock().unwrap() = Some(crate::ImportFeedback {
        seq: 2,
        label: "Broken".into(),
        result: Err("Invalid Scala tuning".into()),
    });
    assert!(drawn(&mut h).iter().any(|t| t == "Invalid Scala tuning"));
}

/// Spec 003: every warning of an import report and every text the Presets view draws stays
/// within Latin-1, which the editor's fonts cover.
#[test]
fn preset_reports_and_panel_text_stay_within_latin1() {
    use instruments_params::ModelId;

    let report = instruments_piano::presets::ApplyReport {
        model_mismatch: Some((
            ModelId {
                name: "Klävier — groß".into(),
                version: "vö".into(),
            },
            ModelId {
                name: "x".into(),
                version: "y".into(),
            },
        )),
        dropped_note_edits: 1,
        ..Default::default()
    };
    let warnings = report.warnings();
    assert!(!warnings.is_empty());
    for warning in &warnings {
        assert!(warning.chars().all(|c| u32::from(c) <= 0xFF), "{warning:?}");
    }

    let dir = PresetDir::new("latin1");
    write_user_preset(&dir, "cafe.inpiano", "Café Grand", 432.0);
    let mut h = presets_view(480.0);
    for text in drawn(&mut h) {
        assert!(
            text.chars().all(|c| u32::from(c) <= 0xFF),
            "{text:?} leaves Latin-1"
        );
    }
}

/// T-030 review: the control characters of `latin1` become single spaces, characters outside
/// Latin-1 become `?`, and a user preset's button label stays printable whatever its name.
#[test]
fn user_preset_names_are_drawn_within_printable_latin1() {
    let dir = PresetDir::new("latin1-label");
    write_user_preset(&dir, "unicode.inpiano", "日本語\nKlavier — neu", 432.0);
    let mut h = presets_view(720.0);
    let shown = drawn(&mut h);
    let label = shown
        .iter()
        .find(|t| t.contains("Klavier"))
        .expect("the preset is listed");
    assert_eq!(label, "??? Klavier ? neu");
    assert!(
        label
            .chars()
            .all(|c| !c.is_control() && u32::from(c) <= 0xFF),
        "{label:?}"
    );

    // Duplicate names must not collide in egui's ids: each row is its own button, and a click
    // loads the file it names (the second one here).
    write_user_preset(&dir, "one.inpiano", "Same Name", 432.0);
    write_user_preset(&dir, "two.inpiano", "Same Name", 415.0);
    let mut h = presets_view(720.0);
    let shown = drawn_clipped(&mut h);
    let mut rows = shown
        .iter()
        .filter(|(text, _)| text == "Same Name")
        .map(|(_, rect)| *rect);
    let first = rows.next().expect("the first duplicate is listed");
    let second = rows.next().expect("the second duplicate is listed");
    assert!(first.top() < second.top(), "{first:?} then {second:?}");
    click(&mut h, second.center());
    let queued = {
        let pending = h.editor.pending_import.lock().unwrap();
        let pending = pending.as_ref().expect("the second file queues the load");
        pending.snapshot.params.contains(&(3, 415.0))
    };
    assert!(queued, "the click loaded two.inpiano, not one.inpiano");
}

/// T-030 review: an overwrite confirmation names its target and is void the moment the target
/// changes (name or file edited), on any import, on rescan and when the view closes.
#[test]
fn an_overwrite_prompt_is_only_ever_about_its_own_target() {
    let dir = PresetDir::new("stale-overwrite");
    let a = dir.join("a.inpiano");
    std::fs::write(&a, "the original a").unwrap();
    let mut h = presets_view(720.0);

    // export to a.inpiano: the prompt appears and names the file
    type_into(&mut h, "My Piano", "a", egui::Key::Enter);
    click_label(&mut h, "Export");
    let prompt = |h: &mut KeyboardHarness| {
        drawn(h)
            .iter()
            .any(|t| t == "File a.inpiano exists. Overwrite?")
    };
    assert!(prompt(&mut h), "the prompt names its target");

    // renaming to b changes the target: the prompt clears, b exports without asking, and
    // a.inpiano keeps its bytes
    type_into(&mut h, "a", "b", egui::Key::Enter);
    assert!(
        !drawn(&mut h)
            .iter()
            .any(|t| t.contains("exists. Overwrite?")),
        "the prompt is void for another target"
    );
    click_label(&mut h, "Export");
    assert!(dir.join("b.inpiano").is_file(), "b.inpiano was written");
    assert_eq!(
        std::fs::read(&a).unwrap(),
        b"the original a",
        "a.inpiano is untouched"
    );

    // editing the File field voids the prompt too
    click_label(&mut h, "Export");
    assert!(
        drawn(&mut h)
            .iter()
            .any(|t| t == "File b.inpiano exists. Overwrite?"),
        "b.inpiano asks first"
    );
    h.editor.presets_panel.export_path = dir.join("c.inpiano").display().to_string();
    h.editor.presets_panel.export_path_edited = true;
    assert!(
        !drawn(&mut h)
            .iter()
            .any(|t| t.contains("exists. Overwrite?")),
        "the prompt followed the new file path"
    );
    click_label(&mut h, "Export");
    assert!(dir.join("c.inpiano").is_file(), "c.inpiano was written");

    // closing the overlay voids the prompt
    click_label(&mut h, "Export");
    assert!(
        drawn(&mut h)
            .iter()
            .any(|t| t == "File c.inpiano exists. Overwrite?")
    );
    click_label(&mut h, "Edit");
    click_label(&mut h, "Presets");
    assert!(
        !drawn(&mut h)
            .iter()
            .any(|t| t.contains("exists. Overwrite?")),
        "the prompt did not survive closing the view"
    );
}

/// T-030 review: relative import and export paths resolve inside the user presets directory,
/// never in the host process's working directory.
#[test]
fn relative_paths_resolve_inside_the_presets_directory() {
    let dir = PresetDir::new("relative");
    write_user_preset(&dir, "studio.inpiano", "Studio Bright", 442.0);
    let mut h = presets_view(720.0);

    // a relative import path loads from the presets directory
    h.editor.presets_panel.import_path = "studio.inpiano".into();
    click_label(&mut h, "Import");
    let queued = {
        let pending = h.editor.pending_import.lock().unwrap();
        pending
            .as_ref()
            .expect("the relative path loaded")
            .label
            .clone()
    };
    assert_eq!(queued, "Studio Bright");

    // a relative export path writes into the presets directory, not the working directory
    h.editor.presets_panel.export_path = "relative.inpiano".into();
    h.editor.presets_panel.export_path_edited = true;
    click_label(&mut h, "Export");
    assert!(dir.join("relative.inpiano").is_file());
    assert!(
        !std::path::Path::new("relative.inpiano").exists(),
        "nothing was written to the working directory"
    );
    let shown = drawn(&mut h);
    assert!(
        shown.iter().any(|t| t.starts_with("Saved to ")),
        "{shown:?}"
    );
}

/// T-030 review: the feedback line sits above the scroll area, so an error stays visible even
/// when the lists are scrolled down at 480 x 360.
#[test]
fn the_notice_line_stays_visible_when_the_presets_view_is_scrolled() {
    let _dir = PresetDir::new("pinned-notice");
    let mut h = presets_view(480.0);
    h.size = egui::vec2(480.0, 360.0);
    for _ in 0..3 {
        h.frame(vec![]);
    }
    assert!(
        drawn_clipped(&mut h)
            .iter()
            .any(|(text, rect)| text == "FACTORY PRESETS" && rect.is_positive()),
        "the factory section starts in view"
    );

    // Scroll the presets list down at 480 x 360 to reach Import, then trigger an inline error.
    h.move_to(egui::pos2(200.0, 140.0));
    for _ in 0..6 {
        h.frame(vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -80.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
    h.editor.presets_panel.import_path = "/no/such/preset.inpiano".into();
    click_label(&mut h, "Import");
    let texts = drawn_clipped(&mut h);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, h.size);
    let notice = texts
        .iter()
        .find(|(text, _)| text.contains("No such file"))
        .expect("the error notice is drawn");
    assert!(
        notice.1.is_positive() && window.contains_rect(notice.1),
        "the notice is pinned inside the window: {notice:?}"
    );
    assert!(
        !texts
            .iter()
            .any(|(text, rect)| text == "FACTORY PRESETS" && rect.is_positive()),
        "the lists really scrolled out of view"
    );
}

/// T-030 review: a reopened editor does not replay the import banner it already showed; a new
/// report still shows.
#[test]
fn reopening_the_presets_view_does_not_replay_an_old_banner() {
    let _dir = PresetDir::new("stale-banner");
    let model = crate::testing::active_model().unwrap();
    let feedback = Arc::new(Mutex::new(None));
    *feedback.lock().unwrap() = Some(crate::ImportFeedback {
        seq: 7,
        label: "Old Piano".into(),
        result: Ok(instruments_piano::presets::ApplyReport::default()),
    });
    let mut editor = test_editor(Tab::Play);
    editor.presets_open = true;
    editor.import_feedback = Arc::clone(&feedback);
    editor.presets_panel = presets::PresetsPanel::scan(model, &feedback);
    let ctx = egui::Context::default();
    EditorApp::configure(&ctx);
    let shown = draw_at(&mut editor, &ctx, [720, 400])
        .into_iter()
        .map(|(text, _)| text)
        .collect::<Vec<_>>();
    assert!(
        !shown.iter().any(|t| t == "Loaded Old Piano."),
        "the old banner is not replayed: {shown:?}"
    );

    // a new report still shows
    *feedback.lock().unwrap() = Some(crate::ImportFeedback {
        seq: 8,
        label: "New Piano".into(),
        result: Ok(instruments_piano::presets::ApplyReport::default()),
    });
    assert!(
        draw_at(&mut editor, &ctx, [720, 400])
            .iter()
            .any(|(text, _)| text == "Loaded New Piano.")
    );
}

/// T-030 review: an empty *Name* refuses to export, and a user preset without a name is listed
/// by its file name.
#[test]
fn an_empty_name_refuses_to_export_and_the_list_falls_back_to_the_file_name() {
    let dir = PresetDir::new("empty-name");
    write_user_preset(&dir, "nameless.inpiano", "", 432.0);
    let mut h = presets_view(720.0);
    let shown = drawn(&mut h);
    assert!(
        shown.iter().any(|t| t == "nameless.inpiano"),
        "the file name is the label: {shown:?}"
    );

    // an empty name refuses to export, writing nothing
    let field = button_rect(&mut h, "My Piano").center();
    click(&mut h, field);
    h.frame(vec![key_event(egui::Key::A, egui::Modifiers::COMMAND)]);
    h.frame(vec![key_event(egui::Key::Backspace, egui::Modifiers::NONE)]);
    h.frame(vec![]);
    click_label(&mut h, "Export");
    let shown = drawn(&mut h);
    assert!(
        shown.iter().any(|t| t == "Enter a preset name."),
        "{shown:?}"
    );
    assert!(
        std::fs::read_dir(&dir.0).unwrap().count() == 1,
        "nothing was written"
    );
}

/// T-030 review: a corrupt `.inpiano` file is counted and skipped, and a directory that cannot
/// be read reports why.
#[test]
fn invalid_user_presets_are_counted_and_scan_errors_are_shown() {
    let dir = PresetDir::new("invalid-scan");
    write_user_preset(&dir, "good.inpiano", "Good Piano", 432.0);
    std::fs::write(dir.join("bad.inpiano"), "this is not a preset").unwrap();
    let mut h = presets_view(480.0);
    let shown = drawn(&mut h);
    assert!(
        shown.iter().any(|t| t == "1 invalid .inpiano file skipped"),
        "{shown:?}"
    );
    assert!(shown.iter().any(|t| t == "Good Piano"), "{shown:?}");
    drop(h);

    // a directory that is not a directory reports why it could not be listed
    let blocked = PresetDir::new("blocked");
    let file = blocked.join("block");
    std::fs::write(&file, "x").unwrap();
    crate::testing::use_preset_dir(Some(file.clone()));
    let mut h = presets_view(480.0);
    let shown = drawn(&mut h);
    assert!(
        shown
            .iter()
            .any(|t| t.starts_with("Could not list the presets: ")),
        "{shown:?}"
    );
}

/// T-030 review: a huge single-line malformed TOML error shows as one concise line.
#[test]
fn a_long_import_error_shows_one_concise_line() {
    let dir = PresetDir::new("long-error");
    let path = dir.join("long.inpiano");
    std::fs::write(&path, format!("name = \"{}", "a".repeat(600))).unwrap();
    // the report really is longer than one line can show
    let full = instruments_piano::presets::read_preset_file(&path).unwrap_err();
    assert!(full.chars().count() > 163, "the raw error: {full:?}");

    let mut h = presets_view(720.0);
    h.editor.presets_panel.import_path = path.display().to_string();
    click_label(&mut h, "Import");
    let shown = drawn(&mut h);
    let error = shown
        .iter()
        .find(|t| t.contains("TOML parse error"))
        .expect("the error shows");
    assert!(
        error.chars().count() <= 163,
        "{} chars: {error:?}",
        error.chars().count()
    );
    assert!(
        error.chars().all(|c| !c.is_control()),
        "one line, no control characters: {error:?}"
    );
}

/// T-030 review: the user presets directory is scanned on the first `show`, not when the editor
/// opens - `scan` runs on the host main thread and must not read directories there.
#[test]
fn the_user_directory_is_scanned_lazily_on_the_first_show() {
    let dir = PresetDir::new("lazy-scan");
    write_user_preset(&dir, "first.inpiano", "First Take", 432.0);
    let mut h = KeyboardHarness::new(Tab::Play);
    // the editor exists; only now the directory changes
    std::fs::remove_file(dir.join("first.inpiano")).unwrap();
    write_user_preset(&dir, "second.inpiano", "Second Take", 415.0);
    click_label(&mut h, "Presets");
    let shown = drawn(&mut h);
    assert!(shown.iter().any(|t| t == "Second Take"), "{shown:?}");
    assert!(
        !shown.iter().any(|t| t == "First Take"),
        "the scan happened after the editor was built: {shown:?}"
    );
}
