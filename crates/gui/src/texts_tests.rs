use super::*;

#[test]
fn keyboard_focus_shows_description_without_pointer_input() {
    let ctx = egui::Context::default();
    let mut tooltip_was_drawn = false;
    for frame in 0..4 {
        let events = if frame == 1 {
            vec![egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]
        } else {
            Vec::new()
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                focused: true,
                events,
                ..Default::default()
            },
            |ui| {
                let button = describe(ui.button(texts::THEME.short()), &texts::THEME);
                if frame >= 2 {
                    assert!(button.has_focus());
                }
            },
        );
        output.textures_delta.clear();
        // Egui sizes the tooltip's Area on its first pass and paints it on the next.
        let shown = output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(text)
                if text.galley.text() == texts::THEME.description())
        });
        if frame == 0 {
            assert!(!shown);
        }
        tooltip_was_drawn |= shown;
    }
    assert!(tooltip_was_drawn);
}

/// A text field focused by a click must not keep its tooltip open: the focus tooltip is for
/// keyboard users, and egui shows one tooltip per layer, so a stuck one hides hovers elsewhere.
#[test]
fn pointer_focus_does_not_keep_the_description_open() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    let mut field_rect = egui::Rect::NOTHING;
    for frame in 0..8 {
        let center = field_rect.center();
        let far = egui::pos2(390.0, 290.0);
        let events = match frame {
            1 => vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            2 => vec![egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            3 => vec![egui::Event::PointerMoved(far)],
            _ => Vec::new(),
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                focused: true,
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                ..Default::default()
            },
            |ui| {
                let field = describe(ui.text_edit_singleline(&mut text), &texts::THEME);
                field_rect = field.rect;
                if frame >= 3 {
                    assert!(field.has_focus(), "the click focuses the field");
                }
            },
        );
        output.textures_delta.clear();
        let shown = output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(text)
                if text.galley.text() == texts::THEME.description())
        });
        if frame >= 5 {
            assert!(!shown, "frame {frame}: tooltip open with the pointer away");
        }
    }
}

#[test]
fn ui_string_fills_repeated_fields_and_keeps_inserted_braces() {
    let template = crate::UiString {
        namespace: "ui.gui",
        key: "test",
        english: "{name} / {missing} / {name}",
    };
    assert_eq!(
        template.fill(&[("name", "{missing}")]),
        "{missing} /  / {missing}"
    );
}

#[test]
fn disabled_hover_appends_reason_below_description() {
    let ctx = egui::Context::default();
    let mut pos = egui::pos2(10., 10.);
    let desc = instruments_params::ParamDesc {
        id: 1,
        name: "Gain",
        key: "test",
        short: "G",
        description: "Normal description",
        group: "Test",
        unit: "",
        labels: &[],
        min: 0.,
        max: 1.,
        default: 0.,
        scale: instruments_params::Scale::Linear,
        class: instruments_params::Class::Smoothed,
        decimals: 1,
        automatable: true,
    };
    let reason = crate::models::reason("reason.room_off");
    for frame in 0..10 {
        let mut out = ctx.run_ui(
            egui::RawInput {
                time: Some(frame as f64 * 0.3),
                events: if frame == 1 {
                    vec![egui::Event::PointerMoved(pos)]
                } else {
                    vec![]
                },
                ..Default::default()
            },
            |ui| {
                let response = ui.add_enabled(false, egui::Button::new("Gain"));
                pos = response.rect.center();
                texts::describe_param_detail(response, "param", &desc, Some(&reason));
            },
        );
        out.textures_delta.clear();
        if out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==format!("Normal description\n\n{reason}"))){return}
    }
    panic!("missing disabled tooltip");
}
