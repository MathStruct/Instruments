use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
// std's Instant::now panics in the browser (T-027); web-time is std's Instant on native.
use web_time::Instant;

use super::{Palette, describe, texts};

const MIN_DB: f32 = -60.0;
const MAX_DB: f32 = 6.0;
const HOLD: Duration = Duration::from_millis(1500);
const FALL_DB_PER_SEC: f32 = 20.0;

#[derive(Clone, Copy)]
pub enum Channel {
    Left,
    Right,
}

pub struct Meter {
    level_db: f32,
    held_db: f32,
    hold_until: Option<Instant>,
    last_frame: Option<Instant>,
    clipped: bool,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            level_db: MIN_DB,
            held_db: MIN_DB,
            hold_until: None,
            last_frame: None,
            clipped: false,
        }
    }
}

impl Meter {
    pub fn update(&mut self, peak: f32, now: Instant) {
        self.level_db = (20.0 * peak.log10()).clamp(MIN_DB, MAX_DB);
        self.clipped |= peak > 1.0;
        if let (Some(last), Some(hold_until)) = (self.last_frame, self.hold_until) {
            let falling_for = now.saturating_duration_since(last.max(hold_until));
            self.held_db = (self.held_db - FALL_DB_PER_SEC * falling_for.as_secs_f32()).max(MIN_DB);
        }
        if self.level_db >= self.held_db {
            self.held_db = self.level_db;
            self.hold_until = Some(now + HOLD);
        }
        self.last_frame = Some(now);
    }

    fn reset_clip(&mut self) {
        self.clipped = false;
    }

    pub fn is_active(&self) -> bool {
        self.level_db > MIN_DB || self.held_db > MIN_DB
    }

    pub fn show(&mut self, ui: &mut Ui, channel: Channel, palette: Palette) {
        let (meter, clip) = match channel {
            Channel::Left => (&texts::LEFT_METER, &texts::LEFT_CLIP),
            Channel::Right => (&texts::RIGHT_METER, &texts::RIGHT_CLIP),
        };
        ui.horizontal(|ui| {
            let clip_width = 42.0;
            let width = ui.available_width() - clip_width - ui.spacing().item_spacing.x;
            let (response, painter) = ui.allocate_painter(vec2(width, 28.0), Sense::hover());
            let rect = describe(response, meter).rect;
            let bar = Rect::from_min_max(
                rect.left_top() + vec2(21.0, 5.0),
                rect.right_top() + vec2(-7.0, 14.0),
            );
            let x_at = |db| egui::remap(db, MIN_DB..=MAX_DB, bar.x_range());

            painter.text(
                rect.left_top() + vec2(0.0, 9.5),
                Align2::LEFT_CENTER,
                meter.short(),
                FontId::monospace(12.0),
                palette.ink,
            );
            painter.rect_filled(bar, 1, palette.sunken);
            if self.level_db > MIN_DB {
                painter.rect_filled(
                    Rect::from_min_max(bar.min, Pos2::new(x_at(self.level_db), bar.bottom())),
                    1,
                    palette.ink,
                );
            }
            painter.vline(x_at(0.0), bar.y_range(), Stroke::new(1.0, palette.ink));
            if self.held_db > MIN_DB {
                let x = x_at(self.held_db);
                painter.vline(
                    x,
                    bar.top() - 3.0..=bar.bottom() + 1.0,
                    Stroke::new(4.0, palette.surface),
                );
                painter.vline(
                    x,
                    bar.top() - 3.0..=bar.bottom() + 1.0,
                    Stroke::new(2.0, palette.ink),
                );
            }
            for (db, label) in [(MIN_DB, "−60"), (-30.0, "−30"), (0.0, "0"), (MAX_DB, "+6")] {
                painter.text(
                    Pos2::new(x_at(db), bar.bottom() + 2.0),
                    Align2::CENTER_TOP,
                    label,
                    FontId::monospace(9.0),
                    palette.secondary,
                );
            }
            let color = if self.clipped {
                palette.clip
            } else {
                palette.secondary
            };
            let response = describe(
                ui.add_sized(
                    [clip_width, 19.0],
                    egui::Button::new(egui::RichText::new(clip.short()).size(11.0).color(color))
                        .selected(self.clipped),
                ),
                clip,
            );
            if response.clicked() {
                self.reset_clip();
            }
        });
    }
}

/// Block peaks accumulated until the editor reads them.
#[derive(Default)]
pub struct OutputPeaks {
    peaks: [AtomicU32; 2],
}

impl OutputPeaks {
    pub fn publish_peaks(&self, left: &[f32], right: Option<&[f32]>) {
        for (peak, samples) in self.peaks.iter().zip([left, right.unwrap_or_default()]) {
            // max ignores NaN and abs makes the bit ordering agree with float ordering.
            let block_peak = samples
                .iter()
                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
            peak.fetch_max(block_peak.to_bits(), Relaxed);
        }
    }

    pub fn take_peaks(&self) -> [f32; 2] {
        self.peaks
            .each_ref()
            .map(|peak| f32::from_bits(peak.swap(0, Relaxed)))
    }
}

#[cfg(test)]
#[path = "meter_tests.rs"]
mod tests;
