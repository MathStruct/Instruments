use super::*;
use instruments_piano::{Piano, params::EDIT_LIMITS};

fn test_editor<I: Editor>(tab: Tab) -> EditorApp<I> {
    test_editor_with(I::new_for_plugin().unwrap(), tab)
}

fn test_editor_with<I: Editor>(instrument: I, tab: Tab) -> EditorApp<I> {
    crate::testing::skip_user_midi_map_for_next_instance();
    let shared = InstrumentShared::new(instrument);
    let host = Arc::new(ClapEditorHost {
        handle: Mutex::new(None),
        state_dirty: Arc::clone(&shared.state_dirty),
        midi: Arc::clone(&shared.midi),
    });
    EditorApp::new(
        &shared,
        host,
        Arc::new(AtomicU8::new(Theme::Light as u8)),
        tab,
        crate::testing::editor_presets_open(),
    )
}

fn draw_at<I: Editor>(
    editor: &mut EditorApp<I>,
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

#[test]
fn the_header_fits_at_every_size_and_shows_the_model_name_only_when_wide() {
    check_header_fits(Language::English);
}

fn check_header_fits(language: Language) {
    let mut editor = test_editor::<Piano>(Tab::Play);
    let ctx = egui::Context::default();
    configure(&ctx);
    for size in [
        size::MIN,
        [600, 400],
        [699, 400],
        size::DEFAULT,
        [999, 400],
        [1100, 600],
        size::MAX,
    ] {
        let texts = draw_at(&mut editor, &ctx, size);
        // No two texts of the header overlap.
        let header: Vec<_> = texts.iter().filter(|(_, r)| r.top() < 50.0).collect();
        for (i, (a, ra)) in header.iter().enumerate() {
            for (b, rb) in &header[i + 1..] {
                assert!(
                    !ra.shrink(0.5).intersects(rb.shrink(0.5)),
                    "{a:?} overlaps {b:?} at {size:?}: {ra:?} {rb:?}"
                );
            }
        }
        for entry in [
            &texts::PLAY,
            &texts::EDIT,
            &texts::OCTAVE_DOWN,
            &texts::OCTAVE_UP,
            &texts::DETAILS,
            &texts::PRESETS,
        ] {
            let key = format!("{}.{}.short", entry.namespace, entry.key);
            let label = i18n::lookup(language, &key, entry.short);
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
        let wide = WidthClass::of(size[0] as f32) == WidthClass::Wide;
        assert_eq!(
            texts.iter().any(|(text, _)| text.starts_with("PIANO · ")),
            wide,
            "model name in the header at {size:?}"
        );
    }
}

#[test]
fn dragging_the_corner_grip_requests_the_new_size() {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};

    let mut editor = test_editor::<Piano>(Tab::Play);
    let request = Arc::clone(&editor.grip.request);
    let ctx = egui::Context::default();
    configure(&ctx);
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

struct ShellHarness {
    editor: EditorApp<Piano>,
    ctx: egui::Context,
    time: f64,
    focused: bool,
    size: egui::Vec2,
}

impl ShellHarness {
    fn new(tab: Tab) -> Self {
        Self::with_editor(test_editor(tab))
    }

    fn with_editor(editor: EditorApp<Piano>) -> Self {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut harness = Self {
            editor,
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
        if let Some(tree) = &output.platform_output.accesskit_update {
            use egui::{Role, accesskit::Action};

            // Egui does not expose the pass's WidgetRects. Check the controls from
            // its independent AccessKit tree, including custom widgets with WidgetInfo.
            let mut controls = 0;
            for (id, node) in &tree.nodes {
                if node.role() != Role::Label
                    && (node.supports_action(Action::Focus) || node.supports_action(Action::Click))
                {
                    assert!(
                        node.description().is_some_and(|text| !text.is_empty()),
                        "missing description for {id:?}: {node:?}",
                    );
                    controls += 1;
                }
            }
            assert!(
                controls >= 5,
                "unexpectedly empty editor accessibility tree"
            );
        }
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
}

/// The rectangle of the text `label` drawn in the last frame.
fn button_rect(h: &mut ShellHarness, label: &str) -> egui::Rect {
    find_label(h, label).unwrap_or_else(|| panic!("{label} is drawn"))
}

/// Draws one frame and returns where `label` is drawn, if it is.
fn find_label(h: &mut ShellHarness, label: &str) -> Option<egui::Rect> {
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
    found
}

/// The keyboard stays inside the window at every size and zoom step, spans its width, and a
/// zoomed keyboard scrolls to the selected note (T-046 D7).
fn click(h: &mut ShellHarness, pos: egui::Pos2) {
    h.move_to(pos);
    h.button(pos, true);
    h.button(pos, false);
}

fn click_label(h: &mut ShellHarness, label: &str) {
    let pos = button_rect(h, label).center();
    click(h, pos);
}

#[test]
fn header_octaves_clamp_and_double_click_resets_typed_transpose() {
    let mut h = ShellHarness::new(Tab::Play);
    let shift = Arc::clone(&h.editor.transpose);
    shift.store(43, Ordering::Relaxed);
    click_label(&mut h, "Oct +");
    assert_eq!(shift.load(Ordering::Relaxed), 48);
    click_label(&mut h, "Oct +");
    assert_eq!(shift.load(Ordering::Relaxed), 48);
    click_label(&mut h, "Oct -");
    assert_eq!(shift.load(Ordering::Relaxed), 36);
    type_into(&mut h, "+36", "-47", egui::Key::Enter);
    assert_eq!(shift.load(Ordering::Relaxed), -47);
    click_label(&mut h, "Oct -");
    assert_eq!(shift.load(Ordering::Relaxed), -48);
    let pos = button_rect(&mut h, "−48").center();
    h.time += 1.0;
    click(&mut h, pos);
    click(&mut h, pos);
    h.frame(vec![]);
    assert_eq!(shift.load(Ordering::Relaxed), 0);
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
fn type_into(h: &mut ShellHarness, shown: &str, text: &str, end: egui::Key) {
    let field = button_rect(h, shown).center();
    click(h, field);
    h.frame(vec![
        key_event(egui::Key::A, egui::Modifiers::COMMAND),
        egui::Event::Text(text.into()),
    ]);
    h.frame(vec![key_event(end, egui::Modifiers::NONE)]);
    h.frame(vec![]);
}

fn drawn(h: &mut ShellHarness) -> Vec<String> {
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
fn presets_view(width: f32) -> ShellHarness {
    let mut h = ShellHarness::new(Tab::Play);
    h.size = egui::vec2(width, 1400.0);
    h.frame(vec![]);
    h.frame(vec![]);
    click_label(&mut h, "Presets");
    h
}

/// The texts of one frame of `h`'s editor with their clip-intersected rects.
fn drawn_clipped(h: &mut ShellHarness) -> Vec<(String, egui::Rect)> {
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
        let mut h = ShellHarness::new(Tab::Play);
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
    assert!(h.editor.instrument.store().cells()[a4].set_gesture(true));
    let before = h.editor.instrument.store().cells()[a4].value();
    click_label(&mut h, "Baroque pitch");
    assert!(
        !h.editor.instrument.store().cells()[a4].set_gesture(false),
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
        h.editor.instrument.store().cells()[a4].value(),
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
    h.editor.instrument.store().cells()[a4].set_from_gui(435.0);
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
    h.editor.instrument.store().cells()[a4].set_from_gui(442.0);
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
    let before = h.editor.instrument.store().cells()[a4].value();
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
    assert_eq!(h.editor.instrument.store().cells()[a4].value(), before);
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
    assert!(
        drawn(&mut h)
            .iter()
            .any(|t| t == "Could not load preset: Invalid Scala tuning")
    );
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
    let prompt = |h: &mut ShellHarness| {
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
    let feedback = Arc::new(Mutex::new(None));
    *feedback.lock().unwrap() = Some(crate::ImportFeedback {
        seq: 7,
        label: "Old Piano".into(),
        result: Ok(instruments_piano::presets::ApplyReport::default()),
    });
    let mut editor = test_editor::<Piano>(Tab::Play);
    editor.presets_open = true;
    editor.import_feedback = Arc::clone(&feedback);
    editor.presets_panel = presets::PresetsPanel::scan(&feedback);
    let ctx = egui::Context::default();
    configure(&ctx);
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
    let mut h = ShellHarness::new(Tab::Play);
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

#[test]
fn the_second_instruments_play_tab_draws_in_the_shell() {
    use crate::entry::tests::Sine;

    let mut editor = test_editor::<Sine>(Tab::Play);
    let ctx = egui::Context::default();
    configure(&ctx);
    // A wide window, where the header shows the instrument's title.
    let texts = draw_at(&mut editor, &ctx, [1100, 600]);
    assert!(texts.iter().any(|(text, _)| text == "SINE"));
    assert!(texts.iter().any(|(text, _)| text == "Play"));
    assert!(texts.iter().any(|(text, _)| text == "Touch"));
}

#[test]
fn editor_controls_are_described_across_views_and_overlays() {
    check_value_text(Language::English);
    check_control_descriptions();
}

#[test]
fn editor_controls_are_described_in_german() {
    check_localised_control_descriptions(Language::German);
}

#[test]
fn editor_controls_are_described_in_chinese() {
    check_localised_control_descriptions(Language::SimplifiedChinese);
}

fn check_localised_control_descriptions(language: Language) {
    // The production language is process-wide. Use a child test process so other shell tests
    // can keep asserting English strings when the test binary runs with multiple threads.
    const CHILD: &str = "INSTRUMENTS_TEST_ACCESSKIT_LANGUAGE";
    if std::env::var(CHILD).as_deref() == Ok(language.tag()) {
        i18n::set_language(language);
        check_header_fits(language);
        check_value_text(language);
        check_control_descriptions();
        if language == Language::German {
            check_midi_control_menu();
        }
        return;
    }
    let test = match language {
        Language::German => "editor_controls_are_described_in_german",
        Language::SimplifiedChinese => "editor_controls_are_described_in_chinese",
        Language::English => unreachable!(),
    };
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("gui::tests::{test}"), "--nocapture"])
        .env(CHILD, language.tag())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

use instruments_gui::i18n::{self, Language};

fn check_control_descriptions() {
    use instruments_piano::{
        dsp::{NoteField, StringField},
        params,
    };
    let label = |key, english| i18n::lookup(i18n::current_language(), key, english);
    let dir = PresetDir::new("editor-descriptions");
    let existing = dir.join("my-piano.inpiano");
    write_user_preset(&dir, "my-piano.inpiano", "My Piano", 440.0);
    assert!(existing.is_file());
    let model = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5-physical/2026-12-10");
    let instrument = Piano::with_model_directory(&model).unwrap();
    let mut h = ShellHarness::with_editor(test_editor_with(instrument, Tab::Play));
    // Keep the quality combobox and its popup visible below the Note readouts.
    h.size = egui::vec2(1100.0, 1800.0);
    h.ctx.enable_accesskit();
    h.frame(vec![]);
    click_label(&mut h, label("ui.piano.zoom_four.short", "4 oct"));
    click_label(&mut h, label("ui.piano.zoom_two.short", "2 oct"));
    click_label(&mut h, label("ui.piano.zoom_all.short", "88"));
    let a4 = &params::DESCRIPTIONS[params::A4];
    let a4_value = instruments_gui::texts::format_value("param", a4, 440.0);
    type_into(&mut h, &a4_value, "440", egui::Key::Enter);
    click_label(&mut h, "C");
    // Root has twelve options, so its popup also exercises the nested scrollbar.
    h.frame(vec![]);
    h.frame(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]);

    click_label(&mut h, label("ui.plugin.edit.short", "Edit"));
    click_label(&mut h, label("param.quality.value.0", "Ultra"));
    click_label(&mut h, label("param.quality.value.4", "Custom"));
    assert_eq!(
        h.editor.instrument.store().cells()[params::QUALITY_LEVEL].value(),
        4.0
    );
    click_label(&mut h, label("ui.gui.no_scale.short", "None"));
    h.frame(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]);
    click_label(&mut h, label("ui.gui.default_mapping.short", "Default"));
    h.frame(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]);

    let changes = &h.editor.instrument.params().recompute;
    let mut notes = changes.note_edits();
    notes.set(60, NoteField::Tune, 1.0);
    changes.set_note_edits(&notes);
    let mut strings = changes.string_edits();
    strings.set(60, 0, StringField::Detune, 1.0);
    changes.set_string_edits(&strings);
    click_label(&mut h, label("ui.piano.note.short", "Note"));
    click_label(
        &mut h,
        label("ui.piano.reset_all_notes.short", "Reset all notes"),
    );
    click_label(&mut h, label("ui.piano.cancel_reset.short", "No"));
    click_label(&mut h, label("ui.piano.string.short", "String"));
    let search = label("ui.piano.search.short", "Search...");
    let detune = label("string.detune.short", "Detune");
    for term in [detune, "Detune"] {
        type_into(&mut h, search, term, egui::Key::Enter);
        assert!(drawn(&mut h).iter().any(|text| text == detune));
        assert!(
            !drawn(&mut h)
                .iter()
                .any(|text| text == label("string.release.short", "Release"))
        );
        click_label(&mut h, label("ui.piano.clear_search.short", "×"));
    }
    click_label(
        &mut h,
        label("ui.piano.reset_all_strings.short", "Reset all strings"),
    );
    click_label(&mut h, label("ui.piano.cancel_reset.short", "No"));
    click_label(&mut h, label("ui.piano.modified.short", "Modified"));
    type_into(
        &mut h,
        label("ui.piano.search.short", "Search..."),
        "tune",
        egui::Key::Enter,
    );
    click_label(&mut h, label("ui.piano.clear_search.short", "×"));
    click_label(&mut h, label("ui.piano.instrument.short", "Instrument"));

    click_label(&mut h, label("ui.plugin.details.short", "Details"));
    click_label(&mut h, label("ui.plugin.language_system.short", "System"));
    h.frame(vec![]);
    assert!(drawn(&mut h).iter().any(|text| text == "简体中文"));
    h.frame(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]);
    click_label(&mut h, label("ui.plugin.presets.short", "Presets"));
    click_label(&mut h, label("ui.plugin.export.short", "Export"));
    assert!(
        drawn(&mut h)
            .iter()
            .any(|text| *text == texts::OVERWRITE_QUESTION.fill(&[("name", "my-piano.inpiano")]))
    );
    click_label(&mut h, label("ui.plugin.cancel.short", "Cancel"));
}

fn electric_organ_texts() -> impl Iterator<Item = (String, &'static str)> {
    instruments_tonewheel_organ::editor::text_pairs()
        .chain(instruments_combo_organ::editor::text_pairs())
}

fn organ_texts() -> impl Iterator<Item = (String, &'static str)> {
    instruments_pipe_organ::editor::text_pairs().chain(electric_organ_texts())
}

#[test]
fn editor_catalogues_have_unique_keys_and_valid_text() {
    use std::collections::BTreeMap;

    let description_fields = [
        ("ui.piano.string_pick.description", "{name}"),
        ("ui.piano.note_row.description", "{name}"),
        ("ui.gui.scale_file.description", "{name}"),
        ("ui.gui.mapping_file.description", "{name}"),
        ("ui.gui.rescan.description", "{name}"),
        ("ui.plugin.preset_creator.description", "{name}"),
        ("ui.plugin.preset_details.description", "{name}"),
        ("ui.plugin.preset_full.description", "{name}"),
        ("ui.plugin.preset_full.description", "{description}"),
    ];
    let mut catalogue = BTreeMap::new();
    for (key, text) in instruments_gui::texts::text_pairs()
        .chain(instruments_piano::editor::text_pairs())
        .chain(texts::text_pairs())
        .chain(organ_texts())
        .chain(instruments_electric_piano::editor::text_pairs())
    {
        assert!(catalogue.insert(key.clone(), text).is_none(), "{key}");
        let parts: Vec<_> = key.split('.').collect();
        assert!(
            parts.iter().all(|slug| !slug.is_empty()
                && slug.bytes().all(|byte| byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || byte == b'_')),
            "{key}"
        );
        assert!(!text.trim().is_empty(), "{key}");
        assert!(placeholders(text).is_some(), "{key}: {text}");
        let field = match parts.as_slice() {
            [
                "ui",
                "gui" | "piano" | "plugin" | "pipe_organ" | "tonewheel_organ" | "combo_organ"
                | "electric_piano",
                _,
                field @ ("short" | "description"),
            ]
            | [
                "param" | "note" | "string",
                _,
                field @ ("short" | "description"),
            ] => *field,
            ["reason", _]
            | ["ui", "gui", _]
            | [
                "ui",
                "piano" | "plugin" | "pipe_organ" | "tonewheel_organ" | "combo_organ"
                | "electric_piano",
                ..,
            ]
            | ["unit", _] => {
                continue;
            }
            ["param" | "note" | "string", _, "value", index] => {
                assert!(index.parse::<usize>().is_ok(), "{key}");
                continue;
            }
            _ => panic!("invalid catalogue key {key}"),
        };
        // The original control labels and descriptions use Latin-1.
        assert!(
            text.chars().all(|c| u32::from(c) <= 0xFF),
            "{key}: {text:?}"
        );
        match field {
            // The note popup's action has room for the full label.
            "short" if key == "ui.piano.open_inspector.short" => {}
            "short" => assert!(text.chars().count() <= 18, "{key}: {text}"),
            "description" => {
                assert!(text.ends_with('.'), "{key}: {text}");
                let mut remainder = text.to_owned();
                for (_, placeholder) in description_fields.iter().filter(|(entry, _)| *entry == key)
                {
                    assert_eq!(remainder.matches(placeholder).count(), 1, "{key}");
                    remainder = remainder.replace(placeholder, "");
                }
                assert!(!remainder.contains(['{', '}']), "{key}: {remainder}");
            }
            _ => unreachable!(),
        }
    }
    for (key, _) in description_fields {
        assert!(catalogue.contains_key(key), "{key}");
    }

    for language in [Language::German, Language::SimplifiedChinese] {
        let translated = i18n::catalogue(language).unwrap();
        check_catalogue(&catalogue, translated).unwrap_or_else(|error| {
            panic!("{}: {error}", language.tag());
        });
        if language == Language::German {
            for (key, translation) in translated {
                assert!(translation.chars().all(|c| u32::from(c) <= 0xFF), "{key}");
            }
        }
    }

    let ctx = egui::Context::default();
    configure(&ctx);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        for (key, english) in &catalogue {
            let value = key.contains(".value.");
            let max_width = match key.as_str() {
                "ui.piano.open_inspector.short" => 150.0,
                short if short.ends_with(".short") => 106.0,
                _ if value => instruments_gui::texts::VALUE_LABEL_WIDTH,
                _ => continue,
            };
            for language in Language::ALL {
                let label = i18n::lookup(language, key, english);
                let font = if value {
                    egui::TextStyle::Button.resolve(ui.style())
                } else {
                    egui::TextStyle::Body.resolve(ui.style())
                };
                let width = ui
                    .painter()
                    .layout_no_wrap(label.to_owned(), font, egui::Color32::WHITE)
                    .size()
                    .x;
                assert!(
                    width <= max_width,
                    "{} {key}: {label:?} is {width} points wide",
                    language.tag()
                );
            }
        }
    });
    output.textures_delta.clear();
}

fn check_catalogue(
    english: &std::collections::BTreeMap<String, &str>,
    translated: &i18n::Catalogue,
) -> Result<(), String> {
    for (key, source) in english {
        let text = translated
            .get(key)
            .ok_or_else(|| format!("missing {key}"))?;
        if text.trim().is_empty() {
            return Err(format!("empty {key}"));
        }
        let expected = placeholders(source);
        if expected.is_none() || placeholders(text) != expected {
            return Err(format!("invalid placeholders in {key}: {text:?}"));
        }
    }
    if let Some(extra) = translated.keys().find(|key| !english.contains_key(*key)) {
        return Err(format!("extra {extra}"));
    }
    Ok(())
}

fn placeholders(mut text: &str) -> Option<Vec<&str>> {
    let mut names = Vec::new();
    while let Some((before, after_open)) = text.split_once('{') {
        let (name, after_close) = after_open.split_once('}')?;
        if before.contains('}') || name.is_empty() || name.contains('{') {
            return None;
        }
        names.push(name);
        text = after_close;
    }
    names.sort_unstable();
    (!text.contains('}')).then_some(names)
}

#[test]
fn catalogue_checker_rejects_missing_extra_and_mismatched_text() {
    let english = [("a".to_owned(), "Hello {first} {last}.")].into();
    let correct = [("a".to_owned(), "{last}, {first}.".to_owned())].into();
    assert!(check_catalogue(&english, &correct).is_ok());
    assert_eq!(
        check_catalogue(&english, &Default::default()),
        Err("missing a".into())
    );
    let mut extra = correct;
    extra.insert("b".into(), "Extra.".into());
    assert_eq!(check_catalogue(&english, &extra), Err("extra b".into()));
    for text in [
        "{first} {other}",
        "{first}",
        "{first} {last} {last}",
        "{first} {last}}",
    ] {
        let wrong = [("a".to_owned(), text.to_owned())].into();
        assert!(
            check_catalogue(&english, &wrong)
                .unwrap_err()
                .starts_with("invalid placeholders")
        );
    }
}

fn check_value_text(language: Language) {
    use instruments_gui::texts::{format_value, parse_value, unit_key};
    use instruments_piano::params::{
        DESCRIPTIONS, NOTE_FIELD_DESCRIPTIONS, STRING_FIELD_DESCRIPTIONS,
    };

    assert_eq!(unit_key("x"), unit_key("×"));
    for (namespace, table) in [
        ("param", &DESCRIPTIONS[..]),
        ("note", &NOTE_FIELD_DESCRIPTIONS[..]),
        ("string", &STRING_FIELD_DESCRIPTIONS[..]),
    ] {
        for desc in table {
            let catalogue = i18n::catalogue(language);
            let unit = if desc.unit.is_empty() {
                ""
            } else {
                let key = unit_key(desc.unit).expect(desc.unit);
                catalogue.map_or(desc.unit, |entries| entries.get(key).expect(key))
            };
            if desc.labels.is_empty() {
                for value in [desc.default, desc.min - 1.0, desc.max + 1.0] {
                    let value = f64::from(value);
                    let mut english = String::new();
                    desc.format(value, &mut english).unwrap();
                    let localized = format_value(namespace, desc, value);
                    let number = english.strip_suffix(desc.unit).unwrap();
                    assert_eq!(localized, format!("{number}{unit}"), "{}", desc.key);
                    let expected = desc.parse(&english);
                    assert!(expected.is_some());
                    assert_eq!(
                        parse_value(namespace, desc, &english),
                        expected,
                        "{english}"
                    );
                    assert_eq!(
                        parse_value(namespace, desc, &localized),
                        expected,
                        "{localized}"
                    );
                }
            }
            for (index, english) in desc.labels.iter().enumerate() {
                let key = format!("{namespace}.{}.value.{index}", desc.key);
                let value = index as f64;
                let expected = catalogue.map_or(*english, |entries| entries.get(&key).expect(&key));
                let localized = format_value(namespace, desc, value);
                assert_eq!(localized, expected, "{key}");
                assert_eq!(parse_value(namespace, desc, english), Some(value), "{key}");
                assert_eq!(
                    parse_value(namespace, desc, &localized),
                    Some(value),
                    "{key}"
                );
            }
        }
    }
}

#[test]
fn midi_control_menu_learns_and_requires_pedal_confirmation() {
    check_midi_control_menu();
}

fn check_midi_control_menu() {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
    use instruments_params::midi_map::{Message, Source};
    use instruments_piano::params::GAIN_ID;

    let label = |key, english| i18n::lookup(i18n::current_language(), key, english);
    let mut editor = test_editor::<Piano>(Tab::Play);
    let midi = Arc::clone(&editor.midi);
    midi.set_project_override(true);
    let mut audio = midi.activate();
    let ctx = egui::Context::default();
    configure(&ctx);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(720.0, 480.0));
    let mut time = 0.0;
    let mut frame = |events: Vec<Event>| {
        time += 0.03;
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
        output
    };
    let locate = |output: &egui::FullOutput, label: &str| {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    let rect = text.visual_bounding_rect().intersect(clipped.clip_rect);
                    assert!(
                        rect.is_positive() && screen.contains_rect(rect),
                        "{label}: {rect:?}"
                    );
                    Some(rect.center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing visible label {label}"))
    };
    let click = |frame: &mut dyn FnMut(Vec<Event>) -> egui::FullOutput, pos, button| {
        let pointer = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(pos), pointer(true)]);
        frame(vec![pointer(false)]);
        frame(vec![])
    };
    frame(vec![]);
    let gain = locate(&frame(vec![]), "Gain");
    let menu = click(&mut frame, gain, PointerButton::Secondary);
    let learn = locate(&menu, label("ui.gui.midi_learn", "Learn MIDI"));
    click(&mut frame, learn, PointerButton::Primary);
    assert_eq!(midi.learning(), Some(GAIN_ID));

    assert!(audio.report(
        &midi,
        Message {
            source: Source::Cc(64),
            channel: 3,
            value: 127
        }
    ));
    frame(vec![]);
    assert_eq!(midi.learning(), None);
    assert!(midi.mapping(GAIN_ID).is_none());
    let use_pedal = locate(&frame(vec![]), label("ui.gui.midi_use_pedal", "Use pedal"));
    click(&mut frame, use_pedal, PointerButton::Primary);
    let mapping = midi.mapping(GAIN_ID).unwrap();
    assert_eq!((mapping.source, mapping.channel), (Source::Cc(64), Some(3)));
}

