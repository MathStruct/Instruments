//! CLAP discovery and loading of factory and user presets.

use clack_extensions::preset_discovery::prelude::*;
use clack_plugin::prelude::*;
use instruments_params::{PresetMetadata, Snapshot};
use instruments_piano::params::EDIT_LIMITS;
pub use instruments_piano::presets::*;
use std::ffi::{CStr, CString};
use std::io;
use std::path::Path;

use crate::{PLUGIN_ID, PianoMainThread};
pub(crate) struct PianoPresetFactory(ProviderDescriptor);

impl PianoPresetFactory {
    pub(crate) fn new() -> Self {
        Self(
            ProviderDescriptor::new(
                "org.mathstruct.instruments.piano.presets",
                "Instruments Piano Presets",
            )
            .with_vendor("Instruments"),
        )
    }
}

impl PresetDiscoveryFactoryImpl for PianoPresetFactory {
    fn provider_count(&self) -> u32 {
        1
    }

    fn provider_descriptor(&self, index: u32) -> Option<&ProviderDescriptor> {
        (index == 0).then_some(&self.0)
    }

    fn create_provider<'a>(
        &'a self,
        host_info: IndexerInfo<'a>,
        provider_id: &CStr,
    ) -> Option<ProviderInstance<'a>> {
        (Some(provider_id) == self.0.id())
            .then(|| ProviderInstance::new(host_info, &self.0, PianoPresetProvider::new))
    }
}

struct PianoPresetProvider;

impl PianoPresetProvider {
    fn new(mut indexer: Indexer) -> Result<Self, PluginError> {
        indexer.declare_filetype(FileType {
            name: c"Instruments Piano Preset",
            description: None,
            file_extension: Some(c"inpiano"),
        })?;
        indexer.declare_location(LocationInfo {
            name: c"Instruments Piano Factory Presets",
            flags: Flags::IS_FACTORY_CONTENT,
            location: Location::Plugin,
        })?;
        // Hosts crawl declared directories. A user may never have created this one.
        if let Some(directory) = user_preset_directory().filter(|directory| directory.is_dir()) {
            let path = CString::new(directory.as_os_str().as_encoded_bytes())?;
            indexer.declare_location(LocationInfo {
                name: c"Instruments Piano User Presets",
                flags: Flags::IS_USER_CONTENT,
                location: Location::File { path: &path },
            })?;
        }
        Ok(Self)
    }
}

impl ProviderImpl<'_> for PianoPresetProvider {
    fn get_metadata(
        &mut self,
        location: Location,
        receiver: &mut MetadataReceiver,
    ) -> Result<(), PluginError> {
        match location {
            Location::Plugin => {
                for &(key, text) in FACTORY_PRESETS {
                    let (_, metadata) = Snapshot::from_preset(
                        EDIT_LIMITS,
                        text,
                        crate::params::NOTE_FIELDS,
                        crate::params::STRING_FIELDS,
                    )?;
                    report_metadata(receiver, metadata, Some(key))?;
                }
            }
            Location::File { .. } => {
                let (_, metadata) = read_preset(location, None)?;
                report_metadata(receiver, metadata, None)?;
            }
        }
        Ok(())
    }
}

fn report_metadata(
    receiver: &mut MetadataReceiver,
    metadata: PresetMetadata,
    load_key: Option<&CStr>,
) -> Result<(), PluginError> {
    let id = CString::new(PLUGIN_ID).unwrap();
    let name = CString::new(metadata.name)?;
    let creator = CString::new(metadata.creator)?;
    let description = CString::new(metadata.description)?;
    receiver
        .begin_preset(Some(&name), load_key)?
        .add_plugin_id(UniversalPluginId::clap(&id))
        .add_creator(&creator)
        .set_description(&description);
    Ok(())
}

fn read_preset(
    location: Location,
    load_key: Option<&CStr>,
) -> io::Result<(Snapshot, PresetMetadata)> {
    let file_text;
    let text = match location {
        Location::Plugin => load_key.and_then(factory_text).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "Unknown factory preset key")
        })?,
        Location::File { path } => {
            if load_key.is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "A preset file has no load key",
                ));
            }
            #[cfg(unix)]
            let path = {
                use std::os::unix::ffi::OsStrExt;
                std::ffi::OsStr::from_bytes(path.to_bytes())
            };
            #[cfg(not(unix))]
            let path = path
                .to_str()
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;

            file_text = read_text(Path::new(path))?;
            &file_text
        }
    };
    Snapshot::from_preset(
        EDIT_LIMITS,
        text,
        crate::params::NOTE_FIELDS,
        crate::params::STRING_FIELDS,
    )
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// The bytes of `path` as a `CString`, for `Location::File` (paths with inner NULs cannot be).
pub(crate) fn cstring_path(path: &Path) -> Option<CString> {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    };
    #[cfg(not(unix))]
    let bytes = path.to_str().map(str::as_bytes).map(Vec::from)?;
    CString::new(bytes).ok()
}

impl PluginPresetLoadImpl for PianoMainThread<'_> {
    fn load_from_location(
        &self,
        location: Location,
        load_key: Option<&CStr>,
    ) -> Result<(), PluginError> {
        let host_preset_load = self.host.get_extension::<HostPresetLoad>();
        match read_preset(location, load_key) {
            Ok((snapshot, _)) => {
                if let Err(error) = self.apply_snapshot(&snapshot) {
                    let error = io::Error::new(io::ErrorKind::InvalidData, error);
                    if let Some(host) = host_preset_load {
                        let message = CString::new(error.to_string().replace('\0', "\\0")).unwrap();
                        host.on_error(&self.host, location, load_key, 0, Some(&message));
                    }
                    return Err(error.into());
                }
                // This load is newer than anything the editor queued earlier: the stale GUI
                // import must not clobber it from `on_main_thread`.
                self.shared.pending_import.lock().unwrap().take();
                self.shared.import_feedback.lock().unwrap().take();
                if let Some(host) = host_preset_load {
                    host.loaded(&self.host, location, load_key);
                }
                Ok(())
            }
            Err(error) => {
                if let Some(host) = host_preset_load {
                    let message = CString::new(error.to_string().replace('\0', "\\0")).unwrap();
                    host.on_error(
                        &self.host,
                        location,
                        load_key,
                        error.raw_os_error().unwrap_or(0),
                        Some(&message),
                    );
                }
                Err(error.into())
            }
        }
    }
}

#[cfg(test)]
mod tests;
