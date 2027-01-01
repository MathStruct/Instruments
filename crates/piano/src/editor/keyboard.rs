//! The dock (Spec 003): pedal slots above the A0–C8 keyboard. Since T-046 the keyboard plays
//! in Play and selects in Edit, with a note picker, Audition and three zoom steps.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use crate::model_file::KEYS;
use egui::{Align2, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
// std's Instant::now panics in the browser (T-027); web-time is std's Instant on native.
use web_time::Instant;

use super::view::KeySnapshot;
use instruments_instrument::editor_notes::EditorNotes;

use super::{Palette, texts};
use instruments_gui::texts::describe_scrollbars;
use instruments_gui::{EditorHost, Tab, UiText, describe, pedal_menu, pill};
use instruments_params::midi_map;

const KEY_HEIGHT: f32 = 66.0;
/// The dock's height with its margins: pedals, keys, labels, the row of note controls.
pub(super) const DOCK_HEIGHT: f32 = 146.0;
/// MIDI number of A0, the keyboard's first key.
const LOWEST: u8 = 21;
/// Velocities of the editor's strikes (T-046 D5), MIDI.
const SOFTEST: f32 = 40.0;
const LOUDEST: f32 = 120.0;
/// Audition and the note picker strike at this MIDI velocity.
pub(super) const FIXED_VELOCITY: u8 = 100;
/// How long the note picker's strike is held in Play.
pub(super) const PICKER_HOLD: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pedal {
    Up,
    Down,
    /// Between up and down, in percent of the travel (1–99; T-010 D6).
    Half(u8),
}

impl Pedal {
    fn of_percent(percent: u8) -> Self {
        match percent {
            0 => Self::Up,
            100.. => Self::Down,
            p => Self::Half(p),
        }
    }

    pub(super) fn text(self) -> String {
        match self {
            Self::Up => texts::PEDAL_UP.text().to_owned(),
            Self::Down => texts::PEDAL_DOWN.text().to_owned(),
            Self::Half(p) => texts::PEDAL_HALF.fill(&[("percent", &p.to_string())]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PedalKind {
    Sustain,
    Sostenuto,
    Soft,
}

impl PedalKind {
    fn label(self) -> &'static str {
        match self {
            Self::Sustain => texts::PEDAL_SUSTAIN.text(),
            Self::Sostenuto => texts::PEDAL_SOSTENUTO.text(),
            Self::Soft => texts::PEDAL_SOFT.text(),
        }
    }

    fn input(self) -> midi_map::Pedal {
        match self {
            Self::Sustain => midi_map::Pedal::Sustain,
            Self::Sostenuto => midi_map::Pedal::Sostenuto,
            Self::Soft => midi_map::Pedal::Soft,
        }
    }
}

pub(super) fn pedal_slots(keys: &KeySnapshot) -> [(PedalKind, Pedal); 3] {
    let p = keys.pedals;
    [
        (PedalKind::Sustain, Pedal::of_percent(p.sustain)),
        (
            PedalKind::Sostenuto,
            if p.sostenuto { Pedal::Down } else { Pedal::Up },
        ),
        (PedalKind::Soft, Pedal::of_percent(p.soft)),
    ]
}

fn show_pedals(ui: &mut Ui, keys: &KeySnapshot, palette: Palette, host: &dyn EditorHost) {
    let phone = instruments_gui::size::WidthClass::of(ui.ctx().content_rect().width()).is_phone();
    let slot_width = (ui.available_width() - 2. * 8.) / 3. - 24.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (index, (kind, state)) in pedal_slots(keys).into_iter().enumerate() {
            if index != 0 {
                ui.add_space(8.0);
            }
            let (response, painter) = ui.allocate_painter(vec2(12.0, 14.0), Sense::hover());
            let mark = Rect::from_center_size(response.rect.center(), vec2(12.0, 11.0));
            let stroke = Stroke::new(1.0, palette.ink);
            // the mark fills from the bottom with the travel: empty up, full down
            let fill = match state {
                Pedal::Up => 0.0,
                Pedal::Down => 1.0,
                Pedal::Half(p) => f32::from(p) / 100.0,
            };
            if fill > 0.0 {
                let mut filled = mark;
                filled.set_top(mark.bottom() - fill * mark.height());
                painter.rect_filled(filled, 0, palette.ink);
            }
            painter.rect_stroke(mark, 0, stroke, StrokeKind::Inside);
            if phone {
                let words = ui.allocate_ui_with_layout(
                    vec2(slot_width, 28.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        ui.label(RichText::new(kind.label()).size(12.));
                        ui.label(
                            RichText::new(state.text())
                                .size(12.)
                                .color(palette.secondary),
                        );
                    },
                );
                let slot = response.rect.union(words.response.rect);
                pedal_menu(ui, slot, kind.input(), kind.label(), host);
                continue;
            }
            let name = ui.label(kind.label());
            // The state word sits in a box as wide as the widest word this pedal can show, so
            // a change of state does not move the slots after it.
            let font = FontId::proportional(12.0);
            let width = slot_words(kind != PedalKind::Sostenuto)
                .map(|word| {
                    ui.painter()
                        .layout_no_wrap(word, font.clone(), palette.secondary)
                        .size()
                        .x
                })
                .fold(0.0, f32::max);
            let word = ui.allocate_ui_with_layout(
                vec2(width, 14.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(width);
                    ui.label(
                        RichText::new(state.text())
                            .font(font)
                            .color(palette.secondary),
                    );
                },
            );
            let slot = response.rect.union(name.rect).union(word.response.rect);
            pedal_menu(ui, slot, kind.input(), kind.label(), host);
        }
    });
}

/// Every word a slot can show, for its width: Up, Down and, with travel, the widest *Half n %*
/// (each two-digit form `dd`, since digits may differ in width).
fn slot_words(travel: bool) -> impl Iterator<Item = String> {
    let halves = (0..10)
        .filter(move |_| travel)
        .map(|d| Pedal::Half(d * 11).text());
    [Pedal::Up.text(), Pedal::Down.text()]
        .into_iter()
        .chain(halves)
}

fn show_legend(ui: &mut Ui, palette: Palette, selection: bool) {
    let color = palette.secondary;
    let (icon, painter) = ui.allocate_painter(vec2(9.0, 12.0), Sense::hover());
    painter.rect_filled(
        Rect::from_center_size(icon.rect.center(), vec2(7.0, 7.0)),
        1,
        color,
    );
    ui.label(RichText::new(texts::HELD.text()).size(12.0).color(color));
    ui.add_space(6.0);

    let (icon, painter) = ui.allocate_painter(vec2(9.0, 12.0), Sense::hover());
    painter.circle_filled(icon.rect.center(), 2.5, color);
    ui.label(
        RichText::new(texts::SOUNDING.text())
            .size(12.0)
            .color(color),
    );
    ui.add_space(6.0);

    let (icon, painter) = ui.allocate_painter(vec2(9.0, 12.0), Sense::hover());
    painter.rect_filled(
        Rect::from_center_size(icon.rect.center(), vec2(9.0, 2.0)),
        0,
        color,
    );
    ui.label(
        RichText::new(texts::UNDAMPED.text())
            .size(12.0)
            .color(color),
    );
    if selection {
        ui.add_space(6.0);
        let (icon, painter) = ui.allocate_painter(vec2(9.0, 12.0), Sense::hover());
        painter.rect_stroke(
            Rect::from_center_size(icon.rect.center(), vec2(7.0, 9.0)),
            0,
            Stroke::new(1.5, color),
            StrokeKind::Inside,
        );
        ui.label(
            RichText::new(texts::SELECTED.text())
                .size(12.0)
                .color(color),
        );
    }
}

/// Whether keyboard index `index` (0 = A0) is a black key.
pub(super) fn is_black(index: usize) -> bool {
    matches!((usize::from(LOWEST) + index) % 12, 1 | 3 | 6 | 8 | 10)
}

/// The keyboard's three zoom steps (T-046 D7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Zoom {
    All,
    FourOctaves,
    TwoOctaves,
}

impl Zoom {
    pub(super) const ALL: [Self; 3] = [Self::All, Self::FourOctaves, Self::TwoOctaves];

    /// White keys in view.
    pub(super) fn white_keys(self) -> f32 {
        match self {
            Self::All => 52.0,
            Self::FourOctaves => 28.0,
            Self::TwoOctaves => 14.0,
        }
    }

    fn text(self) -> &'static UiText {
        match self {
            Self::All => &texts::ZOOM_ALL,
            Self::FourOctaves => &texts::ZOOM_FOUR,
            Self::TwoOctaves => &texts::ZOOM_TWO,
        }
    }
}