#[test]
fn key_settings_close_when_presets_or_details_open() {
    for overlay in ["Presets", "Details"] {
        let mut h = ShellHarness::new(Tab::Play);
        click_label(&mut h, "C4");
        h.frame(vec![key_event(egui::Key::F10, egui::Modifiers::SHIFT)]);
        h.frame(vec![]);
        assert!(find_label(&mut h, "Open in the inspector").is_some());
        click_label(&mut h, overlay);
        h.frame(vec![]);
        assert!(
            find_label(&mut h, "Open in the inspector").is_none(),
            "the note's settings stay open over {overlay}"
        );
    }
}

#[test]
fn opening_key_settings_in_the_inspector_switches_to_edit_and_closes_overlays() {
    for overlay in ["Presets", "Details"] {
        let mut h = ShellHarness::new(Tab::Play);
        click_label(&mut h, overlay);
        assert!(h.editor.details_open || h.editor.presets_open);
        click_label(&mut h, "C4");
        h.frame(vec![key_event(egui::Key::F10, egui::Modifiers::SHIFT)]);
        h.frame(vec![]);
        click_label(&mut h, "Open in the inspector");
        assert!(h.editor.tab == Tab::Edit);
        assert!(!h.editor.details_open);
        assert!(!h.editor.presets_open);
    }
}

