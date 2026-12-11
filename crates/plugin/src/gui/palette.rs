//! The editor's two palettes, taken from the MathStruct website (`landing/src/styles/global.css`):
//! near-white paper with near-black ink, hairline rules, and the inverse for dark.

use egui::{Color32, CornerRadius, Stroke, Visuals};

#[derive(Clone, Copy)]
pub(super) struct Palette {
    /// The page (`--bg`).
    pub surface: Color32,
    /// Raised controls: fields, buttons, white keys (`--bg-raised`).
    pub raised: Color32,
    /// Wells: meter tracks, slider rails (`--bg-sunken`, a step darker).
    pub sunken: Color32,
    /// Text and marks (`--fg`).
    pub ink: Color32,
    /// Secondary text (`--muted`).
    pub secondary: Color32,
    /// Hairline rules (`--line`, composited on the page).
    pub rule: Color32,
    /// Control borders (`--line-strong`, composited on the page).
    pub strong: Color32,
    pub clip: Color32,
    pub dark: bool,
}

/// Pills, as the website's buttons.
pub(super) const PILL: CornerRadius = CornerRadius::same(12);

impl Palette {
    pub const LIGHT: Self = Self {
        surface: Color32::from_rgb(0xfa, 0xfa, 0xf9),
        raised: Color32::WHITE,
        sunken: Color32::from_rgb(0xe8, 0xe8, 0xe6),
        ink: Color32::from_gray(0x0b),
        secondary: Color32::from_gray(0x63),
        rule: Color32::from_rgb(0xe4, 0xe4, 0xe3),
        strong: Color32::from_rgb(0xcd, 0xcd, 0xcc),
        clip: Color32::from_rgb(0xb4, 0x23, 0x18),
        dark: false,
    };

    pub const DARK: Self = Self {
        surface: Color32::from_gray(0x0a),
        raised: Color32::from_gray(0x11),
        sunken: Color32::from_gray(0x26),
        ink: Color32::from_rgb(0xf4, 0xf4, 0xf3),
        secondary: Color32::from_rgb(0x9a, 0x9a, 0x98),
        rule: Color32::from_gray(0x1f),
        strong: Color32::from_gray(0x3b),
        clip: Color32::from_rgb(0xff, 0x8c, 0x83),
        dark: true,
    };

    pub fn visuals(self) -> Visuals {
        let mut visuals = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.override_text_color = Some(self.ink);
        visuals.weak_text_color = Some(self.secondary);
        visuals.panel_fill = self.surface;
        visuals.window_fill = self.raised;
        visuals.window_stroke = Stroke::new(1.0, self.strong);
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.menu_corner_radius = CornerRadius::same(10);
        visuals.extreme_bg_color = self.raised;
        visuals.text_edit_bg_color = Some(self.raised);
        visuals.faint_bg_color = self.sunken;
        visuals.code_bg_color = self.sunken;
        visuals.hyperlink_color = self.ink;
        visuals.warn_fg_color = self.secondary;
        visuals.error_fg_color = self.ink;
        // Text selection while typing a value; buttons that are "selected" are drawn by the
        // editor itself (solid ink pills), so this is only the text highlight.
        visuals.selection.bg_fill = self.sunken;
        visuals.selection.stroke = Stroke::new(1.0, self.ink);
        visuals.ime_composition.active_underline_stroke = Stroke::new(2.0, self.ink);
        visuals.ime_composition.inactive_underline_stroke = Stroke::new(1.0, self.secondary);
        visuals.text_cursor.stroke = Stroke::new(2.0, self.ink);

        let hover_fill = self.raised.lerp_to_gamma(self.sunken, 0.35);
        for (widget, fill, border) in [
            (
                &mut visuals.widgets.noninteractive,
                self.surface,
                Stroke::new(1.0, self.rule),
            ),
            (
                &mut visuals.widgets.inactive,
                self.raised,
                Stroke::new(1.0, self.strong),
            ),
            (
                &mut visuals.widgets.hovered,
                hover_fill,
                Stroke::new(1.0, self.secondary),
            ),
            (
                &mut visuals.widgets.active,
                hover_fill,
                Stroke::new(1.5, self.ink),
            ),
            (
                &mut visuals.widgets.open,
                hover_fill,
                Stroke::new(1.0, self.ink),
            ),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = border;
            widget.fg_stroke = Stroke::new(1.0, self.ink);
            widget.corner_radius = PILL;
            widget.expansion = 0.0;
        }
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
        visuals
    }
}