/// Where the keys are: one function for painting and hit testing (T-046 D4).
#[derive(Clone, Copy, Debug)]
pub(super) struct Geometry {
    pub(super) origin: Pos2,
    pub(super) white_width: f32,
}

impl Geometry {
    /// A keyboard of all 88 keys whose `view_width` shows `zoom`'s white keys.
    pub(super) fn new(origin: Pos2, view_width: f32, zoom: Zoom) -> Self {
        Self {
            origin,
            white_width: view_width / zoom.white_keys(),
        }
    }

    pub(super) fn width(self) -> f32 {
        52.0 * self.white_width
    }

    /// The drawn rectangle of key `index` (0 = A0).
    pub(super) fn rect(self, index: usize) -> Rect {
        let whites = (0..index).filter(|&i| !is_black(i)).count();
        let x = self.origin.x + whites as f32 * self.white_width;
        let (left, width, height) = if is_black(index) {
            (
                x - 0.31 * self.white_width,
                0.62 * self.white_width,
                KEY_HEIGHT * 0.61,
            )
        } else {
            (x, self.white_width - 1.0, KEY_HEIGHT)
        };
        Rect::from_min_size(Pos2::new(left, self.origin.y), vec2(width, height))
    }

    /// The key under `pos` (black keys win where they overlap) and how far down the key it is,
    /// 0 at the back to 1 at the front edge.
    pub(super) fn hit(self, pos: Pos2) -> Option<(usize, f32)> {
        let black = (0..KEYS).filter(|&i| is_black(i));
        let white = (0..KEYS).filter(|&i| !is_black(i));
        black.chain(white).find_map(|index| {
            let rect = self.rect(index);
            // White keys include the 1-point gap to their right neighbour.
            let rect = if is_black(index) {
                rect
            } else {
                Rect::from_min_size(rect.min, vec2(self.white_width, rect.height()))
            };
            rect.contains(pos).then(|| {
                (
                    index,
                    ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
                )
            })
        })
    }
}

