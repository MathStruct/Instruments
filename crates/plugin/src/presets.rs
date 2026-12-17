//! CLAP discovery and loading of factory and user presets.

use clack_extensions::preset_discovery::prelude::*;
use clack_plugin::prelude::*;
use instruments_instrument::{
    Instrument,
    presets::{factory_text, parse, read_text, user_preset_directory},
};
use instruments_params::{PresetMetadata, Snapshot};
use std::ffi::{CStr, CString};
use std::io;
use std::path::Path;

use crate::{InstrumentMainThread, gui::Editor, plugin_id, plugin_name};

pub(crate) struct PresetRegistration {
    pub(crate) descriptor: ProviderDescriptor,
    pub(crate) create: for<'a> fn(IndexerInfo<'a>, &'a ProviderDescriptor) -> ProviderInstance<'a>,
}

impl PresetRegistration {
    pub(crate) fn of<I: Instrument>() -> Self {
        Self {
            descriptor: ProviderDescriptor::new(
                &format!("{}.presets", plugin_id::<I>()),
                &format!("{} Presets", plugin_name::<I>()),
            )
            .with_vendor("Instruments"),
            create: |host, descriptor| {
                ProviderInstance::new(host, descriptor, PresetProvider::<I>::new)
            },
        }
    }
}

struct PresetProvider<I>(std::marker::PhantomData<I>);

impl<I: Instrument> PresetProvider<I> {
    fn new(mut indexer: Indexer) -> Result<Self, PluginError> {
        let name = plugin_name::<I>();
        let extension = CString::new(I::INFO.preset_extension)?;
        indexer.declare_filetype(FileType {
            name: &CString::new(format!("{name} Preset"))?,
            description: None,
            file_extension: Some(&extension),
        })?;
        indexer.declare_location(LocationInfo {
            name: &CString::new(format!("{name} Factory Presets"))?,
            flags: Flags::IS_FACTORY_CONTENT,
            location: Location::Plugin,
        })?;
        // Hosts crawl declared directories. A user may never have created this one.
        if let Some(directory) =
            user_preset_directory(&I::INFO).filter(|directory| directory.is_dir())
        {
            let path = CString::new(directory.as_os_str().as_encoded_bytes())?;
            indexer.declare_location(LocationInfo {
                name: &CString::new(format!("{name} User Presets"))?,
                flags: Flags::IS_USER_CONTENT,
                location: Location::File { path: &path },
            })?;
        }
        Ok(Self(std::marker::PhantomData))
    }
}

impl<I: Instrument> ProviderImpl<'_> for PresetProvider<I> {
    fn get_metadata(
        &mut self,
        location: Location,
        receiver: &mut MetadataReceiver,
    ) -> Result<(), PluginError> {
        match location {
            Location::Plugin => {
                for &(key, text) in I::INFO.factory_presets {
                    let (_, metadata) = parse::<I>(text)?;
                    report_metadata::<I>(receiver, metadata, Some(key))?;
                }
            }
            Location::File { .. } => {
                let (_, metadata) = read_preset::<I>(location, None)?;
                report_metadata::<I>(receiver, metadata, None)?;
            }
        }
        Ok(())
    }
}

fn report_metadata<I: Instrument>(
    receiver: &mut MetadataReceiver,
    metadata: PresetMetadata,
    load_key: Option<&CStr>,
) -> Result<(), PluginError> {
    let id = CString::new(plugin_id::<I>()).unwrap();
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

fn read_preset<I: Instrument>(
    location: Location,
    load_key: Option<&CStr>,
) -> io::Result<(Snapshot, PresetMetadata)> {
    let file_text;
    let text = match location {
        Location::Plugin => load_key
            .and_then(|key| factory_text(&I::INFO, key))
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

            file_text = read_text(Path::new(path))?;
            &file_text
        }
    };
    parse::<I>(text).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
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

impl<I: Editor> PluginPresetLoadImpl for InstrumentMainThread<'_, I> {
    fn load_from_location(
        &self,
        location: Location,
        load_key: Option<&CStr>,
    ) -> Result<(), PluginError> {
        let host_preset_load = self.host.get_extension::<HostPresetLoad>();
        match read_preset::<I>(location, load_key) {
            Ok((mut snapshot, _)) => {
                // A factory preset changes settings, not the player's choice of model.
                if matches!(location, Location::Plugin) {
                    snapshot.model = None;
                }
                if let Err(error) = self.apply_snapshot(&snapshot, false) {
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
