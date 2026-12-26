//! The parameters of the *Electric Piano* (Spec 006, *Controls*): the first two. The model is no
//! parameter but chosen like the piano's; the others come with E-014.

use instruments_params::{Class, ParamDesc, ParamTable, Scale};

pub const GAIN: usize = 0;
pub const A4: usize = 1;

// Ids are permanent: hosts keep automation and projects by them. The texts' keys share one
// catalogue with the other instruments', hence the prefix.
const DESCRIPTIONS: [ParamDesc; 2] = [
    ParamDesc {
        id: 1,
        name: "Gain",
        key: "electric_piano_gain",
        short: "Gain",
        description: "Sets the output level from -60 to +6 dB.",
        group: "Output",
        unit: "dB",
        labels: &[],
        min: -60.0,
        max: 6.0,
        default: 0.0,
        scale: Scale::Linear,
        class: Class::Smoothed,
        decimals: 1,
        automatable: true,
    },
    ParamDesc {
        id: 2,
        name: "A4",
        key: "electric_piano_a4",
        short: "A4",
        description: "Tunes the A above middle C to 415 to 466 Hz.",
        group: "Tuning",
        unit: "Hz",
        labels: &[],
        min: 415.0,
        max: 466.0,
        default: 440.0,
        scale: Scale::Linear,
        class: Class::Recompute,
        decimals: 1,
        automatable: true,
    },
];

pub const PARAMETERS: ParamTable = ParamTable::new(&DESCRIPTIONS);

/// Every text of the parameters, for the catalogue.
pub fn text_pairs() -> impl Iterator<Item = (String, &'static str)> {
    DESCRIPTIONS
        .iter()
        .flat_map(|desc| desc.text_pairs("param"))
}
