//! Drives an instrument's pages without a window, for the instruments' own tests.

use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use instruments_params::ParamStore;

use crate::i18n::Language;
use crate::meter::Meter;
use crate::palette::Palette;
use crate::size::WidthClass;
use crate::{EditorHost, Frame, InstrumentEditor, Tab};

/// A host that ignores every request.
pub struct SilentHost;

impl EditorHost for SilentHost {
    fn request_flush(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
    fn mark_dirty(&self) {}
}

/// Draws one frame of `width` points: the page of `tab`, and the dock at the bottom.
fn draw(
    ctx: &egui::Context,
    editor: &mut dyn InstrumentEditor,
    params: &ParamStore,
    tab: Tab,
    width: f32,
    events: Vec<Event>,
) -> Vec<egui::epaint::ClippedShape> {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, 400.0));
    let input = RawInput {
        screen_rect: Some(screen),
        events,
        ..Default::default()
    };
    let mut meters = [Meter::default(), Meter::default()];
    let mut output = ctx.run_ui(input, |ui| {
        editor.update();
        let dock = screen.with_min_y(screen.bottom() - editor.dock_height());
        fn frame<'a>(
            meters: &'a mut [Meter; 2],
            params: &'a ParamStore,
            width: f32,
            tab: Tab,
        ) -> Frame<'a> {
            Frame {
                host: &SilentHost,
                palette: Palette::LIGHT,
                class: WidthClass::of(width),
                tab,
                meters,
                params,
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(dock), |ui| {
            editor.dock(ui, frame(&mut meters, params, width, tab));
        });
        let page = screen.with_max_y(dock.top());
        ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| match tab {
            Tab::Play => editor.play(ui, frame(&mut meters, params, width, tab)),
            Tab::Edit => editor.edit(ui, frame(&mut meters, params, width, tab)),
        });
    });
    output.textures_delta.clear();
    output.shapes
}

/// Clicks the topmost text `label` on a page of `width` points and lets a list it opens appear. The
/// caller keeps `ctx` between clicks.
pub fn click(
    ctx: &egui::Context,
    editor: &mut dyn InstrumentEditor,
    params: &ParamStore,
    tab: Tab,
    width: f32,
    label: &str,
) {
    let texts = texts(&draw(ctx, editor, params, tab, width, vec![]));
    let Some((_, rect)) = texts.iter().rfind(|(text, _)| text == label) else {
        panic!("no {label:?} among {texts:?}");
    };
    let pos = rect.center();
    for pressed in [true, false] {
        let button = Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        draw(
            ctx,
            editor,
            params,
            tab,
            width,
            vec![Event::PointerMoved(pos), button],
        );
    }
    draw(ctx, editor, params, tab, width, vec![]);
}

/// The texts drawn on a page of `width` points.
pub fn page_texts(
    ctx: &egui::Context,
    editor: &mut dyn InstrumentEditor,
    params: &ParamStore,
    tab: Tab,
    width: f32,
) -> Vec<(String, Rect)> {
    texts(&draw(ctx, editor, params, tab, width, vec![]))
}

fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, Rect)> {
    fn collect(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(text) => out.push((
                text.galley.text().to_owned(),
                text.galley.rect.translate(text.pos.to_vec2()),
            )),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in shapes {
        collect(&clipped.shape, &mut out);
    }
    out
}

/// Draws both pages at every width class and checks that drawing changes no parameter. Then holds
/// the pointer on the front of the lowest keyboard's middle, calls `pressed`, and lets go.
pub fn exercise(editor: &mut dyn InstrumentEditor, params: &ParamStore, pressed: impl FnOnce()) {
    let ctx = egui::Context::default();
    crate::configure(&ctx);
    crate::i18n::set_language(Language::English);
    let values = || params.cells().iter().map(|c| c.value()).collect::<Vec<_>>();
    let before = values();
    for width in [390.0, 480.0, 720.0, 1200.0] {
        for tab in [Tab::Play, Tab::Edit] {
            for _ in 0..2 {
                draw(&ctx, editor, params, tab, width, vec![]);
            }
        }
    }
    assert_eq!(before, values());
    let pos = Pos2::new(300.0, 400.0 - 18.0);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let events = vec![Event::PointerMoved(pos), button(true)];
    draw(&ctx, editor, params, Tab::Play, 720.0, events);
    draw(&ctx, editor, params, Tab::Play, 720.0, vec![]);
    pressed();
    draw(&ctx, editor, params, Tab::Play, 720.0, vec![button(false)]);
    draw(&ctx, editor, params, Tab::Play, 720.0, vec![]);
}
