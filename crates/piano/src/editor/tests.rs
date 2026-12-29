use super::*;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use instruments_gui::{Tab, configure, pill, repaint_interval, size, wordmark::Wordmark};
use instruments_instrument::editor_notes::{EditorChange, EditorCursor};

#[test]
fn layout_has_one_control_per_parameter_in_spec_order() {
    let params = SharedParams::default();
    let cells = params.store.cells();
    let sections = play_sections(params.store.table()).collect::<Vec<_>>();
    assert_eq!(
        sections.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        ["Tuning", "Hammer", "Strings", "Output", "Room"]
    );

    assert_eq!(
        control_sections(params.store.table(), &EDIT_GROUPS)
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        ["Microtuning", "Resonance & noises", "Quality"]
    );

    // T-047 D3: *Voicing* is only in the inspector's Instrument scope (with *Strings*).
    assert_eq!(inspector::INSTRUMENT_GROUPS, ["Strings", "Voicing"]);
    let mut ids = Vec::new();
    let mut all: Vec<(&str, Vec<(usize, &ParamDesc)>)> = sections
        .into_iter()
        .map(|(g, c)| (g, c.collect()))
        .collect();
    all.extend(control_sections(params.store.table(), &EDIT_GROUPS).map(|(g, c)| (g, c.collect())));
    all.extend(control_sections(params.store.table(), &["Voicing"]).map(|(g, c)| (g, c.collect())));
    for (group, controls) in all {
        for (_, control) in controls {
            assert_eq!(control.group, group);
            ids.push(control.id);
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

    const BASE: ParamDesc = crate::params::PARAMETERS.entries()[0];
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
        control_sections(store.table(), &GROUPS)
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

    let mut editor = test_editor(Tab::Play);
    let params = Arc::clone(&editor.params);
    let ctx = Context::default();
    configure(&ctx);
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
    let fields = rects_with_width(80.0);
    let sliders = rects_with_width(125.0);
    assert_eq!(fields.len(), sliders.len());
    assert_eq!(fields.len(), 7); // All continuous controls fit in the Play viewport.
    assert!(
        fields
            .iter()
            .chain(&sliders)
            .all(|rect| screen.contains_rect(*rect))
    );

    let a4_index = crate::params::PARAMETERS.index(3).unwrap();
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
fn repaint_is_fast_for_meters_keys_or_pointer_and_slow_at_rest() {
    use instruments_dsp::Event;

    let model = crate::model::model().unwrap();
    let view = EngineView::new(model);
    let mut engine = crate::PianoEngine::new(model).unwrap();
    let idle = view.keys();
    let fast = Duration::from_millis(33);
    assert_eq!(
        repaint_interval([false; 2], idle.is_active(), false),
        Duration::from_millis(250)
    );
    assert_eq!(
        repaint_interval([true, false], idle.is_active(), false),
        fast
    );
    assert_eq!(
        repaint_interval([false, true], idle.is_active(), false),
        fast
    );
    assert_eq!(repaint_interval([false; 2], idle.is_active(), true), fast);

    engine.event(Event::NoteOn {
        key: 84,
        velocity: 0.7,
    });
    view.publish_keys(&engine);
    let mut notes = view.keys();
    let sounding = notes.sounding;
    notes.sounding = Default::default();
    assert_eq!(repaint_interval([false; 2], notes.is_active(), false), fast);
    notes.held = Default::default();
    notes.sounding = sounding;
    assert_eq!(repaint_interval([false; 2], notes.is_active(), false), fast);
}

/// T-010 D6: Sustain and Soft show Up, Down or Half with the travel; Sostenuto Up or Down.
#[test]
fn pedal_slots_follow_the_view_with_travel() {
    use instruments_dsp::Event;
    use keyboard::Pedal;

    let model = crate::model::model().unwrap();
    let view = EngineView::new(model);
    let mut engine = crate::PianoEngine::new(model).unwrap();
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
                (keyboard::PedalKind::Sustain, slots[0]),
                (keyboard::PedalKind::Sostenuto, slots[1]),
                (keyboard::PedalKind::Soft, slots[2]),
            ]
        );
    }
}

