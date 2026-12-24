//! Everything a player can change to experiment: the organ's own tone control, and the values of
//! [`model`](crate::model) that differ between organs or are estimated.
//!
//! At their defaults the settings change nothing. Most are factors: 1 is the value in the model.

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
    /// The preamplifier's tone control, `1.0` full brightness. Glides.
    Tone "tone" 0.0..=1.0, 1.0;
    /// Resistance in kilohms from which the preamplifier is fed: the matching transformer's, or a
    /// low one as in a sweep fed straight into the preamplifier. Lower is brighter.
    PreampSource "preamp-source" 0.6..=500.0, 227.0;
    /// How much the wheels differ in level, as a factor.
    WheelScatter "wheel-scatter" 0.0..=3.0, 1.0;
    /// State of the generator's capacitors: `0.0` sound, `1.0` old wax ones, which darken it.
    OldCapacitors "old-capacitors" 0.0..=2.0, 0.0;
    /// How much the wires of the key contacts differ, which balances the drawbars over the
    /// keyboard: `0.0` all alike, `1.0` as built.
    Taper "taper" 0.0..=1.5, 1.0;
    /// Second harmonic of the wheels, as a factor.
    SecondHarmonic "second-harmonic" 0.0..=8.0, 1.0;
    /// Third harmonic of the wheels, as a factor. The twelve pedal wheels have their own.
    ThirdHarmonic "third-harmonic" 0.0..=10.0, 1.0;
    /// Third harmonic of the twelve pedal wheels, as a factor.
    PedalHarmonic "pedal-harmonic" 0.0..=3.0, 1.0;
    /// Wobble of the wheels in level and phase, as a factor.
    Wobble "wobble" 0.0..=4.0, 1.0;
    /// Load of a busbar in units of one contact: with a small one chords give way more.
    BusLoad "bus-load" 2.0..=1000.0, 40.0;
    /// Time between a key's nine contacts, as a factor. For the next key.
    ContactSpread "contact-spread" 0.0..=4.0, 1.0;
    /// How long contacts bounce, as a factor. For the next key.
    Bounce "bounce" 0.0..=3.0, 1.0;
    /// How often the keybed shakes a contact loose again, as a factor. For the next key.
    Rebound "rebound" 0.0..=3.0, 1.0;
    /// Level of the percussion, as a factor. Glides.
    PercussionLevel "percussion-level" 0.0..=3.0, 1.0;
    /// Length of the percussion, as a factor.
    PercussionLength "percussion-length" 0.25..=4.0, 1.0;
    /// Gain of the upper drawbars while the percussion is on at normal volume. Glides.
    PercussionDuck "percussion-duck" 0.0..=1.0, 0.71;
    /// Asymmetry of the valves (even harmonics), as a factor.
    ValveBias "valve-bias" 0.0..=3.0, 1.0;
    /// How far the speaker amplifier's supply sags, as a factor.
    Sag "sag" 0.0..=4.0, 1.0;
    /// How strongly horn and drum beam, as a factor: `0.0` sounds alike in all directions.
    Directivity "directivity" 0.0..=1.5, 1.0;
    /// Radius of the rotors, as a factor: it sets the Doppler shift.
    RotorRadius "rotor-radius" 0.0..=1.2, 1.0;
    /// Time in which the rotors change speed, as a factor.
    RotorInertia "rotor-inertia" 0.1..=4.0, 1.0;
    /// Reflections from the cabinet's walls, as a factor.
    Walls "walls" 0.0..=2.0, 1.0;
    /// Time in which the motor starts the wheels and in which they run down, as a factor.
    MotorTime "motor-time" 0.05..=2.0, 1.0;
    /// Oxidised and bent key contacts: `0.0` none, `1.0` many. A bad one misses, comes late and
    /// crackles, always the same ones. For the next key.
    ContactWear "contact-wear" 0.0..=2.0, 0.0;
}

impl Setting {
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|s| s.name() == name)
    }

    pub(crate) fn clamp(self, value: f32) -> f32 {
        let (from, to) = self.range();
        value.clamp(from, to)
    }
}
