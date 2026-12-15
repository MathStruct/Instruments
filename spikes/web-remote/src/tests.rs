//! Native tests for the spike's target-independent app (T-027): rendering at phone, tablet
//! and desktop sizes, the local parameters, the keyboard feedback, and the view toggles.

use super::*;
use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use instruments_gui::Tab;
use instruments_gui::meter::Meter;
use instruments_params::Theme;
use instruments_piano::model_file::FIRST_MIDI;
use instruments_piano::params;

/// A phone portrait, a tablet portrait and a desktop window, in logical points.
const SIZES: [[f32; 2]; 3] = [[390.0, 844.0], [768.0, 1024.0], [1280.0, 800.0]];

/// Draws `app` in the harness: one frame at a logical size, with a clock between frames.
fn draw(app: &mut WebSpikeApp, ctx: &Context, screen: Rect, time: f64, events: Vec<Event>) {
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ui| app.draw(ui),
    );
    output.textures_delta.clear();
}

/// The context with the editor's fonts and styles, as the entry points install them.
fn context() -> Context {
    let ctx = Context::default();
    instruments_gui::configure(&ctx);
    ctx
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn enter() -> Event {
    Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Every view draws at every size, and the phone's header stays inside the viewport.
#[test]
fn renders_play_edit_and_details_at_phone_tablet_and_desktop_sizes() {
    for [width, height] in SIZES {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
        let ctx = context();
        let mut app = WebSpikeApp::new();
        let mut time = 0.0;
        // egui sizes panels from the previous frame: two frames per view.
        for view in [Tab::Play, Tab::Edit, Tab::Play] {
            app.select_tab(view);
            for _ in 0..2 {
                time += 0.05;
                draw(&mut app, &ctx, screen, time, vec![]);
                assert!(!app.held.iter().any(|held| *held));
            }
        }
        app.toggle_details();
        for _ in 0..2 {
            time += 0.05;
            draw(&mut app, &ctx, screen, time, vec![]);
        }
        app.toggle_theme();
        time += 0.05;
        draw(&mut app, &ctx, screen, time, vec![]);
        assert!(app.theme == Theme::Dark);
        // Nothing the user can touch reaches outside the viewport, so no header button is
        // clipped at a phone's width.
        for rect in ctx.interactive_rects_last_pass() {
            assert!(
                screen.contains_rect(rect),
                "an interactive rect {rect:?} leaves the {width} × {height} viewport"
            );
        }
    }
}

/// Typing into a Play-tab parameter field updates the local `SharedParams`.
#[test]
fn editing_a_parameter_value_updates_the_shared_parameters() {
    // The plugin's editor-test size: the A4 field is the first 80-point field on Play.
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(720.0, 400.0));
    let ctx = context();
    let mut app = WebSpikeApp::new();
    let shared = Arc::clone(&app.params);
    let a4 = shared.store.cell(params::param_index(3).unwrap()).unwrap();
    let mut time = 0.0;
    let mut frame = |app: &mut WebSpikeApp, events: Vec<Event>| {
        time += 0.05;
        draw(app, &ctx, screen, time, events);
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    let mut fields = ctx.interactive_rects_last_pass();
    fields.retain(|rect| (rect.width() - 80.0).abs() < 0.5);
    fields.sort_by(|a, b| {
        a.left()
            .total_cmp(&b.left())
            .then(a.top().total_cmp(&b.top()))
    });
    assert!(!fields.is_empty(), "the Play tab shows value fields");
    let field = fields[0].center();
    frame(
        &mut app,
        vec![Event::PointerMoved(field), button(field, true)],
    );
    frame(&mut app, vec![button(field, false)]);
    frame(&mut app, vec![Event::Text("452.25 Hz".into())]);
    frame(&mut app, vec![enter()]);
    assert_eq!(a4.value(), 452.25);
}

/// A key pressed through `EditorNotes` lights up on the next frame and clears on release,
/// with a meter pulse while it sounds.
#[test]
fn pressing_a_key_lights_it_and_releasing_clears_it_next_frame() {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0));
    let ctx = context();
    let mut app = WebSpikeApp::new();
    let mut time = 0.0;
    let mut frame = |app: &mut WebSpikeApp, events: Vec<Event>| {
        time += 0.05;
        draw(app, &ctx, screen, time, events);
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);

    app.notes.press(60, 100);
    frame(&mut app, vec![]);
    let index = usize::from(60 - FIRST_MIDI);
    assert!(app.held[index], "the strike reaches the keyboard");
    assert!(
        app.meters.each_ref().map(Meter::is_active) == [true, true],
        "the strike pulses the meters"
    );

    app.notes.release(60);
    frame(&mut app, vec![]);
    assert!(!app.held[index], "the release clears the key");
    // The meters hold the strike's peak for their hold time; the key clears at once.
    assert!(app.strike.is_some());
}