/// T-049: the Edit tab shows the MTS-ESP switch and status and the Scala choosers, and a
/// followed master greys the Play tab's tuning controls.
#[test]
fn edit_tab_shows_microtuning_and_a_master_greys_the_tuning_controls() {
    use egui::{Context, Pos2, RawInput, Rect, vec2};

    let mut editor = test_editor(Tab::Edit);
    let params = Arc::clone(&editor.params);
    let ctx = Context::default();
    configure(&ctx);
    let screen = Rect::from_min_size(
        Pos2::ZERO,
        // tall: Microtuning sits under the inspector (T-047)
        vec2(size::DEFAULT[0] as f32, 1000.0),
    );
    let texts = |editor: &mut PanelHarness| {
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
    impl crate::dsp::ExternalTuning for Connected {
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
    editor: &mut PanelHarness,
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

#[derive(Default)]
struct TestHost {
    state_dirty: AtomicBool,
}

impl EditorHost for TestHost {
    fn request_flush(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}

    fn mark_dirty(&self) {
        self.state_dirty.store(true, Ordering::Release);
    }
}

/// Draws the piano panels in their panel slots without opening a native window.
struct PanelHarness {
    params: Arc<SharedParams>,
    editor: PianoEditor,
    host: Arc<TestHost>,
    tab: Tab,
    meters: [Meter; 2],
    wordmark: Option<Wordmark>,
}

impl std::ops::Deref for PanelHarness {
    type Target = PianoEditor;

    fn deref(&self) -> &PianoEditor {
        &self.editor
    }
}

impl std::ops::DerefMut for PanelHarness {
    fn deref_mut(&mut self) -> &mut PianoEditor {
        &mut self.editor
    }
}

impl PanelHarness {
    fn draw(&mut self, ui: &mut Ui) {
        self.editor.update();
        if !ui.input(|input| input.focused) {
            self.editor.release_notes();
        }
        let palette = Palette::LIGHT;
        ui.ctx().set_theme(egui::Theme::Light);
        ui.set_style(ui.ctx().global_style());
        let class = WidthClass::of(ui.ctx().content_rect().width());
        let panel = || {
            egui::Frame::new()
                .fill(palette.surface)
                .inner_margin(egui::Margin::symmetric(16, 8))
        };
        egui::Panel::top("editor_header")
            .resizable(false)
            .frame(panel())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    Wordmark::show(&mut self.wordmark, ui, 26.0, palette.ink);
                    ui.add_space(12.0);
                    if !class.is_narrow() {
                        ui.label(eyebrow(self.editor.title(), palette));
                        ui.add_space(12.0);
                    }
                    for (tab, label) in [(Tab::Play, "Play"), (Tab::Edit, "Edit")] {
                        if pill(ui, label, tab == self.tab, palette).clicked() {
                            self.tab = tab;
                            self.editor.release_notes();
                        }
                    }
                });
            });
        let params = Arc::clone(&self.params);
        let host = self.host.as_ref();
        let tab = self.tab;
        let params = &params.store;
        egui::Panel::bottom("editor_dock")
            .resizable(false)
            .min_size(self.editor.dock_height())
            .frame(panel())
            .show(ui, |ui| {
                self.editor.dock(
                    ui,
                    Frame {
                        host,
                        palette,
                        class,
                        tab,
                        params,
                        meters: &mut self.meters,
                    },
                );
            });
        egui::CentralPanel::default().frame(panel()).show(ui, |ui| {
            let frame = Frame {
                host,
                palette,
                class,
                tab,
                params,
                meters: &mut self.meters,
            };
            match tab {
                Tab::Play => self.editor.play(ui, frame),
                Tab::Edit => self.editor.edit(ui, frame),
            }
        });
    }
}

fn test_editor(tab: Tab) -> PanelHarness {
    panel_editor(tab, crate::model::model().unwrap(), Arc::default())
}

#[test]
fn every_editor_group_has_a_heading_translation_key() {
    use crate::params::{DESCRIPTIONS, NOTE_FIELD_DESCRIPTIONS, STRING_FIELD_DESCRIPTIONS};

    let descriptor_groups = [
        DESCRIPTIONS.as_slice(),
        NOTE_FIELD_DESCRIPTIONS.as_slice(),
        STRING_FIELD_DESCRIPTIONS.as_slice(),
    ]
    .into_iter()
    .flatten()
    .map(|desc| desc.group);
    for group in descriptor_groups
        .chain(GROUPS)
        .chain(EDIT_GROUPS)
        .chain(inspector::INSTRUMENT_GROUPS)
    {
        assert!(
            group_text::STRINGS.iter().any(|text| text.english == group),
            "missing group_text entry for {group:?}"
        );
    }
}

