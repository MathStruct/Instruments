//! Factory registrations. *Default* leaves the player's choice of model alone and names none; the
//! others bring a built-in model, in the version that is built in.

use std::ffi::CStr;

pub const FACTORY_PRESETS: &[(&CStr, &str)] = &[
    (
        c"default",
        include_str!("../presets/default.inelectricpiano"),
    ),
    (
        c"bright-tine-piano",
        include_str!("../presets/bright-tine-piano.inelectricpiano"),
    ),
    (
        c"warm-tine-piano",
        include_str!("../presets/warm-tine-piano.inelectricpiano"),
    ),
];
