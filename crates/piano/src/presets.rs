//! CLAP discovery and loading of factory and user presets.

use std::env;
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{self, Read};
use std::path::PathBuf;

use clack_extensions::preset_discovery::prelude::*;
use clack_plugin::prelude::*;
use instruments_params::{PresetMetadata, Snapshot};

use crate::{PLUGIN_ID, PianoMainThread};

const FACTORY_PRESETS: &[(&CStr, &str)] = &[
    (c"default", include_str!("../presets/default.inpiano")),
    (
        c"baroque-pitch",
        include_str!("../presets/baroque-pitch.inpiano"),
    ),
    (
        c"long-sustain",
        include_str!("../presets/long-sustain.inpiano"),
    ),
    (
        c"werckmeister-iii",
        include_str!("../presets/werckmeister-iii.inpiano"),
    ),
];

pub(crate) struct PianoPresetFactory(ProviderDescriptor);

impl PianoPresetFactory {
    pub(crate) fn new() -> Self {
        Self(
            ProviderDescriptor::new(
                "io.github.danielboigk.instruments.piano.presets",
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

fn user_preset_directory() -> Option<PathBuf> {
    Some(
        data_directory()?
            .join("Instruments")
            .join("Piano")
            .join("Presets"),
    )
}

/// The user's data directory: `%APPDATA%`, `~/Library/Application Support` or
/// `$XDG_DATA_HOME` (the XDG default when it is unset, empty or relative).
pub(crate) fn data_directory() -> Option<PathBuf> {
    let path_var = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let data = if cfg!(target_os = "windows") {
        path_var("APPDATA")
    } else if cfg!(target_os = "macos") {
        path_var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        path_var("XDG_DATA_HOME").or_else(|| path_var("HOME").map(|home| home.join(".local/share")))
    }?;
    Some(data)
}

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
        Location::Plugin => FACTORY_PRESETS
            .iter()
            .find_map(|&(key, text)| (load_key == Some(key)).then_some(text))
            .ok_or_else(|| {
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

            let mut text = String::new();
            File::open(path)?
                .take((Snapshot::MAX_PRESET_BYTES + 1) as u64)
                .read_to_string(&mut text)?;
            file_text = text;
            &file_text
        }
    };
    Snapshot::from_preset(
        text,
        crate::params::NOTE_FIELDS,
        crate::params::STRING_FIELDS,
    )
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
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
