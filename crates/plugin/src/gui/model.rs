use clack_plugin::prelude::PluginError;
pub use instruments_piano::model::attribution;
use instruments_piano::model_file::PianoModelV8;
pub fn model() -> Result<&'static PianoModelV8, PluginError> {
    instruments_piano::model::model().map_err(PluginError::Message)
}
