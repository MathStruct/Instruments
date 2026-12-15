//! The editor's size (T-045): limits, the conversion between the host's units and logical
//! points, the width classes the layout follows, and the size kept in the project.

use std::sync::atomic::{AtomicU32, Ordering};

/// Logical size the editor opens at when the project keeps none.
pub const DEFAULT: [u32; 2] = [720, 400];
/// Smallest logical size: one column of controls still fits (T-045 D3).
pub const MIN: [u32; 2] = [480, 360];
/// Largest logical size.
pub const MAX: [u32; 2] = [2560, 1600];

/// How the Play view arranges its controls, by the window's logical width (T-045 D4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidthClass {
    Phone,
    /// 480 to 699 points: one column of controls, meters below.
    Narrow,
    /// 700 to 999 points: two columns of controls, meters below (the 720 × 400 layout).
    Standard,
    /// From 1000 points: two columns of controls, meters at the right, Microtuning on Play.
    Wide,
}

impl WidthClass {
    pub const fn is_narrow(self) -> bool {
        matches!(self, Self::Phone | Self::Narrow)
    }
    pub const fn is_phone(self) -> bool {
        matches!(self, Self::Phone)
    }
    pub fn of(width: f32) -> Self {
        if width < 480.0 {
            Self::Phone
        } else if width < 700.0 {
            Self::Narrow
        } else if width < 1000.0 {
            Self::Standard
        } else {
            Self::Wide
        }
    }
}

/// Logical points per host unit: CLAP sizes are physical pixels on Windows/X11 and logical
/// points on macOS.
pub fn host_units_per_point(scale: f64) -> f64 {
    if cfg!(target_os = "macos") || !scale.is_finite() || scale <= 0.0 {
        1.0
    } else {
        scale
    }
}

/// A logical size within the limits.
pub fn clamp(size: [u32; 2]) -> [u32; 2] {
    [0, 1].map(|axis| size[axis].clamp(MIN[axis], MAX[axis]))
}

/// A logical size in the host's units.
pub fn to_host(logical: [u32; 2], scale: f64) -> [u32; 2] {
    let units = host_units_per_point(scale);
    logical.map(|points| (f64::from(points) * units).round() as u32)
}

/// A size in the host's units as logical points.
pub fn from_host(host: [u32; 2], scale: f64) -> [u32; 2] {
    let units = host_units_per_point(scale);
    host.map(|pixels| (f64::from(pixels) / units).round() as u32)
}

/// The nearest size in the host's units that the editor accepts (CLAP `adjust_size`): within
/// the limits, otherwise unchanged, so a host's exact physical size is kept.
pub fn adjust(host: [u32; 2], scale: f64) -> [u32; 2] {
    let units = host_units_per_point(scale);
    [0, 1].map(|axis| {
        let low = (f64::from(MIN[axis]) * units).ceil() as u32;
        let high = (f64::from(MAX[axis]) * units).floor() as u32;
        host[axis].clamp(low, high)
    })
}

/// The editor's logical size shared by the main thread, the editor and the state: width in
/// the high 16 bits, height in the low; 0 means the default size.
#[derive(Debug, Default)]
pub struct EditorSize(AtomicU32);

impl EditorSize {
    /// The current logical size.
    pub fn get(&self) -> [u32; 2] {
        self.kept().map_or(DEFAULT, |size| size.map(u32::from))
    }

    /// Keeps a logical size, clamped to the limits.
    pub fn set(&self, size: [u32; 2]) {
        let [width, height] = clamp(size);
        self.0.store(width << 16 | height, Ordering::Relaxed);
    }

    /// The size for the project state: `None` while the editor was never resized.
    pub fn kept(&self) -> Option<[u16; 2]> {
        match self.0.load(Ordering::Relaxed) {
            0 => None,
            packed => Some([(packed >> 16) as u16, packed as u16]),
        }
    }

    /// Takes the kept size, leaving none (for a one-shot request).
    pub fn take(&self) -> Option<[u32; 2]> {
        match self.0.swap(0, Ordering::Relaxed) {
            0 => None,
            packed => Some([packed >> 16, packed & 0xFFFF]),
        }
    }

