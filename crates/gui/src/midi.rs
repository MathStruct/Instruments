use egui::{Context, Id, Popup, PopupCloseBehavior, Response, Ui};
use instruments_params::{
    ParamDesc,
    midi_map::{Mapping, Pedal, Source, SwitchMode},
};

use crate::{EditorHost, texts};

pub trait MidiMapping: Send + Sync {
    fn mapping(&self, id: u32) -> Option<Mapping>;
    fn set(&self, id: u32, mapping: Option<Mapping>);
    fn learn(&self, id: u32);
    fn learning(&self) -> Option<u32>;
    fn cancel_learn(&self);
    fn poll_learn(&self) -> Option<(Source, u8)>;
    fn project_override(&self) -> bool;
    fn set_project_override(&self, enabled: bool);
}

crate::ui_strings! { "gui";
    LEARN, "midi_learn", "Learn MIDI";
    WAIT, "midi_wait", "Move a controller…";
    FORGET, "midi_forget", "Forget";
    INVERT, "midi_invert", "Invert";
    RANGE, "midi_range", "Range";
    LOW, "midi_low", "Minimum";
    HIGH, "midi_high", "Maximum";
    CHANNEL, "midi_channel", "Channel";
    ANY_CHANNEL, "midi_any_channel", "Any channel";
    CHANNEL_NUMBER, "midi_channel_number", "Channel {n}";
    LEARNT_CHANNEL, "midi_learnt_channel", "Learnt: {n}";
    CC, "midi_cc", "CC {n}";
    BEND, "midi_bend", "Pitch bend";
    PRESSURE, "midi_pressure", "Channel pressure";
    SOURCE, "midi_source", "{source}, {channel}";
    MAPPED, "midi_mapped", "MIDI: {source}";
    HOLD, "midi_momentary", "Momentary";
    TOGGLE, "midi_toggle", "Toggle";
    PICK_UP, "midi_pick_up", "Pick-up";
    PROJECT, "midi_project", "This project's own map";
    SUSTAIN, "midi_sustain", "sustain pedal";
    SOSTENUTO, "midi_sostenuto", "sostenuto pedal";
    SOFT, "midi_soft", "soft pedal";
    CONFIRM, "midi_confirm", "{cc} is the {pedal}. Also use it for {control}?";
    USE_PEDAL, "midi_use_pedal", "Use pedal";
    CANCEL, "midi_cancel", "Cancel";
    PEDAL_NORMAL, "midi_pedal_normal", "MIDI: CC {n}. Right-click to invert the pedal.";
    PEDAL_INVERTED, "midi_pedal_inverted", "MIDI: CC {n}, inverted. Right-click to change.";
}

#[derive(Clone, Copy)]
struct LearnMenu {
    popup: Id,
    seen: u64,
    pedal: Option<(Source, u8)>,
}

fn learn_menu_id() -> Id {
    Id::unique("midi_learn_menu")
}

pub fn cancel_midi_menu(ctx: &Context, host: &dyn EditorHost) {
    if let Some(menu) = ctx.data_mut(|data| {
        let menu = data.get_temp::<LearnMenu>(learn_menu_id());
        data.remove::<LearnMenu>(learn_menu_id());
        menu
    }) {
        Popup::close_id(ctx, menu.popup);
    }
    if let Some(midi) = host.midi() {
        midi.cancel_learn();
    }
}

/// Called after drawing a frame so changing tabs also closes an absent control's menu.
pub fn finish_midi_frame(ctx: &Context, host: &dyn EditorHost) {
    let menu = ctx.data(|data| data.get_temp::<LearnMenu>(learn_menu_id()));
    if let Some(menu) = menu
        && (menu.seen != ctx.cumulative_pass_nr() || !Popup::is_id_open(ctx, menu.popup))
    {
        cancel_midi_menu(ctx, host);
    }
}

pub(super) fn detail(midi: &dyn MidiMapping, id: u32, mapping: Option<Mapping>) -> Option<String> {
    if midi.learning() == Some(id) {
        Some(WAIT.text().into())
    } else {
        mapping.map(|mapping| MAPPED.fill(&[("source", &source_text(mapping))]))
    }
}

fn source_text(mapping: Mapping) -> String {
    let source = match mapping.source {
        Source::Cc(number) => CC.fill(&[("n", &number.to_string())]),
        Source::PitchBend => BEND.text().into(),
        Source::ChannelPressure => PRESSURE.text().into(),
    };
    let channel = mapping.channel.map_or_else(
        || ANY_CHANNEL.text().into(),
        |channel| CHANNEL_NUMBER.fill(&[("n", &(channel + 1).to_string())]),
    );
    SOURCE.fill(&[("source", &source), ("channel", &channel)])
}