#[test]
fn localized_edit_rows_fit_at_minimum_width() {
    use instruments_gui::i18n::{self, Language};

    // The global language must not change in the process running the English editor tests.
    const CHILD: &str = "INSTRUMENTS_TEST_EDIT_LAYOUT_LANGUAGE";
    if let Ok(tag) = std::env::var(CHILD) {
        let language = Language::from_tag(&tag).unwrap();
        i18n::set_language(language);
        check_edit_rows_at_minimum_width();
        return;
    }
    let (_, module) = module_path!().split_once("::").unwrap();
    let test = format!("{module}::localized_edit_rows_fit_at_minimum_width");
    let mut failures = Vec::new();
    for language in Language::ALL {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &test, "--nocapture"])
            .env(CHILD, language.tag())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = format!(
            "{}\n{stdout}\n{}",
            language.tag(),
            String::from_utf8_lossy(&output.stderr)
        );
        if !output.status.success() || !stdout.contains("1 passed") {
            failures.push(detail);
        } else {
            println!("{detail}");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn check_edit_rows_at_minimum_width() {
    use crate::dsp::{NoteEdits, NoteField};
    use egui::{Color32, FontId, Pos2, RawInput, Rect, vec2};
    use instruments_dsp::Event;

    let mut editor = test_editor(Tab::Edit);
    let ctx = egui::Context::default();
    configure(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(480.0, 360.0));
    let input = || RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let mut pedals = [keyboard::Pedal::Up; 3];
    let mut output = ctx.run_ui(input(), |ui| {
        for (index, pedal) in pedals.iter_mut().enumerate() {
            let candidates = [keyboard::Pedal::Up, keyboard::Pedal::Down]
                .into_iter()
                .chain((1..=99).filter(|_| index != 1).map(keyboard::Pedal::Half));
            *pedal = candidates
                .max_by_key(|pedal| {
                    ui.painter()
                        .layout_no_wrap(pedal.text(), FontId::proportional(12.0), Color32::WHITE)
                        .size()
                        .x
                        .to_bits()
                })
                .unwrap();
        }
    });
    output.textures_delta.clear();
    let travel = |state| match state {
        keyboard::Pedal::Up => 0.0,
        keyboard::Pedal::Down => 1.0,
        keyboard::Pedal::Half(value) => f32::from(value) / 100.0,
    };
    let mut engine = crate::PianoEngine::new(crate::model::model().unwrap()).unwrap();
    for event in [
        Event::Sustain(travel(pedals[0])),
        Event::Sostenuto(pedals[1] == keyboard::Pedal::Down),
        Event::Soft(travel(pedals[2])),
    ] {
        engine.event(event);
    }
    editor.state.publish(&engine);
    let note = 60;
    let mut edits = NoteEdits::default();
    for field in NoteField::ALL {
        edits.set(note, field, crate::params::note_desc(field).max);
    }
    editor.params.recompute.set_note_edits(&edits);

    // The standalone note list is shown at wider sizes only. Draw that same list separately,
    // at its production column width, inside the 480-point frame.
    let mut list = inspector::Inspector::new(1);
    let mut output = ctx.run_ui(input(), |ui| editor.draw(ui));
    output.textures_delta.clear();
    let mut output = ctx.run_ui(input(), |ui| editor.draw(ui));
    output.textures_delta.clear();
    let mut list_output = ctx.run_ui(input(), |ui| {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)))
            .show(ui, |ui| {
                let frame = inspector::Frame {
                    physical: None,
                    pulse_disabled_reason: None,
                    params: &editor.params.store,
                    backend: editor.params.as_ref(),
                    selected_string: &editor.state.selected_string,
                    string_counts: None,
                    host: editor.host.as_ref(),
                    palette: Palette::LIGHT,
                    class: WidthClass::Standard,
                    list_height: 120.0,
                };
                ui.vertical(|ui| {
                    ui.set_width(inspector::LIST_WIDTH);
                    list.list(ui, &frame, &|n| edits.count(n), note);
                });
            });
    });
    list_output.textures_delta.clear();

    let mut failures = Vec::new();
    let mut check = |shapes: &[egui::epaint::ClippedShape], labels: &[String], limit: f32| {
        for label in labels {
            let found: Vec<_> = shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some((text, shape.clip_rect))
                    }
                    _ => None,
                })
                .collect();
            if found.is_empty() {
                failures.push(format!("{label:?} was not drawn"));
            }
            for (text, clip) in found {
                let rect = text.visual_bounding_rect();
                println!(
                    "{label:?}: x {:.1}–{:.1}, limit {limit:.1}",
                    rect.left(),
                    rect.right()
                );
                if text.galley.elided
                    || text.galley.rows.len() != 1
                    || rect.left() < clip.left().max(16.0) - 0.5
                    || rect.right() > clip.right().min(limit) + 0.5
                {
                    failures.push(format!(
                        "{label:?}: {rect:?}, clip {clip:?}, right edge {limit}"
                    ));
                }
            }
        }
    };
    let dock_right = screen.right() - 16.0;
    check(
        &output.shapes,
        &[
            texts::PEDAL_SUSTAIN.text().to_owned(),
            texts::PEDAL_SOSTENUTO.text().to_owned(),
            texts::PEDAL_SOFT.text().to_owned(),
            pedals[0].text(),
            pedals[1].text(),
            pedals[2].text(),
            texts::ZOOM_ALL.short().to_owned(),
            texts::ZOOM_FOUR.short().to_owned(),
            texts::ZOOM_TWO.short().to_owned(),
            texts::NOTE_PICKER.short().to_owned(),
            "C4".to_owned(),
            texts::AUDITION.short().to_owned(),
        ],
        dock_right,
    );
    check(
        &output.shapes,
        &[texts::RESET_FIELD.short().to_owned()],
        dock_right,
    );
    check(
        &list_output.shapes,
        &[format!(
            "{:<4}{:>4}  {}",
            "C4",
            note,
            texts::EDITS_MANY.fill(&[("count", &edits.count(note).to_string())])
        )],
        16.0 + inspector::LIST_ROW_WIDTH,
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn panel_editor(
    tab: Tab,
    model: &'static crate::model_file::PianoModelV8,
    notes: Arc<EditorNotes>,
) -> PanelHarness {
    let host = Arc::new(TestHost::default());
    let state = Arc::new(EditorState::new(model));
    let params = Arc::<SharedParams>::default();
    let mut editor =
        PianoEditor::with_params(model, params.clone(), state, notes, host.clone(), 0, 1);
    editor.tunings = TuningsPanel::scan(None);
    PanelHarness {
        params,
        editor,
        host,
        tab,
        meters: Default::default(),
        wordmark: None,
    }
}

#[test]
fn every_width_class_shows_each_play_control_once_and_microtuning_only_when_wide() {
    let mut editor = test_editor(Tab::Play);
    let ctx = egui::Context::default();
    configure(&ctx);
    let names: Vec<&str> = play_sections(editor.params.store.table())
        .flat_map(|(_, controls)| controls.map(|(_, desc)| desc.short))
        .collect();
    // The resonance controls are on Edit, and on Play only when wide.
    let resonance_names: Vec<&str> =
        control_sections(editor.params.store.table(), &["Resonance & noises"])
            .flat_map(|(_, controls)| controls.map(|(_, desc)| desc.short))
            .collect();
    assert_eq!(resonance_names.len(), 7);
    for name in ["Resonance", "Release noise", "Pedal noise", "Variation"] {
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
    editor: PanelHarness,
    notes: Arc<EditorNotes>,
    cursor: EditorCursor,
    ctx: egui::Context,
    time: f64,
    focused: bool,
    size: egui::Vec2,
}

impl KeyboardHarness {
    fn new(tab: Tab) -> Self {
        Self::with_model(tab, crate::model::model().unwrap())
    }

    fn with_model(tab: Tab, model: &'static crate::model_file::PianoModelV8) -> Self {
        let notes = Arc::new(EditorNotes::default());
        let editor = panel_editor(tab, model, Arc::clone(&notes));
        let cursor = notes.cursor();
        let ctx = egui::Context::default();
        configure(&ctx);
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

    fn changes(&mut self) -> Vec<EditorChange> {
        let mut out = Vec::new();
        self.notes
            .drain(&mut self.cursor, |change| out.push(change));
        out
    }
}

fn change(key: u8, strike: Option<u8>, held: bool) -> EditorChange {
    EditorChange { key, strike, held }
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
    let mut engine = crate::PianoEngine::new(model).unwrap();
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
        editor.state.publish(&engine);
        let ctx = egui::Context::default();
        configure(&ctx);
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

fn edits(h: &KeyboardHarness) -> crate::dsp::NoteEdits {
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
    use crate::dsp::NoteField;
    let mut h = inspector_harness(egui::vec2(720.0, 1000.0));
    assert!(drawn(&mut h).iter().any(|t| t == "inherits Gain"));
    type_into(&mut h, "0.0 dB", "6", egui::Key::Enter);
    assert_eq!(edits(&h).get(60, NoteField::Level), Some(6.0));
    assert!(h.editor.host.state_dirty.load(Ordering::Acquire));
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
    h.editor.params.store.cells()[crate::params::CONTACT].set_from_gui(1.5);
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
    use crate::dsp::NoteField;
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
    static MODEL: std::sync::OnceLock<crate::model_file::PianoModelV8> = std::sync::OnceLock::new();
    let model = MODEL.get_or_init(|| {
        crate::model_file::PianoModelV8::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../models/piano/salamander-c5-physical/2026-12-10"),
        )
        .unwrap()
    });
    let mut h = KeyboardHarness::with_model(Tab::Edit, model);
    h.size = egui::vec2(width, 1000.0);
    h.frame(vec![]);
    h.frame(vec![]);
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
    assert!(!h.editor.host.state_dirty.load(Ordering::Acquire));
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
            assert_eq!(
                h.editor.state.selected_string.load(Ordering::Relaxed),
                index
            );
            assert!(!shown.iter().any(|s| s == "3"));
        }
    }
}

#[test]
fn string_drafts_compose_with_note_and_instrument_and_reset_independently() {
    use crate::dsp::{NoteField, StringField};
    let mut h = physical_inspector(720.0);
    let mut parents = edits(&h);
    parents.set(60, NoteField::Tune, 2.0);
    parents.set(60, NoteField::Release, 1.5);
    h.editor.params.recompute.set_note_edits(&parents);
    h.editor.params.store.cells()[crate::params::RELEASE].set_from_gui(2.0);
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
    assert!(h.editor.host.state_dirty.load(Ordering::Acquire));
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
    click_label(&mut h, "Reset all on key");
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
    use crate::dsp::StringField;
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
    assert!(h.editor.host.state_dirty.load(Ordering::Acquire));
}

fn open_key_settings(h: &mut KeyboardHarness, note: u8) {
    let pos = h.key(note, 0.9);
    h.move_to(pos);
    for pressed in [true, false] {
        h.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(h.changes().is_empty(), "secondary button must not play");
    }
    // The popup's first frame is egui's invisible sizing pass; let it settle above the key.
    h.frame(vec![]);
    h.frame(vec![]);
    assert_eq!(h.editor.dock.popup.map(|(note, _)| note), Some(note));
}

#[test]
fn key_settings_edit_and_reset_the_clicked_note_in_play_and_edit() {
    use crate::dsp::NoteField;

    for tab in [Tab::Play, Tab::Edit] {
        let mut h = KeyboardHarness::new(tab);
        h.size.y = 760.0;
        h.editor.inspector.modified_only = true;
        h.frame(vec![]);
        h.frame(vec![]);
        open_key_settings(&mut h, 64);
        assert_eq!(h.editor.dock.selected(), 60);
        assert!(drawn(&mut h).iter().any(|text| text == "E4 · MIDI 64"));

        type_into(&mut h, "0.0 dB", "6", egui::Key::Enter);
        assert_eq!(edits(&h).get(64, NoteField::Level), Some(6.0));
        assert_eq!(edits(&h).count(60), 0);
        assert!(h.editor.host.state_dirty.swap(false, Ordering::AcqRel));

        click_label(&mut h, "Reset note");
        assert_eq!(edits(&h).count(64), 0);
        assert!(h.editor.host.state_dirty.load(Ordering::Acquire));

        open_key_settings(&mut h, 65);
        assert_eq!(h.editor.dock.selected(), 60);
    }
}

#[test]
fn key_settings_stay_open_for_playing_keys_and_close_on_escape_close_or_tab_change() {
    let mut h = KeyboardHarness::new(Tab::Play);
    open_key_settings(&mut h, 64);

    let pos = h.key(65, 0.9);
    h.move_to(pos);
    h.button(pos, true);
    assert_eq!(
        h.changes(),
        vec![change(65, Some(keyboard::velocity(0.9)), true)]
    );
    h.button(pos, false);
    assert_eq!(h.changes(), vec![change(65, None, false)]);
    assert!(h.editor.dock.popup.is_some());

    h.frame(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]);
    assert!(h.editor.dock.popup.is_none());
    open_key_settings(&mut h, 64);
    click_label(&mut h, "Close");
    assert!(h.editor.dock.popup.is_none());
    open_key_settings(&mut h, 64);
    click_label(&mut h, "Edit");
    assert!(h.editor.dock.popup.is_none());
}

