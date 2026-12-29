//! One key contact: opens and closes after a delay, at sub-sample instants, over a short edge.
//!
//! The click is nothing added: the contact cuts into a wave that is always running.

#[derive(Debug, Clone, Copy, Default)]
pub struct Contact {
    /// Place in the generators, if the contact is wired at all.
    pub pitch: u8,
    pub port: u8,
    pub footage: u8,
    closing: bool,
    /// Samples until it moves; below zero it is on its way.
    wait: f32,
    /// `0.0` open to `1.0` closed.
    place: f32,
}

impl Contact {
    pub fn new(pitch: usize, port: usize, footage: usize) -> Self {
        Self {
            pitch: pitch as u8,
            port: port as u8,
            footage: footage as u8,
            ..Self::default()
        }
    }

    pub fn throw(&mut self, close: bool, delay_samples: f32) {
        if close != self.closing {
            self.closing = close;
            self.wait = delay_samples;
        }
    }

    /// Open and staying so.
    #[inline]
    pub fn is_open(&self) -> bool {
        !self.closing && self.place == 0.0
    }

    pub fn reset(&mut self) {
        self.closing = false;
        self.place = 0.0;
    }

    /// The conductance in units of a closed contact; `rate` is one over the edge in samples.
    #[inline]
    pub fn next(&mut self, rate: f32) -> f32 {
        let end = if self.closing { 1.0 } else { 0.0 };
        if self.place != end {
            self.wait -= 1.0;
            if self.wait < 0.0 {
                let step = rate * (-self.wait).min(1.0);
                self.place = if self.closing {
                    (self.place + step).min(1.0)
                } else {
                    (self.place - step).max(0.0)
                };
            }
        }
        let x = self.place;
        x * x * (3.0 - 2.0 * x)
    }
}
