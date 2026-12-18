use instruments_standalone::{Input, Ports};
use midir::{MidiInput, MidiInputConnection};
use std::collections::{HashMap, HashSet};

const CLIENT: &str = "instruments-standalone";
pub fn list() {
    match MidiInput::new(CLIENT) {
        Ok(input) => {
            let ports = input.ports();
            if ports.is_empty() {
                println!("MIDI inputs: none");
            }
            for p in ports {
                println!(
                    "MIDI input: {} ({})",
                    input.port_name(&p).unwrap_or_default(),
                    p.id()
                );
            }
        }
        Err(e) => println!("MIDI inputs unavailable: {e}"),
    }
}

/// The MIDI inputs one could connect to now (not ALSA's *Midi Through*, not this app), for
/// *Setup*.
pub fn port_names() -> Vec<String> {
    MidiInput::new(CLIENT)
        .map(|input| {
            input
                .ports()
                .iter()
                .filter_map(|p| input.port_name(p).ok())
                .filter(|name| matches_port(name, None))
                .collect()
        })
        .unwrap_or_default()
}

fn matches_port(name: &str, filter: Option<&str>) -> bool {
    if let Some(text) = filter.filter(|v| !v.is_empty()) {
        return name.to_lowercase().contains(&text.to_lowercase());
    }
    !name.starts_with("Midi Through") && !name.starts_with(CLIENT)
}

/// Whether this program is still subscribed to the ALSA port `id` (`client:port`). A keyboard
/// that was unplugged and came back between two scans has the same id but not the
/// subscription. Anything unknown counts as subscribed.
#[cfg(target_os = "linux")]
fn is_subscribed(id: &str) -> bool {
    use alsa::seq::{Addr, PortSubscribeIter, QuerySubsType, Seq};
    let (Ok(addr), Ok(seq)) = (id.parse::<Addr>(), Seq::open(None, None, true)) else {
        return true;
    };
    PortSubscribeIter::new(&seq, addr, QuerySubsType::READ).any(|subscription| {
        seq.get_any_client_info(subscription.get_dest().client)
            .is_ok_and(|client| client.get_name().is_ok_and(|name| name == CLIENT))
    })
}
#[cfg(not(target_os = "linux"))]
fn is_subscribed(_: &str) -> bool {
    true
}

#[derive(Default)]
pub struct Connections {
    active: HashMap<String, (String, MidiInputConnection<Input>)>,
    excess: HashSet<String>,
    unavailable: bool,
}
impl Connections {
    /// The names of the connected inputs.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = self.active.values().map(|(name, _)| name.clone()).collect();
        names.sort();
        names
    }
    /// Disconnects every input; the next [`Self::scan`] connects what its filter allows.
    pub fn clear(&mut self) {
        for (_, (name, _)) in self.active.drain() {
            eprintln!("MIDI disconnected: {name}");
        }
        self.excess.clear();
    }
    pub fn scan(&mut self, ports: &mut Ports, filter: Option<&str>) {
        ports.collect_retired();
        let input = match MidiInput::new(CLIENT) {
            Ok(input) => {
                self.unavailable = false;
                input
            }
            Err(e) => {
                if !self.unavailable {
                    eprintln!("MIDI inputs unavailable: {e}");
                    self.unavailable = true;
                }
                self.active.retain(|_, (name, _)| {
                    eprintln!("MIDI disconnected: {name}");
                    false
                });
                self.excess.clear();
                return;
            }
        };
        let available: Vec<_> = input
            .ports()
            .into_iter()
            .filter_map(|p| {
                let name = input.port_name(&p).ok()?;
                matches_port(&name, filter).then(|| (p.id(), p, name))
            })
            .collect();
        self.active.retain(|id, (name, _)| {
            let present = available.iter().any(|(i, _, _)| i == id) && is_subscribed(id);
            if !present {
                eprintln!("MIDI disconnected: {name}");
            }
            present
        });
        self.excess
            .retain(|id| available.iter().any(|(i, _, _)| i == id));
        for (id, p, name) in available {
            if self.active.contains_key(&id) {
                continue;
            }
            let Some(sender) = ports.add() else {
                if self.active.len() == instruments_standalone::MAX_PORTS && self.excess.insert(id)
                {
                    eprintln!("MIDI input limit reached, ignoring {name}");
                }
                continue;
            };
            let connection = MidiInput::new(CLIENT)
                .map_err(|e| e.to_string())
                .and_then(|i| {
                    i.connect(&p, CLIENT, |_, bytes, input| input.send(bytes), sender)
                        .map_err(|e| e.to_string())
                });
            match connection {
                Ok(c) => {
                    eprintln!("MIDI connected: {name}");
                    self.excess.remove(&id);
                    self.active.insert(id, (name, c));
                }
                Err(e) => eprintln!("MIDI {name}: {e}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn port_filters() {
        for name in ["Midi Through:0", "instruments-standalone:input"] {
            assert!(!matches_port(name, None));
            assert!(matches_port(name, Some(&name.to_uppercase())));
        }
        assert!(matches_port("USB keys", None));
        assert!(matches_port("USB keys", Some("KeY")));
        assert!(!matches_port("USB keys", Some("synth")));
    }
}