#[test]
fn keyboard_and_picker_shortcuts_open_settings_for_the_selected_note_and_scroll_to_it() {
    let mut h = KeyboardHarness::new(Tab::Play);
    let pos = h.key(64, 0.9);
    click(&mut h, pos);
    h.changes();
    h.editor.dock.set_zoom(keyboard::Zoom::TwoOctaves);
    h.frame(vec![]);
    for _ in 0..15 {
        h.frame(vec![]);
    }
    h.editor.state.selected_note.store(100, Ordering::Relaxed);
    assert!(h.key(100, 0.5).x > h.size.x);

    h.frame(vec![key_event(egui::Key::F10, egui::Modifiers::SHIFT)]);
    h.frame(vec![]);
    let (note, anchor) = h.editor.dock.popup.expect("Shift+F10 opens the settings");
    assert_eq!(note, 100);
    assert_eq!(anchor.center().x, h.key(100, 0.5).x);
    assert!((0.0..h.size.x).contains(&anchor.center().x));
    assert!(h.changes().is_empty());

    h.frame(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]);
    click_label(&mut h, "C4");
    h.frame(vec![key_event(egui::Key::Menu, egui::Modifiers::NONE)]);
    h.frame(vec![]);
    assert_eq!(h.editor.dock.popup.map(|(note, _)| note), Some(100));
}