/// The MIDI velocity of a strike `depth` down the key (T-046 D5).
pub(super) fn velocity(depth: f32) -> u8 {
    (SOFTEST + (LOUDEST - SOFTEST) * depth.clamp(0.0, 1.0)).round() as u8
}

pub(super) use instruments_params::note_name;

pub(super) fn parse_note(text: &str) -> Option<u8> {
    instruments_params::parse_note(text, crate::params::EDIT_LIMITS.notes())
}

/// Who in the editor holds a key: the pointer on the keyboard, the Audition button, or the
/// note picker's short strike.
#[derive(Clone, Copy)]
pub(super) enum Source {
    Pointer,
    Audition,
    Picker,
}

/// The editor's side of its notes: which source holds which key, written to the shared
/// [`EditorNotes`]; each change asks the host to process (a sleeping plugin wakes up).
pub(super) struct Player {
    notes: Arc<EditorNotes>,
    host: Arc<dyn EditorHost>,
    held: [Option<u8>; 3],
    picker_until: Option<Instant>,
}

impl Player {
    pub(super) fn new(notes: Arc<EditorNotes>, host: Arc<dyn EditorHost>) -> Self {
        Self {
            notes,
            host,
            held: [None; 3],
            picker_until: None,
        }
    }

    /// `source` now holds `key` (MIDI) or nothing. A new key is struck at `velocity`; the old
    /// one is released unless another source holds it.
    pub(super) fn hold(&mut self, source: Source, key: Option<u8>, velocity: u8) {
        let slot = source as usize;
        if self.held[slot] == key {
            return;
        }
        let old = std::mem::replace(&mut self.held[slot], key);
        if let Some(old) = old
            && !self.held.contains(&Some(old))
        {
            let _ = self.notes.release(old);
        }
        if let Some(key) = key {
            self.notes.press(key, velocity);
        }
        self.wake();
    }