pub(super) fn menu(
    row: &Response,
    desc: &ParamDesc,
    midi: &dyn MidiMapping,
    mapping: Option<Mapping>,
) {
    let popup = Popup::default_response_id(row);
    let ctx = &row.ctx;
    Popup::menu(row)
        .open_memory(if row.container_secondary_clicked() {
            Some(egui::SetOpenCommand::Bool(true))
        } else if row.container_clicked() {
            Some(egui::SetOpenCommand::Bool(false))
        } else {
            None
        })
        .at_pointer_fixed()
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let session_id = learn_menu_id();
            let pass = ctx.cumulative_pass_nr();
            let mut session = ctx
                .data(|data| data.get_temp::<LearnMenu>(session_id))
                .filter(|session| session.popup == popup);
            if let Some(session) = &mut session {
                session.seen = pass;
                if midi.learning() == Some(desc.id)
                    && let Some((source, channel)) = midi.poll_learn()
                {
                    if pedal_name(source).is_some() {
                        session.pedal = Some((source, channel));
                    } else {
                        midi.set(desc.id, Some(Mapping::new(source, channel)));
                        ui.close();
                        return;
                    }
                }
                ctx.data_mut(|data| data.insert_temp(session_id, *session));
            }
            if let Some((source, channel)) = session.and_then(|session| session.pedal) {
                confirm_pedal(ui, midi, desc, source, channel);
                return;
            }
            let learning = midi.learning() == Some(desc.id);
            if ui.button(LEARN.text()).clicked() {
                if learning {
                    midi.cancel_learn();
                    ui.close();
                } else {
                    midi.learn(desc.id);
                    ctx.data_mut(|data| {
                        data.insert_temp(
                            session_id,
                            LearnMenu {
                                popup,
                                seen: pass,
                                pedal: None,
                            },
                        )
                    });
                }
            }
            if learning {
                ui.label(WAIT.text());
            }
            if let Some(mapping) = mapping {
                edit_mapping(ui, midi, desc, mapping);
            }
            ui.separator();
            let mut project = midi.project_override();
            if ui.checkbox(&mut project, PROJECT.text()).changed() {
                midi.set_project_override(project);
            }
        });
}

/// The context menu of a pedal slot: *Invert*, for a pedal with the wrong polarity (T-143).
/// `slot` covers the drawn slot, `label` names it.
pub fn pedal_menu(ui: &Ui, slot: egui::Rect, pedal: Pedal, label: &str, host: &dyn EditorHost) {
    let Some(inverted) = host.inverted_pedals() else {
        return;
    };
    let mut inverted = inverted[pedal as usize];
    let response = ui.interact(
        slot,
        ui.scope_id().with(("pedal", pedal.cc())),
        egui::Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let text = if inverted {
        PEDAL_INVERTED
    } else {
        PEDAL_NORMAL
    };
    let response = response.on_hover_text(text.fill(&[("n", &pedal.cc().to_string())]));
    Popup::context_menu(&response).show(|ui| {
        if ui.checkbox(&mut inverted, INVERT.text()).changed() {
            host.set_pedal_inverted(pedal, inverted);
            ui.close();
        }
    });
}

fn pedal_name(source: Source) -> Option<&'static str> {
    match source {
        Source::Cc(64) => Some(SUSTAIN.text()),
        Source::Cc(66) => Some(SOSTENUTO.text()),
        Source::Cc(67) => Some(SOFT.text()),
        _ => None,
    }
}

fn confirm_pedal(
    ui: &mut Ui,
    midi: &dyn MidiMapping,
    desc: &ParamDesc,
    source: Source,
    channel: u8,
) {
    let Source::Cc(number) = source else { return };
    ui.set_max_width(235.0);
    ui.label(CONFIRM.fill(&[
        ("cc", &CC.fill(&[("n", &number.to_string())])),
        ("pedal", pedal_name(source).unwrap()),
        ("control", texts::param_short("param", desc)),
    ]));
    ui.horizontal(|ui| {
        if ui.button(USE_PEDAL.text()).clicked() {
            midi.set(desc.id, Some(Mapping::new(source, channel)));
            ui.close();
        }
        if ui.button(CANCEL.text()).clicked() {
            ui.close();
        }
    });
}

