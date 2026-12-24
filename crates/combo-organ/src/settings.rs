//! What a player can change to experiment: values of [`model`](crate::model) that differ between
//! organs or are estimated. At their defaults the settings change nothing.

macro_rules! settings {
    ($($(#[$doc:meta])* $id:ident $name:literal $from:literal..=$to:literal, $default:literal;)*) => {
        /// One value to experiment with, for [`Event::Set`](crate::Event::Set).
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Setting {
            $($(#[$doc])* $id,)*
        }

        impl Setting {
            pub const ALL: &[Setting] = &[$(Setting::$id,)*];

            /// Stable name, for presets and command lines.
            pub fn name(self) -> &'static str {
                match self { $(Setting::$id => $name,)* }
            }

            /// Smallest and largest value; others are clamped.
            pub const fn range(self) -> (f32, f32) {
                match self { $(Setting::$id => ($from, $to),)* }
            }

            /// The value of a new organ.
            pub const fn default_value(self) -> f32 {
                match self { $(Setting::$id => $default,)* }
            }
        }
    };
}

settings! {
    /// How far the twelve oscillators are out of tune, as a factor.
    Tuning "tuning" 0.0..=20.0, 1.0;
    /// Speed of the vibrato, as a factor: the organ's own trimmer.
    VibratoRate "vibrato-rate" 0.5..=2.0, 1.0;
    /// Depth of the vibrato, as a factor.
    VibratoDepth "vibrato-depth" 0.0..=3.0, 1.0;
    /// Time between a key's contacts, as a factor. For the next key.
    ContactSpread "contact-spread" 0.0..=4.0, 1.0;
    /// Resistor between each generator and key contact, as a factor: with a small one chords load
    /// their busbar more.
    Isolator "isolator" 0.2..=5.0, 1.0;
    /// Tab organ: loss of the coils, as a factor. Less makes oboe and trumpet more nasal.
    CoilLoss "coil-loss" 0.1..=10.0, 1.0;
    /// Tab organ: resistor in the trumpet's filter in kilohms. The maker's drawings have 4.7 and 47.
    TrumpetResistor "trumpet-resistor" 2.0..=100.0, 4.7;
    /// How long the springs ring, as a factor.
    SpringRing "spring-ring" 0.2..=3.0, 1.0;
    /// How fast the springs' waves run, as a factor: stiffer or softer springs.
    SpringSpeed "spring-speed" 0.5..=1.5, 1.0;
    /// Level from the organ into the guitar amplifier, as a factor.
    AmpInput "amp-input" 0.0..=10.0, 1.0;
    /// How much the guitar amplifier's supply gives way, as a factor.
    AmpSag "amp-sag" 0.0..=5.0, 1.0;
    /// From the guitar amplifier's speaker terminals, 0, to the sound of its speakers, 1.
    Speaker "speaker" 0.0..=1.0, 1.0;
}

impl Setting {
    pub fn from_name(name: &str) -> Option<Setting> {
        Self::ALL.iter().copied().find(|s| s.name() == name)
    }

    pub(crate) fn clamp(self, x: f32) -> f32 {
        let (from, to) = self.range();
        x.clamp(from, to)
    }
}
