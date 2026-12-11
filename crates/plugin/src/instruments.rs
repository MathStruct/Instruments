//! Instruments shipped in the CLAP bundle.

use std::ffi::CStr;

use clack_plugin::entry::prelude::*;
use instruments_piano::Piano;

use crate::entry::{Factories, Registration};

/// Stable CLAP id of the piano.
pub const PLUGIN_ID: &str = "org.mathstruct.instruments.piano";
pub const PLUGIN_NAME: &str = "Instruments Piano";

pub struct InstrumentsEntry(Factories);

/// Kept for host tests that exercise the shipped piano.
#[doc(hidden)]
pub type PianoEntry = InstrumentsEntry;

impl Entry for InstrumentsEntry {
    fn new(_bundle_path: Option<&CStr>) -> Result<Self, EntryLoadError> {
        Ok(Self(Factories::new([Registration::of::<Piano>()])))
    }

    fn declare_factories<'a>(&'a self, builder: &mut EntryFactories<'a>) {
        self.0.declare(builder);
    }
}

clack_plugin::clack_export_entry!(InstrumentsEntry);
