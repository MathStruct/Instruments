const TEXTS: &[(&str, &str)] = &[
    ("ui.gui.models_models", "Models"),
    (
        "ui.gui.models_choose",
        "Choose a model or compare two models.",
    ),
    ("ui.gui.models_assign", "Assign this model to slot"),
    ("ui.gui.models_rescan", "Rescan"),
    ("ui.gui.models_folder", "Model folder"),
    ("ui.gui.models_loading", "Loading..."),
    ("ui.gui.models_error", "Load failed"),
    ("ui.gui.models_missing", "Model unavailable"),
    ("ui.gui.models_using", "Using"),
    ("ui.gui.models_warnings", "Scan warnings"),
    ("ui.gui.models_load", "Load"),
    ("ui.gui.models_builtin", "Built-in"),
    ("ui.gui.models_user", "User folder"),
    ("ui.gui.models_custom", "Custom path"),
    ("ui.gui.models_strings", "Per-string"),
    ("ui.gui.models_corda", "Real una corda"),
    ("ui.gui.models_symp", "Sympathetic"),
    ("ui.gui.models_noise", "Noises"),
    ("ui.gui.models_live", "Live latency"),
    ("ui.gui.models_latency", "Algorithmic latency"),
    ("ui.gui.models_samples", "samples"),
    ("ui.gui.models_voices", "Active voices"),
    ("ui.gui.models_partials", "Active partials"),
    ("ui.gui.models_cpu", "Block CPU load"),
    ("ui.gui.models_rate", "Sample rate"),
    (
        "reason.offline_reference",
        "Offline rendering uses Reference quality.",
    ),
    (
        "reason.quality_not_custom",
        "Select Custom quality to adjust this setting.",
    ),
    (
        "reason.sympathetic_off",
        "Sympathetic resonance is off at the current settings.",
    ),
    ("reason.mts_active", "The MTS master controls tuning."),
    (
        "reason.scala_active",
        "The Scala tuning controls this setting.",
    ),
    (
        "reason.stretch_mode_required",
        "Select stretched tuning first.",
    ),
    (
        "reason.no_stiffness_curve",
        "This model has no string stiffness curve.",
    ),
    (
        "reason.equal_temperament",
        "Equal temperament uses no root note.",
    ),
    (
        "reason.precomputed_pulse",
        "This model uses a precomputed hammer pulse during live play.",
    ),
    ("reason.room_off", "Turn on the room effect first."),
    (
        "reason.no_mechanical_noises",
        "This model has no mechanical noises.",
    ),
    (
        "reason.requires_physical_model",
        "Select a physical model to use this control.",
    ),
    (
        "reason.no_phantom_partials",
        "This model has no phantom partials.",
    ),
    (
        "reason.requires_multi_string",
        "This control needs a model with multiple strings per note.",
    ),
    (
        "reason.requires_measured_model",
        "Select a measured model to use this control.",
    ),
];
use crate::texts::describe_text;
use egui::Ui;
pub use instruments_remote_protocol::{
    ModelAction, ModelCapabilitiesWire as ModelCapabilityBadges, ModelEntryWire as ModelEntryView,
    ModelSwitchStatusWire as ModelSwitchStatusView, ModelsStateWire as ToolboxStateView,
    SourceWire,
};

pub(crate) fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    TEXTS.iter().map(|&(k, v)| (k.to_owned(), v))
}
pub(crate) fn reason(key: &str) -> String {
    TEXTS
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(key, |&(k, v)| {
            crate::i18n::lookup(crate::i18n::current_language(), k, v)
        })
        .into()
}
fn tr(key: &str) -> String {
    reason(&format!("ui.gui.models_{key}"))
}
pub fn models_button(ui: &mut Ui, open: bool, palette: crate::palette::Palette) -> egui::Response {
    describe_text(crate::pill(ui, &tr("models"), open, palette), tr("choose"))
}
#[derive(Default, Debug, Clone, Copy)]
pub struct TelemetryView {
    pub active_voices: u32,
    pub active_partials: u32,
    pub latency_samples: u32,
    pub sample_rate_hz: u32,
    pub cpu_load_percent: f32,
}

