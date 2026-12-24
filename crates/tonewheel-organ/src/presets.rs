//! Factory registrations.

use std::ffi::CStr;

pub const FACTORY_PRESETS: &[(&CStr, &str)] = &[
    (c"default", include_str!("../presets/default.intonewheel")),
    (
        c"jazz-trio",
        include_str!("../presets/jazz-trio.intonewheel"),
    ),
    (c"gospel", include_str!("../presets/gospel.intonewheel")),
    (c"ballad", include_str!("../presets/ballad.intonewheel")),
    (c"rock", include_str!("../presets/rock.intonewheel")),
    (c"theatre", include_str!("../presets/theatre.intonewheel")),
    (c"line-out", include_str!("../presets/line-out.intonewheel")),
];