#[test]
fn models_and_details_follow_measured_and_physical_models() {
    use instruments_gui::ParamAccess;
    let mut editor = test_editor::<Piano>(Tab::Play);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5-physical/2026-12-10");
    let catalog = instruments_instrument::ModelCatalog::scan::<Piano>(&[], &[path]);
    let key = catalog
        .entries
        .iter()
        .find(|e| e.kind_label == "physical")
        .unwrap()
        .key
        .clone();
    editor.manager.replace_catalog(catalog);
    editor
        .manager
        .set_ab_slots(Some(editor.manager.active_entry().key), Some(key.clone()));
    let ctx = egui::Context::default();
    configure(&ctx);
    for (kind, disabled) in [("measured-modal", true), ("physical", false)] {
        if !disabled {
            editor.manager.switch_sync(&key).unwrap();
        }
        editor.models_open = true;
        editor.details_open = false;
        let texts = draw_at(&mut editor, &ctx, [1100, 700]);
        assert!(texts.iter().any(|(s, _)| s.contains(" | ")));
        assert_eq!(editor.models.active().unwrap().kind, kind);
        assert_eq!(
            editor
                .params
                .param_disabled_reason(instruments_piano::params::SOFT_DEPTH)
                .is_some(),
            !disabled
        );
        editor.models_open = false;
        editor.details_open = true;
        let texts = draw_at(&mut editor, &ctx, [1100, 700]);
        assert!(texts.iter().any(|(s, _)| s.contains("Block CPU load")));
        assert!(texts.iter().any(|(s, _)| s.starts_with(kind)));
    }
}

/// T-143: a right click on a pedal in the dock offers *Invert*.
#[test]
fn pedal_context_menu_inverts_the_polarity() {
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};

    for width in [360.0, 1100.0] {
        let mut editor = test_editor::<Piano>(Tab::Play);
        let midi = Arc::clone(&editor.midi);
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut time = 0.0;
        let mut frame = |events: Vec<Event>| {
            time += 0.03;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 700.0))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| editor.draw(ui),
            );
            output.textures_delta.clear();
            output
        };
        let find = |output: &egui::FullOutput, label: &str| {
            output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
        };
        let mut click = |label: &str, button| {
            let pos = find(&frame(vec![]), label).unwrap_or_else(|| panic!("{label} at {width}"));
            let pointer = |pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![Event::PointerMoved(pos), pointer(true)]);
            frame(vec![pointer(false)]);
            frame(vec![]);
        };
        click("Sostenuto", PointerButton::Secondary);
        click("Invert", PointerButton::Primary);
        assert_eq!(midi.pedals.load(), [false, true, false]);
        click("Sostenuto", PointerButton::Secondary);
        click("Invert", PointerButton::Primary);
        assert_eq!(midi.pedals.load(), [false; 3]);
    }
}