#[test]
fn escape_in_a_value_field_restores_its_draft_and_keeps_the_key_settings_open() {
    use crate::dsp::NoteField;

    // The popup's own field (the inspector shows only modified notes, so none of its rows).
    for tab in [Tab::Play, Tab::Edit] {
        let mut h = KeyboardHarness::new(tab);
        h.size.y = 760.0;
        h.editor.inspector.modified_only = true;
        h.frame(vec![]);
        h.frame(vec![]);
        open_key_settings(&mut h, 64);
        type_into(&mut h, "0.0 dB", "9", egui::Key::Escape);
        assert_eq!(edits(&h).get(64, NoteField::Level), None, "{tab:?}");
        assert_eq!(
            h.editor.dock.popup.map(|(note, _)| note),
            Some(64),
            "{tab:?}"
        );

        // A second Escape, with no field focused, closes it.
        h.frame(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]);
        assert!(h.editor.dock.popup.is_none(), "{tab:?}");
    }
}

#[test]
fn enter_on_the_focused_keyboard_opens_settings_but_not_enter_in_the_picker() {
    // egui-baseview 0.9 drops Menu and F10, so Enter is the shortcut that works in the plugin.
    let mut h = KeyboardHarness::new(Tab::Edit);
    let pos = h.key(64, 0.9);
    click(&mut h, pos);
    h.frame(vec![]);
    assert!(h.editor.dock.popup.is_none());
    h.frame(vec![key_event(egui::Key::Enter, egui::Modifiers::NONE)]);
    h.frame(vec![]);
    assert_eq!(h.editor.dock.popup.map(|(note, _)| note), Some(64));

    h.frame(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]);
    assert!(h.editor.dock.popup.is_none());
    click_label(&mut h, "C4");
    h.frame(vec![key_event(egui::Key::Enter, egui::Modifiers::NONE)]);
    h.frame(vec![]);
    assert!(h.editor.dock.popup.is_none());
}

#[test]
fn key_settings_can_open_the_note_in_the_inspector() {
    for scope in [
        inspector::Scope::Instrument,
        inspector::Scope::Note,
        inspector::Scope::String,
    ] {
        let mut h = KeyboardHarness::new(Tab::Play);
        h.editor.inspector.scope = scope;
        open_key_settings(&mut h, 64);
        click_label(&mut h, "Open in the inspector");
        assert_eq!(h.editor.dock.selected(), 64);
        assert!(h.editor.dock.popup.is_none());
        let expected = if scope == inspector::Scope::String {
            inspector::Scope::String
        } else {
            inspector::Scope::Note
        };
        assert_eq!(h.editor.inspector.scope, expected);
        assert!(h.editor.take_tab_request() == Some(Tab::Edit));
        assert!(h.editor.take_tab_request().is_none());
    }
}

