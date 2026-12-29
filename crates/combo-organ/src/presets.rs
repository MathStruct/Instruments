//! Factory registrations.

use std::ffi::CStr;

pub const DRAWBARS: &[(&CStr, &str)] = &[
    (
        c"default",
        include_str!("../presets/default.indrawbarcombo"),
    ),
    (c"beat", include_str!("../presets/beat.indrawbarcombo")),
    (c"flutes", include_str!("../presets/flutes.indrawbarcombo")),
    (c"garage", include_str!("../presets/garage.indrawbarcombo")),
    (
        c"sixteen-foot",
        include_str!("../presets/sixteen-foot.indrawbarcombo"),
    ),
];

pub const TABS: &[(&CStr, &str)] = &[
    (c"default", include_str!("../presets/default.intabcombo")),
    (c"surf", include_str!("../presets/surf.intabcombo")),
    (
        c"oboe-solo",
        include_str!("../presets/oboe-solo.intabcombo"),
    ),
    (c"booster", include_str!("../presets/booster.intabcombo")),
    (c"full", include_str!("../presets/full.intabcombo")),
    (
        c"all-booster",
        include_str!("../presets/all-booster.intabcombo"),
    ),
];