    /// The note picker's strike in Play: held for [`PICKER_HOLD`], struck again on each call.
    pub(super) fn strike(&mut self, key: u8, now: Instant) {
        self.hold(Source::Picker, None, FIXED_VELOCITY);
        self.hold(Source::Picker, Some(key), FIXED_VELOCITY);
        self.picker_until = Some(now + PICKER_HOLD);
    }

    /// Ends the picker's strike once its time is up; returns how long until then, if held.
    pub(super) fn tick(&mut self, now: Instant) -> Option<Duration> {
        let until = self.picker_until?;
        if now >= until {
            self.picker_until = None;
            self.hold(Source::Picker, None, FIXED_VELOCITY);
            None
        } else {
            Some(until - now)
        }
    }

    /// Lets go of everything (T-046 D3).
    pub(super) fn release_all(&mut self) {
        self.picker_until = None;
        if self.held != [None; 3] {
            self.held = [None; 3];
            self.notes.release_all();
            self.wake();
        }
    }

    fn holds_audition(&self) -> bool {
        self.held[Source::Audition as usize].is_some()
    }

    fn wake(&self) {
        self.host.request_process();
    }
}

/// The dock's state in an open editor.
pub(super) struct Dock {
    pub(super) player: Player,
    /// The selected note (MIDI), shared by the instance (T-046 D6).
    pub(super) selected: Arc<AtomicU8>,
    pub(super) zoom: Zoom,
    /// Scroll the keyboard to the selected note in the next frame.
    follow: bool,
    picker: String,
    pub(super) popup: Option<(u8, Rect)>,
    open_selected_settings: bool,
    last_tab: Option<Tab>,
    picker_invalid: bool,
    /// Where the keys were drawn in the last frame (for tests).
    pub(super) geometry: Option<Geometry>,
    /// Latched on `TouchPhase::Cancel` (eframe web emits `Cancel` without releasing the primary
    /// pointer) until the pointer drops or a fresh touch/press begins.
    pointer_cancelled: bool,
}

impl Dock {
    pub(super) fn new(player: Player, selected: Arc<AtomicU8>) -> Self {
        let picker = note_name(selected.load(Ordering::Relaxed));
        Self {
            player,
            selected,
            zoom: Zoom::All,
            follow: true,
            picker,
            picker_invalid: false,
            popup: None,
            open_selected_settings: false,
            last_tab: None,
            geometry: None,
            pointer_cancelled: false,
        }
    }

    pub(super) fn selected(&self) -> u8 {
        self.selected.load(Ordering::Relaxed)
    }

    /// Changes the zoom step; the view then centres the selected note.
    pub(super) fn set_zoom(&mut self, zoom: Zoom) {
        if self.zoom != zoom {
            self.zoom = zoom;
            self.follow = true;
        }
    }

    /// Selects `note` from elsewhere in the editor (the inspector's note list, T-047); a zoomed
    /// keyboard scrolls to it.
    pub(super) fn choose(&mut self, note: u8) {
        self.select(note);
        self.follow = true;
    }

    fn select(&mut self, note: u8) {
        self.selected.store(note, Ordering::Relaxed);
        self.picker = note_name(note);
        self.picker_invalid = false;
    }