#[test]
fn key_settings_fit_above_edge_keys_at_minimum_and_maximum_widths() {
    for width in [480.0, 2560.0] {
        let mut h = KeyboardHarness::new(Tab::Play);
        h.size = egui::vec2(width, 360.0);
        h.frame(vec![]);
        h.frame(vec![]);
        for note in [21, 108] {
            open_key_settings(&mut h, note);
            let area = h
                .ctx
                .memory(|mem| mem.area_rect(egui::Id::unique("note_settings")))
                .unwrap();
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, h.size);
            assert!(window.contains_rect(area), "{window:?} contains {area:?}");
            assert!(
                area.bottom() <= h.key(note, 0.0).y,
                "{area:?} covers the keys"
            );
        }
    }
}

/// T-027: the browser spike's `EditorState` publishes the editor's own held keys, and both
/// the held and sounding marks light up.
#[test]
fn local_state_publishes_the_editors_own_held_keys() {
    let state = EditorState::new_local(std::array::from_fn(|key| key >= 68));
    let undamped = state.view.keys().undamped;
    assert!(!undamped.contains(67));
    assert!(undamped.contains(68));
    assert!(undamped.contains(87));

    let mut held = [false; crate::model_file::KEYS];
    held[39] = true; // MIDI 60
    state.publish_local_keys(&held);
    let keys = state.view.keys();
    assert!(keys.held.contains(39));
    assert!(keys.sounding.contains(39));
    assert!(!keys.held.contains(38));

    held[39] = false;
    state.publish_local_keys(&held);
    assert!(!state.view.keys().held.contains(39));
}

#[test]
fn phone_uses_remote_parameters_and_piano_state() {
    struct Mirror;
    impl instruments_gui::ParamAccess for Mirror {
        fn table(&self) -> ParamTable {
            crate::params::PARAMETERS
        }
        fn value(&self, index: usize) -> f32 {
            self.table().entries()[index].default
        }
        fn set(&self, _: usize, _: f32) {
            panic!("rendering must not send edits")
        }
        fn set_gesture(&self, _: usize, active: bool) -> bool {
            assert!(!active);
            false
        }
    }
    impl PianoBackend for Mirror {
        fn note_edits(&self) -> NoteEdits {
            Default::default()
        }
        fn string_edits(&self) -> StringEdits {
            Default::default()
        }
        fn set_note_edits(&self, _: &NoteEdits) {
            unreachable!()
        }
        fn set_string_edits(&self, _: &StringEdits) {
            unreachable!()
        }
    }
    impl TuningBackend for Mirror {
        fn mts_status(&self) -> MtsStatus {
            Default::default()
        }
        fn scala_view(&self) -> ScalaView {
            ScalaView {
                files: Some(TuningFiles {
                    scl_name: "Remote.scl".into(),
                    ..Default::default()
                }),
                description: "Remote scale".into(),
                ..Default::default()
            }
        }
        fn install_scala(&self, _: Option<TuningFiles>) -> Result<(), String> {
            unreachable!()
        }
        fn supports_local_scala_files(&self) -> bool {
            false
        }
    }
    let ctx = egui::Context::default();
    configure(&ctx);
    let host = Arc::new(TestHost::default());
    let state = Arc::new(EditorState::new_local([false; crate::model_file::KEYS]));
    state.set_undamped([0, 2]);
    state.publish_remote([1, 0], [4, 0], 70, true, 10);
    let mirror = Arc::new(Mirror);
    let mut editor = PianoEditor::with_backend(
        mirror.clone(),
        state,
        Arc::default(),
        host.clone(),
        "Piano".into(),
        String::new(),
        Some([3; crate::model_file::KEYS]),
        0,
        1,
    );
    editor.update();
    assert!(
        editor.keys.held.contains(0)
            && editor.keys.sounding.contains(2)
            && editor.keys.undamped.contains(65)
    );
    assert_eq!(editor.keys.pedals.sustain, 70);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360., 740.));
    let mut meters = Default::default();
    for (tab, scope) in [
        (Tab::Play, inspector::Scope::Instrument),
        (Tab::Edit, inspector::Scope::Note),
        (Tab::Edit, inspector::Scope::String),
        (Tab::Edit, inspector::Scope::Instrument),
    ] {
        editor.inspector.scope = scope;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let mut dock_meters = Default::default();
                let frame = |meters| Frame {
                    host: host.as_ref(),
                    params: mirror.as_ref(),
                    class: WidthClass::of(screen.width()),
                    palette: Palette::LIGHT,
                    tab,
                    meters,
                };
                let panel = egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8));
                egui::Panel::bottom("dock")
                    .frame(panel)
                    .min_size(editor.dock_height())
                    .show(ui, |ui| editor.dock(ui, frame(&mut dock_meters)));
                egui::CentralPanel::default()
                    .frame(panel)
                    .show(ui, |ui| match tab {
                        Tab::Play => editor.play(ui, frame(&mut meters)),
                        Tab::Edit => editor.edit(ui, frame(&mut meters)),
                    });
            },
        );
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
        for shape in &output.shapes {
            if let egui::Shape::Text(t) = &shape.shape
                && !t.galley.text().is_empty()
            {
                let bounds = t.visual_bounding_rect();
                assert!(
                    bounds.left() >= -1. && bounds.right() <= screen.right() + 1.,
                    "{} {bounds:?}",
                    t.galley.text()
                );
            }
        }
    }

    let mut output = ctx.run_ui(Default::default(), |ui| {
        editor.tunings.show(
            ui,
            mirror.as_ref(),
            instruments_gui::ParamAccess::value(mirror.as_ref(), MTS) >= 0.5,
            host.as_ref(),
            Palette::LIGHT,
        );
    });
    output.textures_delta.clear();
    let labels: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"Remote.scl") && labels.contains(&"Remote scale"));
    assert!(labels.contains(&instruments_gui::tunings::MTS_NO_MASTER.text()));
    assert!(!labels.contains(&instruments_gui::tunings::RESCAN.short()));
    assert!(!labels.contains(&instruments_gui::tunings::SCALA_NO_DIRECTORY.text()));
}

