//! Bluetooth LE MIDI 1.0 peripheral on Linux, served through BlueZ over D-Bus
//! (T-028 step 6). Pure Rust: `zbus` talks to `org.bluez`, no C D-Bus library.
//!
//! The GATT objects live under `/org/instruments/ble_midi` (exported through
//! an `ObjectManager`), the LE advertisement deliberately outside that subtree
//! at `/org/instruments/ble_midi_adv` so BlueZ's `GetManagedObjects` on the
//! application root only ever reports the GATT hierarchy.
//!
//! Each connected central gets its own `DeviceSession` (a packet decoder and
//! a MIDI input port) in [`Sessions`], shared between the D-Bus threads and
//! the disconnect watcher. Everything here runs on D-Bus or watcher threads;
//! the audio thread only ever pops from the lock-free `Input` ring buffers
//! (`midi::Midi::drain`); it never allocates, locks or performs I/O for BLE.
//! When a central disconnects (BlueZ signal, `StopNotify`, or server
//! shutdown) its `Input` is dropped, and `Midi::drain` releases only that
//! port's held notes and pedals.

use crate::{Input, Ports, ble_midi::Decoder};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};
use zbus::blocking::{MessageIterator, Proxy, connection::Builder};
use zbus::fdo::{Error, ManagedObjects, ObjectManager, Result};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};
use zbus::{MatchRule, message::Type as MessageType};

pub const MIDI_SERVICE_UUID: &str = "03b80e5a-ede8-4b33-a751-6ce34ec4c700";
pub const MIDI_CHAR_UUID: &str = "7772e5db-3868-4112-a1a9-f2669d106bf3";
const APPLICATION_PATH: &str = "/org/instruments/ble_midi";
const SERVICE_PATH: &str = "/org/instruments/ble_midi/service0";
const CHAR_PATH: &str = "/org/instruments/ble_midi/service0/char0";
const ADVERTISEMENT_PATH: &str = "/org/instruments/ble_midi_adv/adv0";
const BLUEZ: &str = "org.bluez";

