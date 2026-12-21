#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum QualityLevel {
    #[default]
    Ultra,
    High,
    Medium,
    Low,
    Custom,
    Reference = 5,
}
impl QualityLevel {
    pub const MIN: usize = 0;
    pub const MAX: usize = 4;
    pub const fn is_offline_only(self) -> bool {
        matches!(self, Self::Reference)
    }

    pub fn from_index(index: usize) -> Self {
        [
            Self::Ultra,
            Self::High,
            Self::Medium,
            Self::Low,
            Self::Custom,
        ][index.min(Self::MAX)]
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum EngineRateCap {
    #[default]
    Off,
    Hz96000,
    Hz48000,
}
impl EngineRateCap {
    pub const MIN: usize = 0;
    pub const MAX: usize = 2;
    pub fn from_index(index: usize) -> Self {
        [Self::Off, Self::Hz96000, Self::Hz48000][index.min(Self::MAX)]
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum PhantomKeyCap {
    Off,
    A1,
    C3,
    #[default]
    C4,
}
impl PhantomKeyCap {
    pub const MIN: usize = 0;
    pub const MAX: usize = 3;
    pub fn from_index(index: usize) -> Self {
        [Self::Off, Self::A1, Self::C3, Self::C4][index.min(Self::MAX)]
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum SympatheticRate {
    #[default]
    Full,
    Quarter,
}
impl SympatheticRate {
    pub const MIN: usize = 0;
    pub const MAX: usize = 1;
    pub fn from_index(index: usize) -> Self {
        [Self::Full, Self::Quarter][index.min(Self::MAX)]
    }
}

impl EngineRateCap {
    pub(super) const MAX_FACTOR: usize = 4;

    pub fn max_hz(self) -> Option<f64> {
        match self {
            Self::Off => None,
            Self::Hz96000 => Some(96000.),
            Self::Hz48000 => Some(48000.),
        }
    }
    pub fn factor_for(self, host: f64) -> usize {
        match self.max_hz() {
            Some(cap) if host > cap * 1.01 => {
                (host / cap).ceil().clamp(1., Self::MAX_FACTOR as f64) as usize
            }
            _ => 1,
        }
    }
}
impl PhantomKeyCap {
    pub fn max_midi(self) -> Option<u8> {
        [None, Some(33), Some(48), Some(60)][self as usize]
    }
}
impl SympatheticRate {
    pub fn divisor(self) -> usize {
        [1, 4][self as usize]
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityProfile {
    pub partial_fmax_hz: f32,
    pub cull_db: f32,
    pub separate_string_partials: u16,
    pub second_polarisation_partials: u16,
    pub sympathetic_partials: u16,
    pub sympathetic_fmax_hz: f32,
    pub sympathetic_rate: SympatheticRate,
    pub phantom_max_key: PhantomKeyCap,
    pub engine_rate_cap: EngineRateCap,
    pub adaptive_quality: bool,
    pub oversample: u8,
    /// Disables per-partial trailing-chunk culling (used by `Reference` and programmatic
    /// parity tests via `prepare_with_settings`; never exposed as a CLAP parameter, saved
    /// state, or `SettingsRequests` mailbox field — T-114).
    pub disable_culling: bool,
    pub reference_mode: bool,
}
impl QualityProfile {
    pub const ULTRA: Self = Self {
        partial_fmax_hz: 20000.0,
        cull_db: -100.0,
        separate_string_partials: 64,
        second_polarisation_partials: 64,
        sympathetic_partials: 16,
        sympathetic_fmax_hz: 4000.0,
        sympathetic_rate: SympatheticRate::Full,
        phantom_max_key: PhantomKeyCap::C4,
        engine_rate_cap: EngineRateCap::Off,
        adaptive_quality: false,
        oversample: 1,
        disable_culling: false,
        reference_mode: false,
    };
    pub const HIGH: Self = Self {
        partial_fmax_hz: 10000.0,
        cull_db: -90.0,
        separate_string_partials: 24,
        second_polarisation_partials: 16,
        sympathetic_partials: 8,
        sympathetic_fmax_hz: 2000.0,
        sympathetic_rate: SympatheticRate::Full,
        phantom_max_key: PhantomKeyCap::C3,
        engine_rate_cap: EngineRateCap::Hz96000,
        adaptive_quality: true,
        oversample: 1,
        disable_culling: false,
        reference_mode: false,
    };
    pub const MEDIUM: Self = Self {
        partial_fmax_hz: 6000.0,
        cull_db: -75.0,
        separate_string_partials: 12,
        second_polarisation_partials: 8,
        sympathetic_partials: 4,
        sympathetic_fmax_hz: 1000.0,
        sympathetic_rate: SympatheticRate::Quarter,
        phantom_max_key: PhantomKeyCap::A1,
        engine_rate_cap: EngineRateCap::Hz48000,
        adaptive_quality: true,
        oversample: 1,
        disable_culling: false,
        reference_mode: false,
    };
    pub const LOW: Self = Self {
        partial_fmax_hz: 4000.0,
        cull_db: -60.0,
        separate_string_partials: 4,
        second_polarisation_partials: 0,
        sympathetic_partials: 0,
        sympathetic_fmax_hz: 1000.0,
        sympathetic_rate: SympatheticRate::Full,
        phantom_max_key: PhantomKeyCap::Off,
        engine_rate_cap: EngineRateCap::Hz48000,
        adaptive_quality: true,
        oversample: 1,
        disable_culling: false,
        reference_mode: false,
    };

    pub const REFERENCE: Self = Self {
        sympathetic_partials: 64,
        sympathetic_fmax_hz: 20000.0,
        oversample: 2,
        disable_culling: true,
        reference_mode: true,
        ..Self::ULTRA
    };

    pub const fn is_reference(self) -> bool {
        self.reference_mode
    }

    pub fn physical_oversample_for(self, host_rate: f64) -> usize {
        if self.oversample >= 2 && host_rate <= 96_000.0 * 1.01 {
            2
        } else {
            1
        }
    }

    pub const FMAX_MIN_HZ: f32 = 2000.;
    pub const FMAX_MAX_HZ: f32 = 20000.;
    pub const CULL_MIN_DB: f32 = -100.;
    pub const CULL_MAX_DB: f32 = -60.;
    pub const PARTIALS_MAX: u16 = 64;
    pub const SYMP_PARTIALS_MAX: u16 = 16;
    pub const SYMP_FMAX_MIN_HZ: f32 = 500.;
    pub const SYMP_FMAX_MAX_HZ: f32 = 4000.;
    pub fn is_fmax_uncapped(self) -> bool {
        self.partial_fmax_hz >= Self::FMAX_MAX_HZ
    }
    pub(crate) fn cutoff(self, nyquist: f64) -> f64 {
        if self.is_fmax_uncapped() {
            nyquist
        } else {
            nyquist.min(self.partial_fmax_hz.into())
        }
    }
    pub(super) fn separate(self, partial: u16) -> bool {
        self.separate_string_partials == Self::PARTIALS_MAX
            || partial <= self.separate_string_partials
    }
    pub(super) fn both_polarisations(self, partial: u16) -> bool {
        self.second_polarisation_partials == Self::PARTIALS_MAX
            || partial <= self.second_polarisation_partials
    }
    pub fn sanitized(mut self) -> Self {
        self.partial_fmax_hz = if self.partial_fmax_hz.is_nan() {
            Self::ULTRA.partial_fmax_hz
        } else {
            self.partial_fmax_hz
                .clamp(Self::FMAX_MIN_HZ, Self::FMAX_MAX_HZ)
        };
        self.cull_db = if self.cull_db.is_nan() {
            Self::ULTRA.cull_db
        } else {
            self.cull_db.clamp(Self::CULL_MIN_DB, Self::CULL_MAX_DB)
        };
        self.separate_string_partials = self.separate_string_partials.min(Self::PARTIALS_MAX);
        self.second_polarisation_partials =
            self.second_polarisation_partials.min(Self::PARTIALS_MAX);
        self.sympathetic_partials = self.sympathetic_partials.min(Self::SYMP_PARTIALS_MAX);
        self.sympathetic_fmax_hz = if self.sympathetic_fmax_hz.is_nan() {
            Self::ULTRA.sympathetic_fmax_hz
        } else {
            self.sympathetic_fmax_hz
                .clamp(Self::SYMP_FMAX_MIN_HZ, Self::SYMP_FMAX_MAX_HZ)
        };
        self.oversample = 1;
        if self.disable_culling {
            self.adaptive_quality = false;
        }
        self.reference_mode = false;
        self
    }
}
impl Default for QualityProfile {
    fn default() -> Self {
        Self::ULTRA
    }
}
#[derive(Default, Debug, Copy, Clone, PartialEq)]
pub struct QualitySettings {
    pub level: QualityLevel,
    pub custom: QualityProfile,
}
impl QualitySettings {
    pub fn resolve(&self, offline: bool) -> QualityProfile {
        if offline {
            return QualityProfile::REFERENCE;
        }
        match self.level {
            QualityLevel::Ultra => QualityProfile::ULTRA,
            QualityLevel::High => QualityProfile::HIGH,
            QualityLevel::Medium => QualityProfile::MEDIUM,
            QualityLevel::Low => QualityProfile::LOW,
            QualityLevel::Reference => QualityProfile::REFERENCE,
            QualityLevel::Custom => self.custom.sanitized(),
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AdaptiveController {
    pub enabled: bool,
    pub externally_timed: bool,
    ema_load: f32,
    pub boost_db: f32,
    below_low_s: f32,
    /// Observations taken (for tests: one per host block, review M5).
    pub observations: u64,
}
impl AdaptiveController {
    pub fn observe(&mut self, load: f32, seconds: f32) {
        if !self.enabled || !load.is_finite() || !seconds.is_finite() || seconds <= 0. {
            return;
        }
        self.observations = self.observations.wrapping_add(1);
        let load = load.max(0.);
        self.ema_load = 0.25 * load + 0.75 * self.ema_load;
        if load >= 1. || self.ema_load > 0.70 {
            self.boost_db = (self.boost_db + 3.).min(30.);
            self.below_low_s = 0.;
        } else if self.ema_load < 0.45 {
            self.below_low_s += seconds;
            if self.below_low_s >= 0.25 {
                self.boost_db = (self.boost_db - 6. * seconds).max(0.);
            }
        } else {
            self.below_low_s = 0.;
        }
    }
}
