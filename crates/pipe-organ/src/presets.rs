//! Factory registrations.

use std::ffi::CStr;

pub const FACTORY_PRESETS: &[(&CStr, &str)] = &[
    (c"default", include_str!("../presets/default.inpipeorgan")),
    (c"flutes", include_str!("../presets/flutes.inpipeorgan")),
    (
        c"voix-celeste",
        include_str!("../presets/voix-celeste.inpipeorgan"),
    ),
    (c"plenum", include_str!("../presets/plenum.inpipeorgan")),
    (
        c"trumpet-solo",
        include_str!("../presets/trumpet-solo.inpipeorgan"),
    ),
    (c"tutti", include_str!("../presets/tutti.inpipeorgan")),
    (c"baroque", include_str!("../presets/baroque.inpipeorgan")),
];