/// Tabs, Details and the theme toggle without breaking the view.
#[test]
fn switching_tabs_theme_and_details_toggles_cleanly() {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(390.0, 844.0));
    let ctx = context();
    let mut app = WebSpikeApp::new();
    let mut time = 0.0;
    let mut frame = |app: &mut WebSpikeApp, events: Vec<Event>| {
        time += 0.05;
        draw(app, &ctx, screen, time, events);
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);

    app.select_tab(Tab::Edit);
    frame(&mut app, vec![]);
    assert_eq!(app.view(), (Tab::Edit, false));

    app.toggle_details();
    frame(&mut app, vec![]);
    assert_eq!(app.view(), (Tab::Edit, true));

    app.toggle_theme();
    frame(&mut app, vec![]);
    assert_eq!(app.theme, Theme::Dark);

    // Selecting a tab closes Details; the theme stays.
    app.select_tab(Tab::Play);
    frame(&mut app, vec![]);
    assert_eq!(app.view(), (Tab::Play, false));
    assert_eq!(app.theme, Theme::Dark);

    app.toggle_details();
    app.toggle_details();
    frame(&mut app, vec![]);
    assert_eq!(app.view(), (Tab::Play, false));

    app.toggle_theme();
    frame(&mut app, vec![]);
    assert_eq!(app.theme, Theme::Light);
}

/// The strike pulse decays to silence, so the meters rest again after playing.
#[test]
fn the_meter_pulse_decays_to_silence() {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(390.0, 844.0));
    let ctx = context();
    let mut app = WebSpikeApp::new();
    app.notes.press(48, 64);
    let mut time = 0.0;
    // A second of frames: the pulse's half-life is 60 ms, so it decays well inside it.
    while time < 1.0 {
        time += 0.05;
        draw(&mut app, &ctx, screen, time, vec![]);
    }
    assert!(app.strike.is_none(), "the pulse has decayed");
}

/// A two-finger pinch changes egui's zoom factor (Codex review #1).
#[test]
fn pinch_zoom_scales_the_editor_zoom_factor() {
    use egui::{TouchDeviceId, TouchId, TouchPhase};

    let screen = Rect::from_min_size(Pos2::ZERO, vec2(390.0, 844.0));
    let ctx = context();
    let mut app = WebSpikeApp::new();
    let device = TouchDeviceId(1);
    let touch = |id, phase, x, y| Event::Touch {
        device_id: device,
        id: TouchId(id),
        phase,
        pos: Pos2::new(x, y),
        force: None,
    };

    draw(&mut app, &ctx, screen, 0.05, vec![]);
    let initial = ctx.zoom_factor();
    // Finger 1 sets the pointer position, then finger 2 starts the multi-touch gesture.
    draw(
        &mut app,
        &ctx,
        screen,
        0.08,
        vec![
            Event::PointerMoved(Pos2::new(150.0, 300.0)),
            touch(1, TouchPhase::Start, 150.0, 300.0),
        ],
    );
    draw(
        &mut app,
        &ctx,
        screen,
        0.12,
        vec![touch(2, TouchPhase::Start, 240.0, 300.0)],
    );
    draw(
        &mut app,
        &ctx,
        screen,
        0.16,
        vec![
            touch(1, TouchPhase::Move, 110.0, 300.0),
            touch(2, TouchPhase::Move, 280.0, 300.0),
        ],
    );
    draw(&mut app, &ctx, screen, 0.20, vec![]);
    assert!(
        ctx.zoom_factor() > initial + 0.1,
        "pinch-out should increase zoom factor (was {initial}, now {})",
        ctx.zoom_factor()
    );
}

/// eframe's `touchcancel` emits `TouchPhase::Cancel` without releasing the primary pointer;
/// a key pressed on the keyboard must still release and stay released on subsequent frames
/// (Codex review #2).
#[test]
fn touch_cancel_releases_a_held_keyboard_key_and_keeps_it_released() {
    use egui::{TouchDeviceId, TouchId, TouchPhase};

    let screen = Rect::from_min_size(Pos2::ZERO, vec2(390.0, 844.0));
    let ctx = context();
    let mut app = WebSpikeApp::new();
    let device = TouchDeviceId(1);
    let mut time = 0.0;
    let mut frame = |app: &mut WebSpikeApp, events: Vec<Event>| {
        time += 0.05;
        draw(app, &ctx, screen, time, events);
    };
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);

    // Press in the middle of the keyboard strip inside the bottom dock.
    let key_pos = Pos2::new(screen.center().x, screen.bottom() - 80.0);
    frame(
        &mut app,
        vec![
            Event::PointerMoved(key_pos),
            button(key_pos, true),
            Event::Touch {
                device_id: device,
                id: TouchId(1),
                phase: TouchPhase::Start,
                pos: key_pos,
                force: None,
            },
        ],
    );
    frame(&mut app, vec![]);
    assert!(
        app.held.iter().any(|held| *held),
        "touching the keyboard strip should hold a key"
    );

    // Cancel the touch without a matching PointerButton { pressed: false }, matching eframe 0.37.
    frame(
        &mut app,
        vec![Event::Touch {
            device_id: device,
            id: TouchId(1),
            phase: TouchPhase::Cancel,
            pos: key_pos,
            force: None,
        }],
    );
    // Drain happens at the start of the next frame, and the key must stay released after that.
    frame(&mut app, vec![]);
    assert!(
        !app.held.iter().any(|held| *held),
        "TouchPhase::Cancel must release the held key"
    );
    frame(&mut app, vec![]);
    assert!(
        !app.held.iter().any(|held| *held),
        "the key must stay released on subsequent frames even while primary_down remains stuck"
    );
}
