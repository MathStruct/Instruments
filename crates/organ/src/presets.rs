//! Factory registrations.

use std::ffi::CStr;

pub const FACTORY_PRESETS: &[(&CStr, &str)] = &[
    (c"default", include_str!("../presets/default.inorgan")),
    (c"flutes", include_str!("../presets/flutes.inorgan")),
    (
        c"voix-celeste",
        include_str!("../presets/voix-celeste.inorgan"),
    ),
    (c"plenum", include_str!("../presets/plenum.inorgan")),
    (
        c"trumpet-solo",
        include_str!("../presets/trumpet-solo.inorgan"),
    ),
    (c"tutti", include_str!("../presets/tutti.inorgan")),
    (c"baroque", include_str!("../presets/baroque.inorgan")),
];