    /// Draws the dock: pedals, keyboard, labels, legend and the note controls.
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        keys: &KeySnapshot,
        palette: Palette,
        tab: Tab,
        narrow: bool,
        host: &dyn EditorHost,
    ) {
        if self.last_tab.replace(tab).is_some_and(|last| last != tab) {
            self.popup = None;
            self.open_selected_settings = false;
        }
        let open_selected = std::mem::take(&mut self.open_selected_settings);
        // Without the window's focus the pointer plays nothing (T-046 D3).
        let focused = ui.input(|input| input.focused);
        let now = Instant::now();
        if let Some(left) = self.player.tick(now) {
            ui.ctx().request_repaint_after(left);
        }
        show_pedals(ui, keys, palette, host);
        let zoom = self.zoom;
        let follow = std::mem::take(&mut self.follow);
        let selected = self.selected();
        // The window's width less the dock's margins: the panel's own width follows its content
        // of the last frame.
        let view_width = ui.ctx().content_rect().width() - 32.0;
        // A strip of fixed height: the bottom panel sizes itself from its content, so a scroll
        // area that shrinks to the panel's last height would never let it grow.
        let strip = vec2(view_width, KEY_HEIGHT + 4.0 + 12.0);
        ui.allocate_ui_with_layout(strip, egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_size(strip);
            let mut scroll = egui::ScrollArea::horizontal().id_salt("keyboard");
            if open_selected {
                // Set the offset before drawing so the popup uses the visible key's rect.
                let geometry = Geometry::new(Pos2::ZERO, view_width, zoom);
                let key = geometry.rect(usize::from(selected - LOWEST));
                let offset = (key.center().x - view_width / 2.0)
                    .clamp(0.0, (geometry.width() - view_width).max(0.0));
                scroll = scroll.horizontal_scroll_offset(offset);
            }
            let area = scroll.show(ui, |ui| {
                let origin = ui.cursor().min;
                let geometry = Geometry::new(origin, view_width, zoom);
                self.geometry = Some(geometry);
                let (response, painter) = ui
                    .allocate_painter(vec2(geometry.width(), KEY_HEIGHT), Sense::click_and_drag());
                let text = match tab {
                    Tab::Play => &texts::KEYBOARD_PLAY,
                    Tab::Edit => &texts::KEYBOARD_EDIT,
                };
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Slider, true, text.short())
                });
                let response = describe(response, text);
                let pointer = ui.input(|input| input.pointer.interact_pos());
                let hit = pointer.and_then(|pos| geometry.hit(pos));
                let primary_click = response.clicked_by(egui::PointerButton::Primary);
                if primary_click {
                    response.request_focus();
                }
                if open_selected {
                    self.popup = Some((selected, geometry.rect(usize::from(selected - LOWEST))));
                }
                if response.secondary_clicked()
                    && let Some((index, _)) = hit
                {
                    self.popup = Some((LOWEST + index as u8, geometry.rect(index)));
                }
                if let Some((note, rect)) = &mut self.popup {
                    *rect = geometry.rect(usize::from(*note - LOWEST));
                }
                self.open_selected_settings = settings_shortcut(&response, ui, true);
                let (touch_cancelled, touch_or_press_started, primary_down) = ui.input(|input| {
                    let mut cancelled = false;
                    let mut started = false;
                    for event in &input.events {
                        match event {
                            egui::Event::Touch {
                                phase: egui::TouchPhase::Cancel,
                                ..
                            } => cancelled = true,
                            egui::Event::Touch {
                                phase: egui::TouchPhase::Start,
                                ..
                            }
                            | egui::Event::PointerButton {
                                button: egui::PointerButton::Primary,
                                pressed: true,
                                ..
                            } => started = true,
                            _ => {}
                        }
                    }
                    (cancelled, started, input.pointer.primary_down())
                });
                if touch_cancelled {
                    self.pointer_cancelled = true;
                } else if touch_or_press_started || !primary_down {
                    self.pointer_cancelled = false;
                }
                match tab {
                    Tab::Play => {
                        let down = focused
                            && !self.pointer_cancelled
                            && response.is_pointer_button_down_on()
                            && primary_down;
                        let key = hit
                            .filter(|_| down)
                            .map(|(index, depth)| (LOWEST + index as u8, velocity(depth)));
                        self.player.hold(
                            Source::Pointer,
                            key.map(|(note, _)| note),
                            key.map_or(FIXED_VELOCITY, |(_, velocity)| velocity),
                        );
                    }
                    Tab::Edit => {
                        self.player.hold(Source::Pointer, None, FIXED_VELOCITY);
                        if primary_click && let Some((index, _)) = hit {
                            self.select(LOWEST + index as u8);
                        }
                    }
                }
                let outline = (tab == Tab::Edit).then(|| usize::from(self.selected() - LOWEST));
                paint_keys(&painter, geometry, keys, palette, outline);
                let (labels, painter) =
                    ui.allocate_painter(vec2(geometry.width(), 12.0), Sense::hover());
                paint_labels(&painter, geometry, labels.rect.center().y, palette);
                if follow && !open_selected {
                    let rect = geometry.rect(usize::from(selected - LOWEST));
                    ui.scroll_to_rect(rect, Some(egui::Align::Center));
                }
            });
            describe_scrollbars(ui, &area);
        });
        // A wide pedal row can expand the panel's max rect. Anchor these controls to the
        // viewport width so their right edge stays inside the dock.
        ui.allocate_ui_with_layout(
            vec2(view_width, ui.spacing().interact_size.y),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                if !narrow {
                    show_legend(ui, palette, tab == Tab::Edit);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if tab == Tab::Edit {
                        let audition = describe(
                            pill(
                                ui,
                                texts::AUDITION.short(),
                                self.player.holds_audition(),
                                palette,
                            ),
                            &texts::AUDITION,
                        );
                        let held = focused
                            && (audition.is_pointer_button_down_on()
                                && ui.input(|input| input.pointer.primary_down())
                                || audition.has_focus()
                                    && ui.input(|input| {
                                        input.key_down(egui::Key::Space)
                                            || input.key_down(egui::Key::Enter)
                                    }));
                        self.player.hold(
                            Source::Audition,
                            held.then_some(self.selected()),
                            FIXED_VELOCITY,
                        );
                    } else {
                        self.player.hold(Source::Audition, None, FIXED_VELOCITY);
                    }
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.picker)
                            .id_salt("note_picker")
                            .desired_width(44.0)
                            .hint_text("C4"),
                    );
                    let field = describe(
                        field,
                        if self.picker_invalid {
                            &texts::INVALID_NOTE
                        } else {
                            &texts::NOTE_PICKER
                        },
                    );
                    self.open_selected_settings |= settings_shortcut(&field, ui, false);
                    if field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                        match parse_note(&self.picker) {
                            Some(note) => {
                                self.select(note);
                                self.follow = true;
                                if tab == Tab::Play {
                                    self.player.strike(note, now);
                                    ui.ctx().request_repaint_after(PICKER_HOLD);
                                }
                            }
                            None => self.picker_invalid = true,
                        }
                    }
                    let label = if self.picker_invalid {
                        texts::INVALID_NOTE.short()
                    } else {
                        texts::NOTE_PICKER.short()
                    };
                    ui.label(RichText::new(label).size(12.0).color(palette.secondary));
                    ui.add_space(6.0);
                    for zoom in Zoom::ALL.into_iter().rev() {
                        if small_pill(ui, zoom.text(), self.zoom == zoom, palette).clicked() {
                            self.set_zoom(zoom);
                        }
                    }
                });
            },
        );
        if self.open_selected_settings {
            ui.ctx().request_repaint();
        }
    }
}