#[test]
fn physical_note_editor_uses_loaded_units_and_omits_unavailable_readouts() {
    use crate::dsp::NoteField;
    let mut h = inspector_harness(egui::vec2(920.0, 1500.0));
    let piano = Arc::new(Piano::from_model(
        crate::model::model().unwrap(),
        SharedParams::default(),
    ));
    h.editor.params = piano.params().clone();
    h.editor.backend = h.editor.params.clone();
    h.editor.local_model = Some((piano.clone(), piano.model()));

    let measured = piano.active_model();
    let shown = drawn(&mut h);
    assert!(shown.iter().any(|text| text == "PHYSICAL VALUES"));
    for prefix in ["f₀ ·", "Free T60 ·", "Damped T60 ·", "T_c (mf) ·"] {
        assert!(
            shown.iter().any(|text| text.starts_with(prefix)),
            "{prefix}"
        );
    }
    assert!(shown.iter().all(|text| !text.starts_with("m_H ·")));
    let disabled = button_rect(&mut h, "Hammer mass").center();
    h.move_to(disabled);
    h.time += 1.0;
    drawn(&mut h);
    assert!(
        drawn(&mut h)
            .iter()
            .any(|text| text.contains("Needs a physical model"))
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let switch = |path| {
        let entry = Piano::inspect_model_directory(&root.join(path)).unwrap();
        piano.set_loaded_model(piano.load_model(&entry).unwrap());
    };
    switch("salamander-c5-physical/2026-12-10");
    let base = piano.physical_values(60).unwrap().baseline.unwrap().mass_g;
    let shown = drawn(&mut h);
    assert!(shown.iter().any(|text| text.starts_with("m_H ·")));
    assert!(shown.iter().all(|text| !text.starts_with("L ·")));
    let requested = base * 1.15;
    type_into(
        &mut h,
        &format!("{base:.1} g"),
        &format!("{requested:.6} g"),
        egui::Key::Enter,
    );
    let factor = edits(&h).get(60, NoteField::HammerMass).unwrap();
    assert!((factor - 1.15).abs() < 1e-5);
    assert!(drawn(&mut h).contains(&format!("{requested:.1} g")));

    piano.set_loaded_model(piano.load_model(&measured).unwrap());
    assert!(drawn(&mut h).iter().all(|text| !text.ends_with(" g")));
    assert_eq!(edits(&h).get(60, NoteField::HammerMass), Some(factor));

    switch("salamander-c5-physical/2026-12-10");
    assert!(drawn(&mut h).contains(&format!("{requested:.1} g")));
    switch("parlour-grand-piano-1/2026-12-21-r2");
    assert!(drawn(&mut h).iter().any(|text| text.starts_with("L ·")));
}

#[test]
fn physical_inspector_glyphs_are_present_in_default_fonts() {
    let ctx = egui::Context::default();
    configure(&ctx);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let piano = Arc::new(
        Piano::with_model_directory(&root.join("parlour-grand-piano-1/2026-12-21-r2")).unwrap(),
    );
    let mut h = inspector_harness(egui::vec2(920.0, 1800.0));
    h.editor.params = piano.params().clone();
    h.editor.backend = h.editor.params.clone();
    h.editor.local_model = Some((piano.clone(), piano.model()));
    let texts = drawn(&mut h);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let id = egui::FontId::proportional(14.0);
        for text in &texts {
            assert!(
                ui.fonts_mut(|f| f.has_glyphs(&id, text)),
                "default proportional font lacks glyph in {text:?}"
            );
        }
    });
    output.textures_delta.clear();
}

