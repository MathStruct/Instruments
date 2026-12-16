#![deny(unsafe_code)]

// Link the rlib for its exported clap_entry, referenced by the native wrapper.
use instruments_plugin as _;

clap_wrapper::export_vst3!();