/// The keys that open the selected note's settings from a focused widget (T-090 D3): the Menu
/// key and Shift+F10, and Enter on the keyboard itself (`with_enter`). egui-baseview 0.9 drops
/// Menu and F10 before they reach egui, so in the plugin only Enter works for now.
fn settings_shortcut(response: &egui::Response, ui: &Ui, with_enter: bool) -> bool {
    response.has_focus()
        && ui.input(|input| {
            input.focused
                && input.events.iter().any(|event| match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } => {
                        *key == egui::Key::Menu
                            || *key == egui::Key::F10 && *modifiers == egui::Modifiers::SHIFT
                            || with_enter && *key == egui::Key::Enter && modifiers.is_none()
                    }
                    _ => false,
                })
        })
}

fn small_pill(ui: &mut Ui, label: &UiText, selected: bool, palette: Palette) -> egui::Response {
    let (fill, text, stroke) = if selected {
        (palette.ink, palette.surface, palette.ink)
    } else {
        (egui::Color32::TRANSPARENT, palette.ink, palette.strong)
    };
    describe(
        ui.add(
            egui::Button::new(RichText::new(label.short()).size(12.0).color(text))
                .fill(fill)
                .stroke(Stroke::new(1.0, stroke))
                .corner_radius(instruments_gui::palette::PILL)
                .min_size(vec2(36.0, 20.0)),
        ),
        label,
    )
}