fn name(m: &ModelEntryView) -> String {
    if m.display_name.ends_with(&m.version) {
        m.display_name.clone()
    } else {
        format!("{} {}", m.display_name, m.version)
    }
}
pub fn ab_header_toggle(ui: &mut Ui, state: &ToolboxStateView) -> Option<ModelAction> {
    if state.models.len() < 2 {
        return None;
    }
    let slot = |k: &Option<String>| {
        state
            .models
            .iter()
            .find(|m| Some(&m.key) == k.as_ref())
            .map(name)
            .unwrap_or_default()
    };
    let label = if state.slot_a.as_ref() == Some(&state.active_key) {
        "[A] | B"
    } else if state.slot_b.as_ref() == Some(&state.active_key) {
        "A | [B]"
    } else {
        "A | B"
    };
    describe_text(
        ui.add(egui::Button::new(label).corner_radius(12.)),
        format!("A  {}\nB  {}", slot(&state.slot_a), slot(&state.slot_b)),
    )
    .clicked()
    .then_some(ModelAction::ToggleAb)
}
pub fn models_overlay(
    ui: &mut Ui,
    s: &ToolboxStateView,
    _telemetry: &TelemetryView,
) -> Option<ModelAction> {
    let mut action = None;
    let area = egui::ScrollArea::vertical()
        .id_salt("models")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some(m) = s.active() {
                    ui.heading(name(m));
                }
                action = ab_header_toggle(ui, s);
                if describe_text(ui.button(tr("rescan")), tr("rescan")).clicked() {
                    action = Some(ModelAction::Rescan)
                }
            });
            if let Some(path) = &s.user_models_dir {
                ui.small(format!("{} · {path}", tr("folder")));
            }
            use ModelSwitchStatusView::*;
            match &s.status {
                Idle => {}
                Loading(n) => {
                    ui.label(format!("{} {n}", tr("loading")));
                }
                Failed(n, e) => {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!("{} · {n} · {e}", tr("error")),
                    );
                }
                Fallback(n, a) => {
                    ui.label(format!("{} · {n}  —  {} · {a}", tr("missing"), tr("using")));
                }
            }
            if !s.warnings.is_empty() {
                let warnings =
                    ui.collapsing(format!("{} ({})", tr("warnings"), s.warnings.len()), |ui| {
                        for w in &s.warnings {
                            ui.label(w);
                        }
                    });
                describe_text(warnings.header_response, tr("warnings"));
            }
            for m in &s.models {
                ui.separator();
                ui.push_id(&m.key, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let active = m.key == s.active_key;
                        let description = format!("{} {}", tr("load"), name(m));
                        let row = describe_text(ui.selectable_label(active, name(m)), &description);
                        let load = !active
                            && describe_text(ui.small_button(tr("load")), &description).clicked();
                        if !active && (row.clicked() || load) {
                            action = Some(ModelAction::Select(m.key.clone()))
                        }
                        if s.models.len() >= 2 {
                            if describe_text(
                                ui.selectable_label(s.slot_a.as_ref() == Some(&m.key), "A"),
                                format!("{} A", tr("assign")),
                            )
                            .clicked()
                            {
                                action = Some(ModelAction::AssignSlotA(m.key.clone()))
                            }
                            if describe_text(
                                ui.selectable_label(s.slot_b.as_ref() == Some(&m.key), "B"),
                                format!("{} B", tr("assign")),
                            )
                            .clicked()
                            {
                                action = Some(ModelAction::AssignSlotB(m.key.clone()))
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(&m.kind);
                        ui.code(&m.license);
                        ui.small(tr(match m.source {
                            SourceWire::BuiltIn => "builtin",
                            SourceWire::User => "user",
                            SourceWire::Custom => "custom",
                        }));
                        let kb = m.size_bytes as f64 / 1000.;
                        ui.small(if kb >= 1000. {
                            format!("{:.1} MB", kb / 1000.)
                        } else {
                            format!("{kb:.1} KB")
                        });
                        let c = &m.capabilities;
                        for (show, label) in [
                            (c.per_string_edits, "strings"),
                            (c.real_una_corda, "corda"),
                            (c.sympathetic_resonance, "symp"),
                            (c.mechanical_noises, "noise"),
                        ] {
                            if show {
                                ui.code(tr(label));
                            }
                        }
                        if c.live_capable {
                            ui.small(format!(
                                "{} · {} {}",
                                tr("live"),
                                c.live_latency_samples,
                                tr("samples")
                            ));
                        }
                    });
                });
            }
        });
    crate::texts::describe_scrollbars(ui, &area);
    action
}
pub fn telemetry_section(ui: &mut Ui, active: Option<&ModelEntryView>, t: &TelemetryView) {
    if let Some(m) = active {
        ui.strong(name(m));
        ui.label(format!("{} · {}", m.kind, m.license));
    }
    let ms = t.latency_samples as f64 * 1000. / t.sample_rate_hz.max(1) as f64;
    for (key, value) in [
        (
            "latency",
            format!("{ms:.2} ms ({} {})", t.latency_samples, tr("samples")),
        ),
        ("voices", t.active_voices.to_string()),
        ("partials", t.active_partials.to_string()),
        ("cpu", format!("{:.1}%", t.cpu_load_percent)),
        ("rate", format!("{} Hz", t.sample_rate_hz)),
    ] {
        ui.label(format!("{}   {value}", tr(key)));
    }
    ui.separator();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toolbox_translations_and_single_model_header() {
        for lang in [
            crate::i18n::Language::German,
            crate::i18n::Language::SimplifiedChinese,
        ] {
            let catalogue = crate::i18n::catalogue(lang).unwrap();
            for &(key, _) in TEXTS {
                assert!(!catalogue[key].trim().is_empty(), "{key}");
            }
        }
        let ctx = egui::Context::default();
        let mut state = ToolboxStateView {
            models: vec![ModelEntryView {
                key: "one".into(),
                display_name: "Alpha".into(),
                version: "v1".into(),
                ..Default::default()
            }],
            active_key: "one".into(),
            ..Default::default()
        };
        for two in [false, true] {
            if two {
                state.models.push(ModelEntryView {
                    key: "two".into(),
                    display_name: "Beta".into(),
                    ..Default::default()
                })
            }
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let start = ui.cursor();
                assert!(ab_header_toggle(ui, &state).is_none());
                assert_eq!(ui.cursor() != start, two);
                telemetry_section(
                    ui,
                    state.active(),
                    &TelemetryView {
                        sample_rate_hz: 48000,
                        latency_samples: 40,
                        ..Default::default()
                    },
                );
                assert!(models_overlay(ui, &state, &Default::default()).is_none());
            });
            out.textures_delta.clear();
            assert!(out.shapes.iter().any(
                |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("0.83 ms"))
            ));
        }
    }
}