/// Extracts the remote device object path from a `WriteValue` options
/// dictionary. BlueZ passes it as a D-Bus `ObjectPath` (`o`), not a `String`.
fn device_path(options: &HashMap<String, OwnedValue>) -> Result<OwnedObjectPath> {
    options
        .get("device")
        .and_then(|v| v.downcast_ref::<ObjectPath<'_>>().ok())
        .map(OwnedObjectPath::from)
        .ok_or_else(|| Error::InvalidArgs("missing or invalid device object path".into()))
}

/// One connected central: its own packet decoder and its own MIDI port, so
/// concurrent writers cannot corrupt each other's multi-packet SysEx.
struct DeviceSession {
    decoder: Decoder,
    input: Input,
}

/// The connected centrals of one [`crate::Player`]. Holds each device's
/// `Input`, so dropping a `DeviceSession` retires exactly that device's held
/// notes and pedals (the audio thread's `Midi::drain` sees the abandoned ring
/// buffer and calls `release_port` for that slot only).
pub struct Sessions {
    ports: Arc<Mutex<Ports>>,
    devices: HashMap<OwnedObjectPath, DeviceSession>,
}

impl Sessions {
    pub fn new(ports: Arc<Mutex<Ports>>) -> Self {
        Self {
            ports,
            devices: HashMap::new(),
        }
    }

    /// Decodes a BLE-MIDI packet from `device`, allocating a MIDI input port
    /// on its first packet. `Err` (never a panic) when no port is free; the
    /// free-port cap is `Ports`' own (`MAX_PORTS`).
    pub fn write(&mut self, device: OwnedObjectPath, packet: &[u8]) -> Result<()> {
        if !self.devices.contains_key(&device) {
            let mut ports = self.ports.lock().unwrap_or_else(|p| p.into_inner());
            let input = ports
                .add()
                .ok_or_else(|| Error::Failed("no free MIDI input port".into()))?;
            self.devices.insert(
                device.clone(),
                DeviceSession {
                    decoder: Decoder::new(),
                    input,
                },
            );
        }
        let session = self.devices.get_mut(&device).expect("just inserted");
        session
            .decoder
            .decode(packet, |message| session.input.send(message));
        Ok(())
    }

    /// Retires only `device`'s MIDI port: dropping its `Input` releases that
    /// central's held notes and pedals on the next render.
    pub fn disconnect(&mut self, device: &ObjectPath<'_>) {
        self.devices.remove(device);
    }

    /// Retires every central's port (BlueZ stopped the notifications, so the
    /// sessions cannot be addressed per device anymore).
    pub fn disconnect_all(&mut self) {
        self.devices.clear();
    }
}

/// `org.bluez.GattService1`: the BLE MIDI service.
struct GattService;
#[zbus::interface(name = "org.bluez.GattService1")]
impl GattService {
    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> &str {
        MIDI_SERVICE_UUID
    }
    #[zbus(property, name = "Primary")]
    fn primary(&self) -> bool {
        true
    }
}

/// `org.bluez.GattCharacteristic1`: the BLE MIDI characteristic. A central
/// (the MIDI keyboard) writes BLE-MIDI packets here.
struct GattCharacteristic {
    /// The per-device sessions are `Send` but `Input` is not `Sync`, so the
    /// interface wraps them in a `Mutex` to satisfy zbus. The lock lives on
    /// the D-Bus thread only; the audio thread never touches it.
    sessions: Arc<Mutex<Sessions>>,
    notifying: bool,
}
#[zbus::interface(name = "org.bluez.GattCharacteristic1")]
impl GattCharacteristic {
    #[zbus(property, name = "UUID")]
    fn uuid(&self) -> &str {
        MIDI_CHAR_UUID
    }
    #[zbus(property, name = "Service")]
    fn service(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(SERVICE_PATH).expect("static service path is valid")
    }
    #[zbus(property, name = "Flags")]
    fn flags(&self) -> Vec<String> {
        ["read", "write-without-response", "notify"]
            .map(str::to_owned)
            .to_vec()
    }
    #[zbus(name = "ReadValue")]
    fn read_value(&self, _options: HashMap<String, OwnedValue>) -> Result<Vec<u8>> {
        Ok(Vec::new())
    }
    #[zbus(name = "WriteValue")]
    fn write_value(&mut self, value: Vec<u8>, options: HashMap<String, OwnedValue>) -> Result<()> {
        let device = device_path(&options)?;
        self.sessions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .write(device, &value)
    }
    #[zbus(name = "StartNotify")]
    fn start_notify(&mut self) -> Result<()> {
        self.notifying = true;
        Ok(())
    }
    #[zbus(name = "StopNotify")]
    fn stop_notify(&mut self) -> Result<()> {
        self.notifying = false;
        // BlueZ stops the notifications when the last central goes away:
        // retire every session, so no held note or pedal survives it.
        self.sessions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .disconnect_all();
        Ok(())
    }
}

/// `org.bluez.LEAdvertisement1`: makes the Pi discoverable as a BLE MIDI device.
struct Advertisement {
    local_name: String,
}
#[zbus::interface(name = "org.bluez.LEAdvertisement1")]
impl Advertisement {
    #[zbus(property, name = "Type")]
    fn adv_type(&self) -> &str {
        "peripheral"
    }
    #[zbus(property, name = "ServiceUUIDs")]
    fn service_uuids(&self) -> Vec<String> {
        vec![MIDI_SERVICE_UUID.to_owned()]
    }
    #[zbus(property, name = "LocalName")]
    fn local_name(&self) -> &str {
        &self.local_name
    }
    #[zbus(property, name = "Discoverable")]
    fn discoverable(&self) -> bool {
        true
    }
    /// Disable the adapter's default 180 s discoverable timeout so phones can
    /// still find the Pi hours after startup.
    #[zbus(property, name = "DiscoverableTimeout")]
    fn discoverable_timeout(&self) -> u16 {
        0
    }
    #[zbus(name = "Release")]
    fn release(&self) {
        eprintln!("BLE MIDI: BlueZ released the advertisement");
    }
}

/// Watches BlueZ for centrals disappearing. Runs on its own D-Bus connection
/// in a lightweight thread; `Server::drop` sets the stop flag and closes the
/// connection (which unblocks the iterator), then joins, so shutdown never
/// waits on a D-Bus signal.
struct Watcher {
    stop: Arc<AtomicBool>,
    /// Handle to the watcher's own connection: `Connection::close` ends the
    /// blocking `MessageIterator` immediately.
    connection: Option<zbus::blocking::Connection>,
    handle: Option<JoinHandle<()>>,
}
impl Watcher {
    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(connection) = self.connection.take() {
            let _ = connection.close();
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The BlueZ signals that mean "a central is gone": either its
/// `org.bluez.Device1` `Connected` property flipped to false, or the whole
/// `org.bluez.Device1` interface was removed. The device's held notes and
/// pedals retire only through `Sessions::disconnect`.
fn handle_disconnect_signal(message: &zbus::message::Message, sessions: &Mutex<Sessions>) {
    let header = message.header();
    match (
        header.interface().map(zbus::names::InterfaceName::as_str),
        header.member().map(zbus::names::MemberName::as_str),
    ) {
        (Some("org.freedesktop.DBus.Properties"), Some("PropertiesChanged")) => {
            let properties: std::result::Result<
                (String, HashMap<String, OwnedValue>, Vec<String>),
                _,
            > = message.body().deserialize();
            let Ok((interface, changed, _invalidated)) = properties else {
                return;
            };
            if interface != "org.bluez.Device1" {
                return;
            }
            let disconnected = changed
                .get("Connected")
                .and_then(|v| v.downcast_ref::<bool>().ok())
                == Some(false);
            if disconnected && let Some(path) = header.path() {
                sessions
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .disconnect(path);
            }
        }
        (Some("org.freedesktop.DBus.ObjectManager"), Some("InterfacesRemoved")) => {
            let removed_interfaces: std::result::Result<(OwnedObjectPath, Vec<String>), _> =
                message.body().deserialize();
            let Ok((removed, interfaces)) = removed_interfaces else {
                return;
            };
            if interfaces.iter().any(|i| i == "org.bluez.Device1") {
                sessions
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .disconnect(&removed);
            }
        }
        _ => {}
    }
}

fn spawn_disconnect_watcher(sessions: Arc<Mutex<Sessions>>) -> Watcher {
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    let handle = std::thread::Builder::new()
        .name("ble-midi-disconnect".into())
        .spawn(move || {
            let Ok(connection) = zbus::blocking::Connection::system() else {
                let _ = sender.send(None);
                return;
            };
            let rule = MatchRule::builder()
                .msg_type(MessageType::Signal)
                .sender(BLUEZ)
                .expect("static sender is a valid bus name")
                .build();
            let Ok(iter) = MessageIterator::for_match_rule(rule, &connection, None) else {
                let _ = sender.send(None);
                return;
            };
            if sender.send(Some(connection.clone())).is_err() {
                return; // the server is gone already; nothing to watch for
            }
            // The iterator ends (or errors) once the connection closes, so
            // `Server::drop` can always unblock and join this thread.
            for message in iter {
                if thread_stop.load(Ordering::Relaxed) {
                    return;
                }
                if let Ok(message) = message {
                    handle_disconnect_signal(&message, &sessions);
                }
            }
        })
        .expect("spawning the BLE disconnect watcher never fails");
    let connection = receiver.recv().ok().flatten();
    Watcher {
        stop,
        connection,
        handle: Some(handle),
    }
}

/// A running BLE MIDI peripheral: holds the D-Bus connection (and with it the
/// GATT objects, the advertisement and the per-device MIDI inputs). Dropping
/// it unregisters both with BlueZ, closes the watcher's connection, and
/// closes this connection, which drops every `Input` and retires the MIDI
/// ports cleanly.
pub struct Server {
    connection: zbus::blocking::Connection,
    adapter: OwnedObjectPath,
    application: OwnedObjectPath,
    advertisement: OwnedObjectPath,
    watcher: Watcher,
}
impl Server {
    pub fn adapter(&self) -> &str {
        self.adapter.as_str()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        // Best effort: BlueZ or the whole bus may already be gone. Each call
        // passes the single `o` argument BlueZ expects.
        for (interface, method, path) in [
            (
                "org.bluez.LEAdvertisingManager1",
                "UnregisterAdvertisement",
                &self.advertisement,
            ),
            (
                "org.bluez.GattManager1",
                "UnregisterApplication",
                &self.application,
            ),
        ] {
            let _ = Proxy::new(&self.connection, BLUEZ, self.adapter.as_str(), interface)
                .and_then(|proxy| proxy.call::<_, _, ()>(method, &(path,)));
        }
        // Stop the watcher before closing the main connection, so it cannot
        // observe the teardown as disconnects of still-live centrals.
        self.watcher.stop();
    }
}

/// Picks the adapter to register on: a `GattManager1` + `LEAdvertisingManager1`
/// object whose `Adapter1` is powered, preferring powered ones.
fn select_adapter(objects: &ManagedObjects) -> std::result::Result<OwnedObjectPath, String> {
    let mut any_adapter = None;
    for (path, interfaces) in objects {
        let has = |name: &str| interfaces.keys().any(|k| k.as_str() == name);
        if !has("org.bluez.GattManager1") || !has("org.bluez.LEAdvertisingManager1") {
            continue;
        }
        let powered = interfaces
            .get("org.bluez.Adapter1")
            .and_then(|props| props.get("Powered"))
            .and_then(|v| v.downcast_ref::<bool>().ok());
        if powered == Some(true) {
            return Ok(path.clone());
        }
        any_adapter.get_or_insert(path.clone());
    }
    match any_adapter {
        Some(path) => Err(format!(
            "Bluetooth adapter {path} is powered off; run scripts/pi-ble-midi.sh setup"
        )),
        None => Err("no BlueZ adapter with GattManager1 and LEAdvertisingManager1 found".into()),
    }
}

fn find_adapter(
    connection: &zbus::blocking::Connection,
) -> std::result::Result<OwnedObjectPath, String> {
    let reply = connection
        .call_method(
            Some(BLUEZ),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .map_err(|e| format!("BlueZ is not answering on the system bus: {e}"))?;
    let objects: ManagedObjects = reply
        .body()
        .deserialize()
        .map_err(|e| format!("cannot parse BlueZ GetManagedObjects: {e}"))?;
    select_adapter(&objects)
}

/// Starts advertising `name` as a BLE MIDI peripheral and routes decoded MIDI
/// from every connected central into its own input port of `ports`. Runs
/// entirely on D-Bus or watcher threads; the audio thread only reads the ring
/// buffers.
///
/// On failure nothing is left behind (the GATT objects and the sessions are
/// dropped with the connection), so the caller can keep running without BLE.
pub fn start(
    ports: Arc<Mutex<Ports>>,
    name: &str,
) -> std::result::Result<Server, Box<dyn std::error::Error + Send + Sync>> {
    let sessions = Arc::new(Mutex::new(Sessions::new(ports)));
    let application = OwnedObjectPath::try_from(APPLICATION_PATH)?;
    let advertisement = OwnedObjectPath::try_from(ADVERTISEMENT_PATH)?;
    // The advertisement must not sit below APPLICATION_PATH, or the
    // ObjectManager would export it as a GATT object. Populate the GATT
    // subtree first: registering the ObjectManager last emits one clean
    // InterfacesAdded burst.
    let connection = Builder::system()?
        .serve_at(SERVICE_PATH, GattService)?
        .serve_at(
            CHAR_PATH,
            GattCharacteristic {
                sessions: sessions.clone(),
                notifying: false,
            },
        )?
        .serve_at(
            ADVERTISEMENT_PATH,
            Advertisement {
                local_name: name.to_owned(),
            },
        )?
        .serve_at(APPLICATION_PATH, ObjectManager)?
        .build()?;
    let adapter = find_adapter(&connection)?;
    {
        // The proxies borrow the adapter path; keep them (and their borrows)
        // inside this block so the Server can own the adapter afterwards.
        let gatt = Proxy::new(
            &connection,
            BLUEZ,
            adapter.as_str(),
            "org.bluez.GattManager1",
        )?;
        gatt.call::<_, _, ()>(
            "RegisterApplication",
            &(&application, HashMap::<String, OwnedValue>::new()),
        )?;
        let advertising = Proxy::new(
            &connection,
            BLUEZ,
            adapter.as_str(),
            "org.bluez.LEAdvertisingManager1",
        )
        .and_then(|p| {
            p.call::<_, _, ()>(
                "RegisterAdvertisement",
                &(&advertisement, HashMap::<String, OwnedValue>::new()),
            )
        });
        if let Err(error) = advertising {
            // Undo RegisterApplication before failing: the caller treats BLE
            // as optional and must not leave half a peripheral behind.
            let _ = gatt.call::<_, _, ()>("UnregisterApplication", &(&application,));
            return Err(error.into());
        }
    }
    let watcher = spawn_disconnect_watcher(sessions);
    Ok(Server {
        connection,
        adapter,
        application,
        advertisement,
        watcher,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::names::OwnedInterfaceName;

    fn adapter_objects(powered: Option<bool>) -> ManagedObjects {
        let mut adapter = HashMap::new();
        if let Some(powered) = powered {
            adapter.insert("Powered".to_owned(), OwnedValue::from(powered));
        }
        let mut interfaces = HashMap::new();
        interfaces.insert(
            OwnedInterfaceName::try_from("org.bluez.Adapter1").unwrap(),
            adapter,
        );
        interfaces.insert(
            OwnedInterfaceName::try_from("org.bluez.GattManager1").unwrap(),
            HashMap::new(),
        );
        interfaces.insert(
            OwnedInterfaceName::try_from("org.bluez.LEAdvertisingManager1").unwrap(),
            HashMap::new(),
        );
        let mut objects = ManagedObjects::new();
        objects.insert(
            OwnedObjectPath::try_from("/org/bluez/hci0").unwrap(),
            interfaces,
        );
        objects
    }

    #[test]
    fn prefers_a_powered_adapter_and_explains_a_powered_off_one() {
        let adapter = select_adapter(&adapter_objects(Some(true))).unwrap();
        assert_eq!(adapter.as_str(), "/org/bluez/hci0");
        let error = select_adapter(&adapter_objects(Some(false))).unwrap_err();
        assert!(error.contains("/org/bluez/hci0"));
        assert!(error.contains("powered off"));
        assert!(error.contains("pi-ble-midi.sh"));
        assert!(select_adapter(&adapter_objects(None)).is_err());
        assert!(
            select_adapter(&ManagedObjects::new())
                .unwrap_err()
                .contains("no BlueZ adapter")
        );
    }

    #[test]
    fn advertisement_disables_discoverable_timeout() {
        let adv = Advertisement {
            local_name: "Instruments".into(),
        };
        assert!(adv.discoverable());
        assert_eq!(adv.discoverable_timeout(), 0);
    }

    #[test]
    fn device_option_requires_an_object_path() {
        let mut options = HashMap::new();
        // A missing key is rejected with InvalidArgs.
        assert!(matches!(device_path(&options), Err(Error::InvalidArgs(_))));
        // A D-Bus String is not an ObjectPath: rejected with InvalidArgs.
        options.insert(
            "device".to_owned(),
            OwnedValue::from(zbus::zvariant::Str::from(
                "/org/bluez/hci0/dev_11_22_33_44_55_66",
            )),
        );
        assert!(matches!(device_path(&options), Err(Error::InvalidArgs(_))));
        // The real BlueZ encoding, an ObjectPath value, extracts cleanly.
        options.insert(
            "device".to_owned(),
            OwnedValue::from(
                ObjectPath::try_from("/org/bluez/hci0/dev_11_22_33_44_55_66").unwrap(),
            ),
        );
        assert_eq!(
            device_path(&options).unwrap().as_str(),
            "/org/bluez/hci0/dev_11_22_33_44_55_66"
        );
    }

    #[test]
    fn unregister_arguments_are_bare_object_paths() {
        // BlueZ expects one `o` argument from both Unregister calls; an
        // ObjectPath must carry the D-Bus signature `o`, not `(s)` or `(o,())`.
        assert_eq!(<OwnedObjectPath as zbus::zvariant::Type>::SIGNATURE, "o");
        let path = OwnedObjectPath::try_from(ADVERTISEMENT_PATH).unwrap();
        let call =
            zbus::message::Message::method_call("/org/bluez/hci0", "UnregisterAdvertisement")
                .unwrap()
                .build(&(&path,))
                .unwrap();
        assert_eq!(call.body().signature().to_string(), "o");
    }

    #[test]
    fn disconnect_releases_only_the_disconnected_central() {
        use crate::Player;
        use instruments_params::midi_map::MidiMap;
        use instruments_piano::{Piano, model::model, params::SharedParams};

        let (mut player, ports) = Player::with_midi_map(
            Piano::from_model(model().unwrap(), SharedParams::default()),
            48000,
            64,
            1,
            0,
            &MidiMap::new(),
        )
        .unwrap();
        let mut sessions = Sessions::new(Arc::new(Mutex::new(ports)));
        let dev_a = OwnedObjectPath::try_from("/org/bluez/hci0/dev_aa").unwrap();
        let dev_b = OwnedObjectPath::try_from("/org/bluez/hci0/dev_bb").unwrap();
        sessions
            .write(dev_a.clone(), &[0x80, 0x81, 0x90, 60, 100])
            .unwrap();
        sessions
            .write(dev_a.clone(), &[0x80, 0x81, 0xB0, 64, 127])
            .unwrap(); // sustain pedal
        sessions
            .write(dev_b.clone(), &[0x80, 0x81, 0x90, 64, 100])
            .unwrap();
        sessions
            .write(dev_b.clone(), &[0x80, 0x81, 0xB0, 67, 127])
            .unwrap(); // soft pedal
        player.render(&mut [], 2);
        fn held(player: &crate::Player<Piano>, key: u8) -> bool {
            player
                .slot
                .engine()
                .key_states()
                .nth(usize::from(key - 21))
                .unwrap()
                .held
        }
        assert!(held(&player, 60) && held(&player, 64));
        assert_eq!(player.slot.engine().pedals().sustain, 1.);
        assert_eq!(player.slot.engine().pedals().soft, 1.);
        // Central A walks out of range: only its note and pedal retire.
        sessions.disconnect(&dev_a);
        player.render(&mut [], 2);
        assert!(!held(&player, 60) && held(&player, 64));
        assert_eq!(player.slot.engine().pedals().sustain, 0.);
        assert_eq!(player.slot.engine().pedals().soft, 1.);
        // BlueZ stops the notifications: everything retires.
        sessions.disconnect_all();
        player.render(&mut [], 2);
        assert!(!held(&player, 64));
        assert_eq!(player.slot.engine().pedals().soft, 0.);
    }

    #[test]
    fn write_fails_cleanly_when_no_midi_port_is_free() {
        use crate::MAX_PORTS;
        use crate::Player;
        use instruments_params::midi_map::MidiMap;
        use instruments_piano::{Piano, model::model, params::SharedParams};

        let (player, ports) = Player::with_midi_map(
            Piano::from_model(model().unwrap(), SharedParams::default()),
            48000,
            64,
            1,
            0,
            &MidiMap::new(),
        )
        .unwrap();
        drop(player);
        let ports = Arc::new(Mutex::new(ports));
        let mut sessions = Sessions::new(ports);
        // Exhaust every port, then one more device cannot join.
        for n in 0..MAX_PORTS {
            let device = OwnedObjectPath::try_from(format!("/org/bluez/hci0/dev_{n:02}")).unwrap();
            sessions
                .write(device, &[0x80, 0x81, 0x90, 60, 100])
                .unwrap();
        }
        let extra = OwnedObjectPath::try_from("/org/bluez/hci0/dev_ff").unwrap();
        assert!(matches!(
            sessions.write(extra, &[0x80, 0x81, 0x90, 60, 100]),
            Err(Error::Failed(_))
        ));
    }
}