    /// Restores the size from the project state (clamped), or the default for `None`.
    pub fn restore(&self, size: Option<[u16; 2]>) {
        match size {
            Some(size) => self.set(size.map(u32::from)),
            None => self.0.store(0, Ordering::Relaxed),
        }
    }
}

/// The logical size a drag of the corner grip asks for: the pointer plus the offset between
/// the window's corner and the pointer when the drag began, within the limits.
pub fn grip_size(pointer: [f32; 2], offset: [f32; 2]) -> [u32; 2] {
    clamp([0, 1].map(|axis| (pointer[axis] + offset[axis]).max(0.0).round() as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_classes_switch_at_480_700_and_1000_points() {
        for width in [320., 360., 479.99] {
            let c = WidthClass::of(width);
            assert_eq!(c, WidthClass::Phone);
            assert!(c.is_phone() && c.is_narrow());
        }
        assert_eq!(WidthClass::of(480.0), WidthClass::Narrow);
        assert_eq!(WidthClass::of(699.9), WidthClass::Narrow);
        assert_eq!(WidthClass::of(700.0), WidthClass::Standard);
        assert_eq!(WidthClass::of(720.0), WidthClass::Standard);
        assert_eq!(WidthClass::of(999.0), WidthClass::Standard);
        assert_eq!(WidthClass::of(1000.0), WidthClass::Wide);
        assert_eq!(WidthClass::of(2560.0), WidthClass::Wide);
    }

    #[test]
    fn adjust_clamps_to_the_limits_in_host_units() {
        for scale in [1.0, 1.5, 2.0] {
            let units = host_units_per_point(scale);
            let at = |size: [u32; 2]| to_host(size, scale);
            assert_eq!(adjust(at([100, 100]), scale), at(MIN));
            assert_eq!(adjust(at([9000, 9000]), scale), at(MAX));
            assert_eq!(adjust(at([100, 9000]), scale), [at(MIN)[0], at(MAX)[1]]);
            // Inside the limits a host's exact size stays, also between two logical points.
            let odd = [(1001.0 * units) as u32 + 1, (601.0 * units) as u32 + 1];
            assert_eq!(adjust(odd, scale), odd);
            // An adjusted size maps back to a logical size within the limits.
            for host in [[1, 1], [961, 721], [u32::MAX, u32::MAX]] {
                let logical = from_host(adjust(host, scale), scale);
                assert_eq!(clamp(logical), logical, "scale {scale}, {host:?}");
            }
        }
    }

    #[test]
    fn host_units_are_physical_except_on_macos() {
        let expected = if cfg!(target_os = "macos") {
            [720, 400]
        } else {
            [1440, 800]
        };
        assert_eq!(to_host(DEFAULT, 2.0), expected);
        assert_eq!(from_host(expected, 2.0), DEFAULT);
        assert_eq!(to_host(DEFAULT, f64::NAN), DEFAULT);
    }

    #[test]
    fn the_kept_size_is_none_until_set_and_clamped() {
        let size = EditorSize::default();
        assert_eq!((size.get(), size.kept()), (DEFAULT, None));
        size.set([1100, 600]);
        assert_eq!((size.get(), size.kept()), ([1100, 600], Some([1100, 600])));
        size.restore(Some([100, 60_000]));
        assert_eq!(size.get(), [MIN[0], MAX[1]]);
        size.restore(None);
        assert_eq!((size.get(), size.kept()), (DEFAULT, None));
        size.set([1100, 600]);
        assert_eq!(size.take(), Some([1100, 600]));
        assert_eq!(size.take(), None);
    }

    #[test]
    fn the_grip_follows_the_pointer_within_the_limits() {
        assert_eq!(grip_size([700.0, 390.0], [20.0, 10.0]), [720, 400]);
        assert_eq!(grip_size([1080.4, 589.6], [20.0, 10.0]), [1100, 600]);
        assert_eq!(grip_size([-50.0, 10.0], [20.0, 10.0]), MIN);
        assert_eq!(grip_size([9000.0, 9000.0], [0.0, 0.0]), MAX);
    }
}
