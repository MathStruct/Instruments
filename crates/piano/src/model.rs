use clack_plugin::prelude::PluginError;
use instruments_model_format::piano::PianoModelV8;
pub use instruments_piano_core::model::attribution;
pub fn model() -> Result<&'static PianoModelV8, PluginError> {
    instruments_piano_core::model::model().map_err(PluginError::Message)
}
