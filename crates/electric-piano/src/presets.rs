//! Factory registrations. A factory preset leaves the player's choice of model alone, so it names
//! none.

use std::ffi::CStr;

pub const FACTORY_PRESETS: &[(&CStr, &str)] = &[(
    c"default",
    include_str!("../presets/default.inelectricpiano"),
)];
