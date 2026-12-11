use std::ffi::CStr;

use clack_extensions::preset_discovery::prelude::*;
use clack_plugin::entry::prelude::*;
use clack_plugin::prelude::*;

use crate::{InstrumentPlugin, gui::Editor, presets::PresetRegistration};

pub(crate) struct Registration {
    descriptor: PluginDescriptor,
    create: for<'a> fn(HostInfo<'a>, &'a PluginDescriptor) -> PluginInstance<'a>,
    presets: PresetRegistration,
}

impl Registration {
    pub(crate) fn of<I: Editor>() -> Self {
        Self {
            descriptor: InstrumentPlugin::<I>::get_descriptor(),
            create: |host, descriptor| {
                PluginInstance::new::<InstrumentPlugin<I>>(
                    host,
                    descriptor,
                    InstrumentPlugin::<I>::new_shared,
                    InstrumentPlugin::<I>::new_main_thread,
                )
            },
            presets: PresetRegistration::of::<I>(),
        }
    }
}

pub(crate) struct Factories {
    plugins: PluginFactoryWrapper<Plugins>,
    presets: PresetDiscoveryFactoryWrapper<Presets>,
}

impl Factories {
    pub(crate) fn new(registrations: impl IntoIterator<Item = Registration>) -> Self {
        let (plugins, presets) = registrations
            .into_iter()
            .map(|r| ((r.descriptor, r.create), r.presets))
            .unzip();
        Self {
            plugins: PluginFactoryWrapper::new(Plugins(plugins)),
            presets: PresetDiscoveryFactoryWrapper::new(Presets(presets)),
        }
    }

    pub(crate) fn declare<'a>(&'a self, builder: &mut EntryFactories<'a>) {
        builder.register_factory(&self.plugins);
        builder.register_factory(&self.presets);
    }
}

type CreatePlugin = for<'a> fn(HostInfo<'a>, &'a PluginDescriptor) -> PluginInstance<'a>;
struct Plugins(Vec<(PluginDescriptor, CreatePlugin)>);

impl PluginFactoryImpl for Plugins {
    fn plugin_count(&self) -> u32 {
        self.0.len() as u32
    }

    fn plugin_descriptor(&self, index: u32) -> Option<&PluginDescriptor> {
        self.0.get(index as usize).map(|(descriptor, _)| descriptor)
    }

    fn create_plugin<'a>(
        &'a self,
        host_info: HostInfo<'a>,
        plugin_id: &CStr,
    ) -> Option<PluginInstance<'a>> {
        let (descriptor, create) = self.0.iter().find(|(d, _)| d.id() == Some(plugin_id))?;
        Some(create(host_info, descriptor))
    }
}

struct Presets(Vec<PresetRegistration>);

impl PresetDiscoveryFactoryImpl for Presets {
    fn provider_count(&self) -> u32 {
        self.0.len() as u32
    }

    fn provider_descriptor(&self, index: u32) -> Option<&ProviderDescriptor> {
        self.0.get(index as usize).map(|r| &r.descriptor)
    }

    fn create_provider<'a>(
        &'a self,
        host: IndexerInfo<'a>,
        id: &CStr,
    ) -> Option<ProviderInstance<'a>> {
        let registration = self.0.iter().find(|r| r.descriptor.id() == Some(id))?;
        Some((registration.create)(host, &registration.descriptor))
    }
}

#[cfg(test)]
pub(crate) mod tests;