fn edit_mapping(ui: &mut Ui, midi: &dyn MidiMapping, desc: &ParamDesc, original: Mapping) {
    ui.label(source_text(original));
    if ui.button(FORGET.text()).clicked() {
        midi.set(desc.id, None);
        midi.cancel_learn();
        ui.close();
        return;
    }
    let mut mapping = original;
    ui.checkbox(&mut mapping.invert, INVERT.text());
    let switch = desc.labels.len() == 2;
    if !switch {
        ui.horizontal(|ui| {
            ui.label(RANGE.text());
            let (lo, hi) = mapping.range;
            let (mut low, mut high) = (100.0 * f64::from(lo), 100.0 * f64::from(hi));
            let low_changed = ui
                .add(
                    egui::DragValue::new(&mut low)
                        .range(0.0..=(high - 0.1).max(0.0))
                        .clamp_existing_to_range(false)
                        .speed(0.1)
                        .max_decimals(1)
                        .suffix("%"),
                )
                .accessible_name(LOW.text())
                .changed();
            let high_changed = ui
                .add(
                    egui::DragValue::new(&mut high)
                        .range((low + 0.1).min(100.0)..=100.0)
                        .clamp_existing_to_range(false)
                        .speed(0.1)
                        .max_decimals(1)
                        .suffix("%"),
                )
                .accessible_name(HIGH.text())
                .changed();
            if low_changed || high_changed {
                let edited = ((low / 100.0) as f32, (high / 100.0) as f32);
                if edited.0 < edited.1 {
                    mapping.range = edited;
                }
            }
        });
    }
    let channel_id = Id::unique(("midi_learnt_channel", desc.id));
    if let Some(channel) = mapping.channel {
        ui.ctx()
            .data_mut(|data| data.insert_temp(channel_id, (mapping.source, channel)));
    }
    let learnt = ui
        .ctx()
        .data(|data| data.get_temp::<(Source, u8)>(channel_id))
        .filter(|(source, _)| *source == mapping.source)
        .map(|(_, channel)| channel);
    ui.menu_button(CHANNEL.text(), |ui| {
        if ui
            .selectable_value(&mut mapping.channel, None, ANY_CHANNEL.text())
            .clicked()
        {
            ui.close();
        }
        if let Some(channel) = learnt {
            if ui
                .selectable_value(
                    &mut mapping.channel,
                    Some(channel),
                    LEARNT_CHANNEL.fill(&[("n", &(channel + 1).to_string())]),
                )
                .clicked()
            {
                ui.close();
            }
        } else {
            // A saved any-channel mapping carries no original channel.
            for channel in 0..16 {
                if ui
                    .selectable_value(
                        &mut mapping.channel,
                        Some(channel),
                        CHANNEL_NUMBER.fill(&[("n", &(channel + 1).to_string())]),
                    )
                    .clicked()
                {
                    ui.close();
                }
            }
        }
    });
    if switch {
        ui.radio_value(&mut mapping.mode, SwitchMode::Toggle, TOGGLE.text());
        ui.radio_value(&mut mapping.mode, SwitchMode::Momentary, HOLD.text());
    }
    if !switch || mapping.mode == SwitchMode::Momentary {
        ui.checkbox(&mut mapping.pick_up, PICK_UP.text());
    }
    if mapping != original {
        midi.set(desc.id, Some(mapping));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use instruments_params::{Class, Scale};

    struct ReadOnlyMapping;

    impl MidiMapping for ReadOnlyMapping {
        fn mapping(&self, _: u32) -> Option<Mapping> {
            None
        }
        fn set(&self, _: u32, _: Option<Mapping>) {
            panic!("unexpected mapping edit");
        }
        fn learn(&self, _: u32) {}
        fn learning(&self) -> Option<u32> {
            None
        }
        fn cancel_learn(&self) {}
        fn poll_learn(&self) -> Option<(Source, u8)> {
            None
        }
        fn project_override(&self) -> bool {
            false
        }
        fn set_project_override(&self, _: bool) {}
    }

    fn shows_label(labels: &'static [&'static str], mode: SwitchMode, label: &str) -> bool {
        let desc = ParamDesc {
            id: 1,
            name: "Test",
            key: "test",
            short: "Test",
            description: "",
            group: "",
            unit: "",
            labels,
            min: 0.0,
            max: 1.0,
            default: 0.0,
            scale: Scale::Linear,
            class: Class::Smoothed,
            decimals: 0,
            automatable: true,
        };
        let mapping = Mapping {
            mode,
            ..Mapping::new(Source::Cc(11), 0)
        };
        let ctx = Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            edit_mapping(ui, &ReadOnlyMapping, &desc, mapping);
        });
        output.textures_delta.clear();
        output.shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label),
        )
    }

    #[test]
    fn midi_menu_hides_pick_up_only_for_toggle_switches() {
        let label = PICK_UP.text();
        assert!(
            !shows_label(&["Off", "On"], SwitchMode::Toggle, label),
            "Toggle showed Pick-up"
        );
        assert!(shows_label(&["Off", "On"], SwitchMode::Momentary, label));
        assert!(shows_label(&[], SwitchMode::Toggle, label));
    }

    #[test]
    fn midi_menu_hides_range_for_both_switch_modes() {
        let label = RANGE.text();
        for mode in [SwitchMode::Momentary, SwitchMode::Toggle] {
            assert!(shows_label(&[], mode, label));
            assert!(
                !shows_label(&["Off", "On"], mode, label),
                "{mode:?} showed Range"
            );
        }
    }
}