#[test]
fn felt_stiffness_row_tracks_voicing_and_exponent_and_rejects_negative_input() {
    use crate::dsp::NoteField;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let piano = Arc::new(
        Piano::with_model_directory(&root.join("salamander-c5-physical/2026-12-10")).unwrap(),
    );
    let mut h = inspector_harness(egui::vec2(920.0, 1800.0));
    h.editor.params = piano.params().clone();
    h.editor.backend = h.editor.params.clone();
    h.editor.local_model = Some((piano.clone(), piano.model()));
    piano.params().store.cells()[crate::params::BRIGHTNESS].set_from_gui(4.0);
    piano.params().store.cells()[crate::params::CONTACT].set_from_gui(1.25);
    let mut notes = NoteEdits::default();
    notes.set(60, NoteField::FeltExponent, 0.5);
    notes.set(60, NoteField::HammerMass, 1.2);
    piano.params().recompute.set_note_edits(&notes);

    let shown = drawn(&mut h);
    let kh_line = shown
        .iter()
        .find(|text| text.starts_with("K_H · "))
        .unwrap()
        .clone();
    let kh_text = kh_line.strip_prefix("K_H · ").unwrap().to_owned();
    assert!(
        shown.iter().any(|text| text == &kh_text),
        "Felt stiffness input box should match Physical values {kh_text:?}; got {shown:?}"
    );

    // Typing a target K_H sets FeltStiffness so the resulting voiced K_H equals the target.
    let current_k = piano
        .physical_values(60)
        .unwrap()
        .key
        .hammer
        .unwrap()
        .felt_k_n_mm_p;
    let target_k = current_k * 1.5;
    type_into(
        &mut h,
        &kh_text,
        &format!("{target_k:.6}"),
        egui::Key::Enter,
    );
    let after_k = piano
        .physical_values(60)
        .unwrap()
        .key
        .hammer
        .unwrap()
        .felt_k_n_mm_p;
    assert!(
        (after_k / target_k - 1.0).abs() < 1e-4,
        "expected voiced K_H {target_k}, got {after_k}"
    );

    // Typing a negative hammer mass shows an invalid-number error instead of clamping.
    let mass_text = {
        let m = piano
            .physical_values(60)
            .unwrap()
            .key
            .hammer
            .unwrap()
            .mass_g;
        format!("{m:.1} g")
    };
    let before_mass = edits(&h).get(60, NoteField::HammerMass);
    type_into(&mut h, &mass_text, "-5 g", egui::Key::Enter);
    assert_eq!(edits(&h).get(60, NoteField::HammerMass), before_mass);
    assert!(
        drawn(&mut h)
            .iter()
            .any(|text| text.contains("Not a number:"))
    );

    // Overridden physical fields show the NOTE scope tag; unedited ones show MODEL.
    let shown = drawn(&mut h);
    let mass_idx = shown.iter().position(|t| t == "Hammer mass").unwrap();
    let stiff_idx = shown.iter().position(|t| t == "Felt stiffness").unwrap();
    let strike_idx = shown.iter().position(|t| t == "Strike position").unwrap();
    let width_idx = shown.iter().position(|t| t == "Hammer width").unwrap();
    assert!(shown[mass_idx..stiff_idx].iter().any(|t| t == "NOTE"));
    assert!(shown[strike_idx..width_idx].iter().any(|t| t == "MODEL"));
}

#[test]
fn precomputed_pulse_model_disables_inert_hammer_note_fields() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let piano = Arc::new(
        Piano::with_model_directory(&root.join("salamander-c5-physical-pulse/2026-12-14")).unwrap(),
    );
    let mut h = inspector_harness(egui::vec2(920.0, 1800.0));
    h.editor.params = piano.params().clone();
    h.editor.backend = h.editor.params.clone();
    h.editor.local_model = Some((piano.clone(), piano.model()));
    drawn(&mut h);
    for label in [
        "Brightness",
        "Hammer contact",
        "Hammer mass",
        "Felt stiffness",
        "Felt exponent",
    ] {
        let pos = button_rect(&mut h, label).center();
        h.move_to(pos);
        h.time += 1.0;
        drawn(&mut h);
        assert!(
            drawn(&mut h)
                .iter()
                .any(|text| text.contains("precomputed hammer pulse")),
            "{label} should be disabled on precomputed pulse models"
        );
    }
    // Strike position and Hammer width still affect base_g on pulse models, so they stay enabled.
    for label in ["Strike position", "Hammer width"] {
        let pos = button_rect(&mut h, label).center();
        h.move_to(pos);
        h.time += 1.0;
        drawn(&mut h);
        assert!(
            drawn(&mut h)
                .iter()
                .all(|text| !text.contains("precomputed hammer pulse")),
            "{label} should stay enabled on precomputed pulse models"
        );
    }
    // Offline Reference re-enables the hammer fields on pulse models.
    piano.set_offline(true, Duration::ZERO);
    drawn(&mut h);
    let pos = button_rect(&mut h, "Hammer mass").center();
    h.move_to(pos);
    h.time += 1.0;
    drawn(&mut h);
    assert!(
        drawn(&mut h)
            .iter()
            .all(|text| !text.contains("precomputed hammer pulse")),
        "offline Reference should re-enable Hammer mass on pulse models"
    );
}

#[test]
fn remote_loading_physical_model_shows_loading_and_popup_keeps_per_kind_hovers() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/piano");
    let model = PianoModelV8::load(&root.join("salamander-c5-physical/2026-12-10")).unwrap();
    let mut h = inspector_harness(egui::vec2(920.0, 1800.0));
    h.editor.string_counts = crate::params::string_counts(&model);
    // Remote backend returns None while PhysicalValues is in flight.
    assert!(h.editor.local_model.is_none());
    drawn(&mut h);
    let mass = button_rect(&mut h, "Hammer mass").center();
    h.move_to(mass);
    h.time += 1.0;
    drawn(&mut h);
    let texts = drawn(&mut h);
    assert!(texts.iter().any(|t| t.contains("Loading...")));
    assert!(texts.iter().all(|t| !t.contains("Needs a physical model")));

    // Brightness hover uses string_counts even when physical values are absent (as in note_popup).
    let bright = button_rect(&mut h, "Brightness").center();
    h.move_to(bright);
    h.time += 1.0;
    drawn(&mut h);
    assert!(
        drawn(&mut h)
            .iter()
            .any(|t| t.contains("Scales felt stiffness by 10^(b/4)"))
    );
}
