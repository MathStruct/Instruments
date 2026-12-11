use super::*;
use instruments_piano::{
    Piano,
    params::{PARAMETERS, SharedParams},
    presets::FACTORY_PRESETS,
};

#[test]
fn every_factory_preset_parses_and_loads() {
    let plugin_model = crate::model::model().unwrap().manifest();
    let params = SharedParams::default();
    assert_eq!(FACTORY_PRESETS.len(), 4);
    for (key, name, changed) in [
        (c"default", "Default", None),
        (c"baroque-pitch", "Baroque pitch", Some((3, 415.0))),
        (c"long-sustain", "Long sustain", Some((2, 4.0))),
        (c"werckmeister-iii", "Werckmeister III", Some((7, 3.0))),
    ] {
        for cell in params.store.cells() {
            cell.set_from_gui(cell.desc().min);
        }
        let (snapshot, metadata) = read_preset::<Piano>(Location::Plugin, Some(key)).unwrap();
        assert_eq!(metadata.name, name);
        let model = snapshot.model.as_ref().unwrap();
        assert_eq!(model.name, plugin_model.name);
        assert_eq!(model.version, plugin_model.model_version);
        params.store.apply_snapshot(&snapshot);
        params.sync_recompute();
        for (cell, desc) in params.store.cells().iter().zip(PARAMETERS.entries()) {
            let expected = changed
                .filter(|(id, _)| *id == desc.id)
                .map_or(desc.default, |(_, value)| value);
            assert_eq!(cell.value(), expected, "{name}: {}", desc.name);
        }
        assert_eq!(
            params.recompute.settings().sustain,
            params.store.cells()[1].value()
        );
        assert_eq!(
            params.recompute.settings().a4_hz,
            params.store.cells()[2].value()
        );
    }
}