fn paint_keys(
    painter: &egui::Painter,
    geometry: Geometry,
    keys: &KeySnapshot,
    palette: Palette,
    selected: Option<usize>,
) {
    let white = Palette::LIGHT.raised;
    let black_ink = Palette::LIGHT.ink;
    // Black keys overlap their two neighbours.
    for draw_black in [false, true] {
        for index in (0..KEYS).filter(|&index| is_black(index) == draw_black) {
            let black = draw_black;
            let rect = geometry.rect(index);
            let held = keys.held.contains(index);
            let mark_ink = if black {
                painter.rect_filled(rect, 1, black_ink);
                if held {
                    painter.rect_filled(rect.shrink(1.25), 0, white);
                    black_ink
                } else {
                    white
                }
            } else {
                let fill = if held { palette.secondary } else { white };
                painter.rect_filled(rect, 1, fill);
                painter.rect_stroke(
                    rect,
                    1,
                    Stroke::new(1.0, Palette::LIGHT.strong),
                    StrokeKind::Inside,
                );
                if held && !palette.dark {
                    white
                } else {
                    black_ink
                }
            };
            if keys.undamped.contains(index) {
                let center = rect.center_bottom() - vec2(0.0, 3.5);
                painter.rect_filled(
                    Rect::from_center_size(center, vec2(rect.width() - 4.0, 1.5)),
                    0,
                    mark_ink,
                );
            }
            if keys.sounding.contains(index) {
                let center = rect.center_bottom() - vec2(0.0, 10.0);
                painter.circle_filled(center, 2.1, mark_ink);
            }
        }
    }
    // The selection (Edit): an ink frame around the key with a white line inside it, so it
    // reads on white and black keys in both themes.
    if let Some(index) = selected {
        let rect = geometry.rect(index);
        painter.rect_stroke(rect, 1, Stroke::new(2.0, black_ink), StrokeKind::Outside);
        painter.rect_stroke(
            rect.shrink(0.5),
            1,
            Stroke::new(1.5, white),
            StrokeKind::Inside,
        );
        painter.rect_stroke(
            rect.shrink(2.0),
            1,
            Stroke::new(1.0, black_ink),
            StrokeKind::Inside,
        );
    }
}

/// Octave names under the keys: every C where an octave is wide enough, else every other; A0
/// where it does not crowd C1. Labels at the ends stay inside the keyboard.
fn paint_labels(painter: &egui::Painter, geometry: Geometry, y: f32, palette: Palette) {
    let octave_width = 7.0 * geometry.white_width;
    let every = if octave_width >= 26.0 { 1 } else { 2 };
    let (left, right) = (
        geometry.origin.x + 8.0,
        geometry.origin.x + geometry.width() - 8.0,
    );
    let mut whites = 0;
    for index in 0..KEYS {
        if is_black(index) {
            continue;
        }
        let note = LOWEST + index as u8;
        let octave = i32::from(note / 12) - 1;
        let a0 = index == 0 && every == 1 && 2.0 * geometry.white_width >= 22.0;
        if a0 || (note.is_multiple_of(12) && octave % every == 0) {
            let x = geometry.origin.x + (whites as f32 + 0.5) * geometry.white_width;
            painter.text(
                Pos2::new(x.clamp(left, right), y),
                Align2::CENTER_CENTER,
                note_name(note),
                FontId::monospace(10.0),
                palette.secondary,
            );
        }
        whites += 1;
    }
}
