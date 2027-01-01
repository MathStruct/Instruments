use axum::extract::ConnectInfo;
use futures_util::{SinkExt, StreamExt};
use instruments_electric_piano::ElectricPiano;
use instruments_instrument::Instrument;
use instruments_params::midi_map::{Mapping, MidiMap, Source};
use instruments_piano::{Piano, params::*};
use instruments_remote_protocol::{
    ClientMessage as C, NoteEditWire, ParamSpec, ServerMessage as S, StringEditWire,
};
use instruments_standalone::{Player, Ports, RemoteInstrument, settings::Web, web};
use std::{
    io,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex, atomic::Ordering::Relaxed},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream},
    sync::mpsc,
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    WebSocketStream, client_async,
    tungstenite::{Message, client::IntoClientRequest},
};

// The same HTTP/1 upgrade and WS framing also run in socket-restricted test environments.
struct Memory(mpsc::Receiver<DuplexStream>);
impl axum::serve::Listener for Memory {
    type Io = DuplexStream;
    type Addr = SocketAddr;
    async fn accept(&mut self) -> (DuplexStream, SocketAddr) {
        let Some(io) = self.0.recv().await else {
            return std::future::pending().await;
        };
        (io, self.local_addr().unwrap())
    }
    fn local_addr(&self) -> io::Result<SocketAddr> {
        Ok("127.0.0.1:8080".parse().unwrap())
    }
}
trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}
type Io = Box<dyn Stream>;
type Ws = WebSocketStream<Io>;
enum Transport {
    Tcp(web::WebServer),
    Memory(mpsc::Sender<DuplexStream>),
}
struct Rig<I: RemoteInstrument = Piano> {
    player: Player<I>,
    ports: Arc<Mutex<Ports>>,
    transport: Transport,
}
impl Rig {
    fn new(dir: Option<PathBuf>) -> Self {
        Self::with_instrument(dir, Piano::new().unwrap())
    }
}
impl<I: RemoteInstrument> Rig<I> {
    fn with_instrument(dir: Option<PathBuf>, instrument: I) -> Self {
        let map = MidiMap::from([(GAIN_ID, Mapping::new(Source::Cc(11), 2))]);
        let (player, ports) = Player::with_midi_map(instrument, 48000, 64, 1, 0, &map).unwrap();
        Self::with_player(dir, player, ports)
    }
    fn with_player(dir: Option<PathBuf>, player: Player<I>, ports: Ports) -> Self {
        let ports = Arc::new(Mutex::new(ports));
        let web = Web {
            bind: "127.0.0.1:0".into(),
            pairing_code: Some("123456".into()),
            dir,
            ..Default::default()
        };
        let transport = match web::start(&web, &player, ports.clone()) {
            Ok(server) => Transport::Tcp(server),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                eprintln!("TCP unavailable ({e}), exercising axum over duplex streams");
                let (tx, rx) = mpsc::channel(16);
                let listener = Memory(rx);
                let (router, poll, _) = web::router(&web, &player, ports.clone()).unwrap();
                let addr: SocketAddr = "127.0.0.1:8080".parse().unwrap();
                tokio::spawn(poll);
                tokio::spawn(async move {
                    axum::serve(listener, router.layer(axum::Extension(ConnectInfo(addr))))
                        .await
                        .unwrap()
                });
                Transport::Memory(tx)
            }
            Err(e) => panic!("{e}"),
        };
        Self {
            player,
            ports,
            transport,
        }
    }
    async fn stream(&self) -> Io {
        match &self.transport {
            Transport::Tcp(s) => {
                Box::new(tokio::net::TcpStream::connect(s.local_addr).await.unwrap())
            }
            Transport::Memory(tx) => {
                let (a, b) = tokio::io::duplex(8192);
                tx.send(a).await.unwrap();
                Box::new(b)
            }
        }
    }
    async fn connect(&self) -> (Ws, S) {
        let (mut ws, _) = client_async("ws://localhost/ws", self.stream().await)
            .await
            .unwrap();
        let hello = read(&mut ws).await;
        assert!(matches!(hello, S::Hello { paired: false, .. }));
        (ws, hello)
    }
    async fn get(&self, path: &str, encoding: &str) -> (String, Vec<u8>) {
        let mut stream = self.stream().await;
        stream.write_all(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nAccept-Encoding: {encoding}\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut data = vec![];
        timeout(Duration::from_secs(5), stream.read_to_end(&mut data))
            .await
            .unwrap()
            .unwrap();
        let end = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (
            String::from_utf8_lossy(&data[..end]).to_lowercase(),
            data[end + 4..].to_vec(),
        )
    }
    fn render(&mut self) -> bool {
        let mut out = [0.; 2048];
        self.player.render(&mut out, 2);
        out.iter().any(|&v| v != 0.)
    }
}
async fn send(ws: &mut Ws, msg: C) {
    ws.send(Message::Text(serde_json::to_string(&msg).unwrap().into()))
        .await
        .unwrap();
}
async fn read(ws: &mut Ws) -> S {
    let frame = timeout(Duration::from_secs(4), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    serde_json::from_str(frame.to_text().unwrap()).unwrap()
}
async fn reply(ws: &mut Ws) -> S {
    loop {
        let msg = read(ws).await;
        if !matches!(msg, S::Telemetry { .. }) {
            return msg;
        }
    }
}
async fn pair(ws: &mut Ws, code: &str) -> bool {
    send(ws, C::Pair { code: code.into() }).await;
    let S::Paired { ok, .. } = reply(ws).await else {
        panic!()
    };
    if ok {
        // Pairing reveals what was withheld.
        assert!(matches!(reply(ws).await, S::ModelsChanged { .. }));
    }
    ok
}
async fn text(ws: &mut Ws) -> String {
    let frame = timeout(Duration::from_secs(4), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    frame.to_text().unwrap().to_owned()
}

#[test]
fn the_title_tells_model_variants_apart() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5-physical-pulse/2026-12-14");
    let piano = Piano::with_model_directory(&path).unwrap();
    assert!(piano.title().contains("salamander-c5-physical-pulse"));
}

#[tokio::test]
async fn unpaired_clients_see_no_filesystem_paths() {
    let rig = Rig::new(None);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano")
        .canonicalize()
        .unwrap();
    let catalog = instruments_instrument::ModelCatalog::scan::<Piano>(
        std::slice::from_ref(&root),
        &[root.join("no-such-model")],
    );
    assert!(!catalog.warnings.is_empty());
    let manager = rig.player.model_manager.clone();
    manager.replace_catalog(catalog);
    let (mut ws, _) = client_async("ws://localhost/ws", rig.stream().await)
        .await
        .unwrap();
    let hello = text(&mut ws).await;
    // Any change of the list is broadcast to everyone.
    manager.set_ab_slots(None, None);
    // Wait for this change in particular, so that nothing is left queued.
    let broadcast = loop {
        let json = text(&mut ws).await;
        if matches!(serde_json::from_str::<S>(&json).unwrap(),
            S::ModelsChanged { models, .. } if models.slot_a.is_none() && models.slot_b.is_none())
        {
            break json;
        }
    };
    let root = root.to_str().unwrap();
    for json in [&hello, &broadcast] {
        for leak in [root, "path:", "no-such-model", "Instruments/models"] {
            assert!(!json.contains(leak), "{leak}: {json}");
        }
    }
    send(
        &mut ws,
        C::Pair {
            code: "123456".into(),
        },
    )
    .await;
    assert!(matches!(reply(&mut ws).await, S::Paired { ok: true, .. }));
    let S::ModelsChanged { models, .. } = reply(&mut ws).await else {
        panic!()
    };
    assert!(models.warnings.iter().any(|w| w.contains("no-such-model")));
    assert!(models.user_models_dir.is_some());
    assert!(models.models.iter().all(|m| !m.key.contains('/')));
}
#[tokio::test]
async fn unpaired_client_cannot_mutate_anything() {
    let mut r = Rig::new(None);
    let (mut ws, hello) = r.connect().await;
    let S::Hello {
        params,
        values,
        piano,
        ..
    } = hello
    else {
        panic!()
    };
    assert_eq!(
        params,
        PARAMETERS
            .entries()
            .iter()
            .map(ParamSpec::from_desc)
            .collect::<Vec<_>>()
    );
    assert_eq!(values.len(), PARAM_COUNT);
    for msg in [
        C::SelectModel { key: "x".into() },
        C::AssignAbSlot {
            key: "y".into(),
            is_b: false,
        },
        C::ToggleAb,
        C::RescanModels,
        C::SetParam {
            id: GAIN_ID,
            value: -6.,
        },
        C::SetTranspose { transpose: 12 },
        C::NoteOn {
            key: 60,
            velocity: 100,
        },
        C::SetNoteEdits {
            edits: vec![NoteEditWire {
                note: 60,
                field: NOTE_FIELDS.entries()[0].id,
                value: 1.,
            }],
        },
        C::SetStringEdits {
            edits: vec![StringEditWire {
                note: 60,
                string: 0,
                field: STRING_FIELDS.entries()[0].id,
                value: 1.,
            }],
        },
        // The audio and MIDI setup is for paired clients only (T-112 D5).
        C::GetSetup,
        C::SetSetup {
            base: Default::default(),
            choice: Default::default(),
        },
    ] {
        send(&mut ws, msg).await;
        assert!(matches!(reply(&mut ws).await,S::Error{code,..}if code=="unauthorized"));
    }
    assert!(!r.render());
    assert_eq!(r.player.transpose().load(Relaxed), 0);
    assert_eq!(piano, r.player.instrument().piano_init());
    for (v, c) in values.iter().zip(r.player.instrument().store().cells()) {
        assert_eq!(v.value, c.applied_value());
    }
}
#[tokio::test]
async fn pairing_auth_round_trip_and_rate_limit() {
    let r = Rig::new(None);
    let (mut a, _) = r.connect().await;
    assert!(pair(&mut a, " 123-456 ").await);
    let (mut b, _) = r.connect().await;
    for _ in 0..5 {
        assert!(!pair(&mut b, "wrong").await);
    }
    assert!(matches!(
        timeout(Duration::from_secs(2), b.next()).await.unwrap(),
        None | Some(Err(_)) | Some(Ok(Message::Close(_)))
    ));
    let (mut c, _) = r.connect().await;
    assert!(!pair(&mut c, "123456").await);
}
#[tokio::test]
async fn paired_parameter_and_transpose_round_trip_broadcasts_to_second_client() {
    let mut r = Rig::new(None);
    let (mut a, _) = r.connect().await;
    let (mut b, _) = r.connect().await;
    assert!(pair(&mut a, "123456").await);
    for (id, value) in [(GAIN_ID, -8.), (A4_ID, 442.)] {
        send(&mut a, C::SetParam { id, value }).await;
        assert_eq!(reply(&mut b).await, S::ParamChanged { id, value });
        r.render();
        assert_eq!(
            r.player.instrument().store().cells()[PARAMETERS.index(id).unwrap()].applied_value(),
            value
        );
    }
    send(&mut a, C::SetTranspose { transpose: 12 }).await;
    assert_eq!(reply(&mut b).await, S::TransposeChanged { transpose: 12 });
    r.render();
}
#[tokio::test]
async fn midi_cc_change_propagates_to_connected_websocket_client() {
    let mut r = Rig::new(None);
    let (mut ws, _) = r.connect().await;
    let mut port = r.ports.lock().unwrap().add().unwrap();
    port.send(&[0xb2, 11, 127]);
    r.render();
    assert_eq!(
        reply(&mut ws).await,
        S::ParamChanged {
            id: GAIN_ID,
            value: GAIN_MAX_DB
        }
    );
}
#[tokio::test]
async fn remote_note_on_sounds_and_disconnect_releases_note() {
    let mut r = Rig::new(None);
    let (mut ws, _) = r.connect().await;
    assert!(pair(&mut ws, "123456").await);
    send(
        &mut ws,
        C::NoteOn {
            key: 60,
            velocity: 100,
        },
    )
    .await;
    assert!(pair(&mut ws, "123456").await);
    assert!(r.render());
    let mask = 1 << 60;
    timeout(Duration::from_secs(3), async {
        loop {
            if matches!(read(&mut ws).await,S::Telemetry{held,..} if held[0]&mask!=0) {
                break;
            }
        }
    })
    .await
    .unwrap();
    drop(ws);
    timeout(Duration::from_secs(3), async {
        loop {
            sleep(Duration::from_millis(5)).await;
            r.render();
            if r.player.telemetry().held[0].load(Relaxed) & mask == 0 {
                break;
            }
        }
    })
    .await
    .unwrap();
}
/// O-008: a paired client plays all three keyboards of the organ by key code, and sees their
/// held keys. Codes no key has are refused.
#[tokio::test]
async fn organ_plays_three_keyboards_by_key_code() {
    use instruments_pipe_organ::{PipeOrgan, keys::Division};
    let mut r = Rig::with_instrument(None, PipeOrgan::new().unwrap());
    let (mut ws, hello) = r.connect().await;
    let S::Hello {
        instrument_id,
        title,
        params,
        piano,
        ..
    } = hello
    else {
        panic!()
    };
    assert_eq!(instrument_id, "pipe-organ");
    assert!(title.starts_with("Pipe Organ · "), "{title}");
    assert_eq!(params.len(), PipeOrgan::PARAMETERS.entries().len());
    assert!(piano.is_none());
    let codes = Division::ALL.map(|division| division.code(division.keys() - 1).unwrap());
    send(
        &mut ws,
        C::NoteOn {
            key: codes[1],
            velocity: 90,
        },
    )
    .await;
    assert!(matches!(reply(&mut ws).await, S::Error { code, .. } if code == "unauthorized"));
    assert!(pair(&mut ws, "123456").await);
    // A key on the screen plays itself; only MIDI is transposed.
    send(&mut ws, C::SetTranspose { transpose: 12 }).await;
    while !matches!(reply(&mut ws).await, S::TransposeChanged { transpose: 12 }) {}
    let mut expected = [0u64; 4];
    for key in codes {
        send(&mut ws, C::NoteOn { key, velocity: 90 }).await;
        expected[usize::from(key / 64)] |= 1 << (key % 64);
    }
    for key in [35, 127, 191, 255] {
        send(&mut ws, C::NoteOn { key, velocity: 90 }).await;
        assert!(matches!(reply(&mut ws).await, S::Error { code, .. } if code == "invalid"));
    }
    assert!(r.render());
    let voices = timeout(Duration::from_secs(3), async {
        loop {
            if let S::Telemetry {
                held,
                active_voices,
                ..
            } = read(&mut ws).await
                && held == expected
            {
                break active_voices;
            }
        }
    })
    .await
    .unwrap();
    assert!(voices > 0, "the pipes that sound are counted");
    send(&mut ws, C::NoteOff { key: codes[2] }).await;
    // A reply shows the release has been handled.
    assert!(pair(&mut ws, "123456").await);
    r.render();
    let held = |r: &Rig<PipeOrgan>, key: u8| {
        r.player.telemetry().held[usize::from(key / 64)].load(Relaxed) >> (key % 64) & 1 != 0
    };
    assert_eq!(codes.map(|key| held(&r, key)), [true, true, false]);
    drop(ws);
    timeout(Duration::from_secs(3), async {
        while codes.iter().any(|&key| held(&r, key)) {
            sleep(Duration::from_millis(5)).await;
            r.render();
        }
    })
    .await
    .unwrap();
}
/// H-005: the remote sees how fast horn and drum turn; an instrument without them sends none.
#[tokio::test]
async fn rotor_speeds_reach_the_client() {
    let mut r = Rig::with_instrument(None, instruments_tonewheel_organ::Tonewheel::new().unwrap());
    let (mut ws, _) = r.connect().await;
    r.render();
    let [horn, drum] = timeout(Duration::from_secs(3), async {
        loop {
            if let S::Telemetry {
                rotor_hz: Some(hz), ..
            } = read(&mut ws).await
            {
                break hz;
            }
        }
    })
    .await
    .unwrap();
    assert!(horn > 0.0 && drum > 0.0 && horn != drum, "{horn} {drum}");
    assert_eq!(horn, (horn * 100.0).round() / 100.0, "in steps of 0.01 Hz");
    let mut piano = Rig::with_instrument(None, Piano::new().unwrap());
    piano.render();
    assert_eq!(piano.player.telemetry().rotor_hz(), None);
}
/// Whatever the standalone can play, the remote has an editor for.
#[test]
#[cfg(feature = "window")]
fn every_instrument_has_a_view() {
    use instruments_standalone::InstrumentChoice;
    for choice in InstrumentChoice::KNOWN {
        let id = choice.info().id;
        assert!(instruments_remote_ui::has_editor(id), "{id}");
    }
}
#[tokio::test]
async fn security_guards_and_asset_caching() {
    for ip in [
        "127.0.0.1",
        "10.42.0.2",
        "172.16.1.1",
        "192.168.178.5",
        "169.254.1.1",
        "::1",
        "fc00::1",
        "fe80::1",
        "::ffff:192.168.1.5",
    ] {
        assert!(web::is_local_network_ip(ip.parse().unwrap()));
    }
    for ip in [
        "8.8.8.8",
        "1.1.1.1",
        "172.32.0.1",
        "2001:4860:4860::8888",
        "::ffff:8.8.8.8",
    ] {
        assert!(!web::is_local_network_ip(ip.parse().unwrap()));
    }
    let dir = std::env::temp_dir().join(format!("remote-assets-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), "hello").unwrap();
    std::fs::write(dir.join("assets/a.js"), "test").unwrap();
    std::fs::write(dir.join("manifest.json"), r#"["index.html","assets/a.js"]"#).unwrap();
    let r = Rig::new(Some(dir.clone()));
    let mut req = "ws://localhost/ws".into_client_request().unwrap();
    req.headers_mut()
        .insert("origin", "http://evil.example".parse().unwrap());
    assert!(
        matches!(client_async(req,r.stream().await).await,Err(tokio_tungstenite::tungstenite::Error::Http(res)) if res.status()==403)
    );
    for path in ["/assets/..%2FCargo.toml", "/assets/../index.html"] {
        assert!(r.get(path, "identity").await.0.starts_with("http/1.1 404"));
    }
    let (_, hello) = r.connect().await;
    let S::Hello {
        cjk_font_url: Some(url),
        ..
    } = hello
    else {
        panic!()
    };
    let (h, bytes) = r.get(&url, "gzip").await;
    assert!(
        h.starts_with("http/1.1 200")
            && h.contains("content-encoding: gzip")
            && h.contains("content-type: font/ttf")
            && h.contains("cache-control: public, max-age=31536000, immutable")
    );
    assert!(bytes.starts_with(&[31, 139]));
    let (h, bytes) = r.get(&url, "identity").await;
    assert!(!h.contains("content-encoding"));
    assert_eq!(
        bytes,
        include_bytes!("../../gui/assets/fonts/InstrumentsKaiSC-Subset.ttf")
    );
    assert!(r.get("/", "identity").await.0.contains("no-cache"));
    assert!(
        r.get("/assets/a.js", "identity")
            .await
            .0
            .contains("immutable")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pairing_code_persists_privately() {
    let dir = std::env::temp_dir().join(format!("instruments-pairing-{}", std::process::id()));
    let path = dir.join("pairing-code");
    let load = || web::load_or_create_pairing_code(None, Some(&path)).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let stale = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&stale, "stale").unwrap();
    let blocked = dir.join("directory");
    std::fs::create_dir(&blocked).unwrap();
    assert!(web::load_or_create_pairing_code(None, Some(&blocked)).is_err());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    let code = load();
    assert_eq!(std::fs::read_to_string(stale).unwrap(), "stale");
    assert_eq!(code.len(), 6);
    assert!(code.bytes().all(|b| b.is_ascii_digit()));
    assert_eq!(load(), code);
    assert_eq!(
        web::load_or_create_pairing_code(Some("ab-cd"), Some(&path)).unwrap(),
        "abcd"
    );
    assert_eq!(load(), code);
    std::fs::write(&path, "!").unwrap();
    assert_eq!(load().len(), 6);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn paired_edits_are_validated_atomically_and_broadcast_clamped() {
    use instruments_piano::model_file::PianoModelV8;
    static MODEL: std::sync::OnceLock<PianoModelV8> = std::sync::OnceLock::new();
    let model = MODEL.get_or_init(|| {
        PianoModelV8::load(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../models/piano/salamander-c5-physical/2026-12-10"),
        )
        .unwrap()
    });
    assert_eq!(string_counts(model).unwrap()[0], 1);
    let r = Rig::with_instrument(None, Piano::from_model(model, Default::default()));
    let (mut ws, _) = r.connect().await;
    assert!(pair(&mut ws, "123456").await);
    let desc = &NOTE_FIELDS.entries()[0];
    let edit = NoteEditWire {
        note: 60,
        field: desc.id,
        value: desc.max + 10.,
    };
    let string = StringEditWire {
        note: 60,
        string: 0,
        field: STRING_FIELDS.entries()[0].id,
        value: 0.,
    };
    for msg in [
        C::SelectModel { key: "x".into() },
        C::AssignAbSlot {
            key: "y".into(),
            is_b: false,
        },
        C::SetParam {
            id: u32::MAX,
            value: 1.,
        },
        C::SetStringEdits {
            edits: vec![StringEditWire {
                note: 21,
                string: 2,
                ..string
            }],
        },
        C::NoteOff { key: 128 },
        C::NoteOn {
            key: 255,
            velocity: 1,
        },
        C::SetNoteEdits {
            edits: vec![edit, NoteEditWire { note: 20, ..edit }],
        },
        C::SetStringEdits {
            edits: vec![StringEditWire {
                string: 3,
                ..string
            }],
        },
        C::SetNoteEdits {
            edits: vec![NoteEditWire {
                field: edit.field + 65536,
                ..edit
            }],
        },
    ] {
        send(&mut ws, msg).await;
        assert!(matches!(reply(&mut ws).await,S::Error{code,..} if code=="invalid"));
    }
    let piano = r.player.instrument();
    assert!(
        piano
            .apply_string_edits(&[StringEditWire {
                value: f32::INFINITY,
                ..string
            }])
            .is_err()
    );
    assert!(
        piano
            .apply_note_edits(&[NoteEditWire {
                value: f32::NAN,
                ..edit
            }])
            .is_err()
    );
    assert!(
        piano
            .apply_string_edits(&vec![string; usize::from(EDIT_LIMITS.string_records) + 1])
            .is_err()
    );
    assert!(piano.piano_init().unwrap().note_edits.is_empty());
    send(&mut ws, C::SetNoteEdits { edits: vec![edit] }).await;
    assert!(
        matches!(reply(&mut ws).await,S::PianoEditsChanged{note_edits:Some(edits),..} if edits==[NoteEditWire{value:desc.max,..edit}])
    );
    send(
        &mut ws,
        C::SetStringEdits {
            edits: vec![string],
        },
    )
    .await;
    assert!(
        matches!(reply(&mut ws).await,S::PianoEditsChanged{string_edits:Some(edits),..} if edits.len()==1)
    );
}

#[tokio::test]
async fn embedded_remote_or_build_instructions() {
    let r = Rig::new(None);
    let (h, html) = r.get("/", "identity").await;
    assert!(h.contains("no-cache"));
    let html = String::from_utf8(html).unwrap();
    if html.contains("scripts/build-web-remote.sh") {
        return;
    }
    assert!(html.contains("instruments_canvas"));
    for ext in [".wasm", ".js"] {
        let path = html
            .split('"')
            .find(|s| s.ends_with(ext))
            .unwrap()
            .strip_prefix('.')
            .unwrap();
        let (headers, bytes) = r.get(path, "gzip").await;
        assert!(headers.contains("content-encoding: gzip") && headers.contains("immutable"));
        assert!(bytes.starts_with(&[31, 139]));
    }
}

#[tokio::test]
async fn zero_velocity_releases_key() {
    let mut r = Rig::new(None);
    let (mut ws, _) = r.connect().await;
    assert!(pair(&mut ws, "123456").await);
    for velocity in [100, 0] {
        send(&mut ws, C::NoteOn { key: 60, velocity }).await;
        assert!(pair(&mut ws, "123456").await);
        r.render();
        assert_eq!(
            r.player.telemetry().held[0].load(Relaxed) & (1 << 60) != 0,
            velocity != 0
        );
    }
}

#[tokio::test]
async fn gesture_end_returns_current_value_without_a_change() {
    let r = Rig::new(None);
    let (mut ws, _) = r.connect().await;
    assert!(pair(&mut ws, "123456").await);
    send(&mut ws, C::GestureBegin { id: GAIN_ID }).await;
    send(&mut ws, C::GestureEnd { id: GAIN_ID }).await;
    assert_eq!(
        reply(&mut ws).await,
        S::ParamChanged {
            id: GAIN_ID,
            value: r.player.instrument().store().cells()[GAIN].applied_value()
        }
    );
}

#[tokio::test]
async fn a_taken_port_says_how_to_choose_another() {
    let r = Rig::new(None);
    // (no TCP in this environment: nothing to take)
    let Transport::Tcp(server) = &r.transport else {
        return;
    };
    let config = Web {
        bind: server.local_addr.to_string(),
        pairing_code: Some("123456".into()),
        ..Default::default()
    };
    let error = web::start(&config, &r.player, r.ports.clone())
        .map(|_| ())
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AddrInUse);
    let port = server.local_addr.port().to_string();
    assert!(error.to_string().contains(&port) && error.to_string().contains("--port"));
}

#[tokio::test]
async fn pairing_lockout_is_per_ip() {
    let r = Rig::new(None);
    let config = Web {
        pairing_code: Some("123456".into()),
        ..Default::default()
    };
    let (router, poll, _) = web::router(&config, &r.player, r.ports.clone()).unwrap();
    tokio::spawn(poll);
    let connect = |addr| memory_client(&router, addr, 8192);
    let mut a = connect("192.168.1.10:1111".parse().unwrap()).await;
    for _ in 0..5 {
        assert!(!pair(&mut a, "wrong").await);
    }
    let mut a = connect("192.168.1.10:2222".parse().unwrap()).await;
    send(
        &mut a,
        C::Pair {
            code: "123456".into(),
        },
    )
    .await;
    assert!(matches!(
        reply(&mut a).await,
        S::Paired {
            ok: false,
            rate_limited: true,
            ..
        }
    ));
    let mut b = connect("192.168.1.20:1111".parse().unwrap()).await;
    assert!(pair(&mut b, "123456").await);
}

async fn memory_client(router: &axum::Router, addr: SocketAddr, capacity: usize) -> Ws {
    let router = router.clone().layer(axum::Extension(ConnectInfo(addr)));

    let (tx, rx) = mpsc::channel(1);
    tokio::spawn(async move { axum::serve(Memory(rx), router).await.unwrap() });
    let (a, b) = tokio::io::duplex(capacity);
    tx.send(a).await.unwrap();
    let (mut ws, _) = client_async("ws://localhost/ws", Box::new(b) as Io)
        .await
        .unwrap();
    assert!(matches!(read(&mut ws).await, S::Hello { .. }));
    ws
}

#[tokio::test]
async fn lagged_client_resyncs_and_stays_connected() {
    let r = Rig::new(None);
    let config = Web {
        pairing_code: Some("123456".into()),
        ..Default::default()
    };
    let (router, poll, _) = web::router(&config, &r.player, r.ports.clone()).unwrap();
    tokio::spawn(poll);
    let addr = "192.168.1.10:1111".parse().unwrap();
    let mut slow = memory_client(&router, addr, 512).await;
    let mut fast = memory_client(&router, addr, 8192).await;
    assert!(pair(&mut fast, "123456").await);
    // Leave the small duplex buffer full while overflowing the 128-event channel.
    for _ in 0..160 {
        send(&mut fast, C::SetNoteEdits { edits: vec![] }).await;
        assert!(matches!(
            reply(&mut fast).await,
            S::PianoEditsChanged { .. }
        ));
    }
    loop {
        match reply(&mut slow).await {
            S::PianoEditsChanged { .. } | S::ModelsChanged { .. } => continue,
            S::ParamsChanged { values } => {
                assert_eq!(values.len(), PARAM_COUNT);
                break;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(reply(&mut slow).await, S::TransposeChanged { transpose: 0 });
    assert_eq!(
        reply(&mut slow).await,
        S::InvertedPedalsChanged {
            inverted_pedals: [false; 3]
        }
    );
    assert!(pair(&mut slow, "123456").await);
}

#[tokio::test]
async fn paired_model_switch_and_ab_broadcast_to_other_clients() {
    let mut rig = Rig::new(None);
    let (mut ws, _) = rig.connect().await;
    assert!(pair(&mut ws, "123456").await);
    let (mut observer, _) = rig.connect().await;
    let manager = rig.player.model_manager.clone();
    let original = manager.active_entry().key;
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../models/piano/salamander-c5-physical/2026-12-10");
    let catalog = instruments_instrument::ModelCatalog::scan::<Piano>(&[], &[path]);
    let physical = catalog
        .entries
        .iter()
        .find(|e| e.kind_label == "physical")
        .unwrap()
        .key
        .clone();
    manager.replace_catalog(catalog);
    // Clients know the model by its wire key, not by the path behind it.
    let wire = loop {
        if let S::ModelsChanged { models, .. } = reply(&mut observer).await
            && let Some(model) = models.models.iter().find(|m| m.kind == "physical")
        {
            break model.key.clone();
        }
    };
    assert_ne!(wire, physical);
    let physical = wire;
    send(
        &mut ws,
        C::AssignAbSlot {
            is_b: true,
            key: physical.clone(),
        },
    )
    .await;
    loop {
        if let S::ModelsChanged { models, .. } = reply(&mut observer).await
            && models.slot_b.as_ref() == Some(&physical)
        {
            break;
        }
    }
    for (action, target) in [
        (
            C::SelectModel {
                key: physical.clone(),
            },
            physical,
        ),
        (C::ToggleAb, original.clone()),
    ] {
        send(&mut ws, action).await;
        // Consume sender broadcasts too. The in-memory socket has a bounded buffer.
        timeout(Duration::from_secs(10), async {
            loop {
                tokio::select! {
                msg=read(&mut ws)=>match msg{
                S::Error{message,..}=>panic!("{message}"),
                S::ModelsChanged{models,..} if models.active_key==target=>break,
                _=>{}
                },
                _=sleep(Duration::from_millis(5))=>{rig.render();}
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{target} {:?}", manager.status()));
        loop {
            if let S::ModelsChanged {
                models,
                piano_init,
                disabled_reasons,
                ..
            } = reply(&mut observer).await
                && models.active_key == target
            {
                assert_eq!(
                    piano_init.unwrap().string_counts.is_some(),
                    target != original
                );
                assert!(!disabled_reasons.is_empty());
                break;
            }
        }
        let t = rig.player.telemetry().engine.read();
        assert_eq!(t.sample_rate_hz, 48000);
        assert!(t.cpu_load_percent > 0.);
    }
    send(&mut ws, C::RescanModels).await;
    assert!(matches!(
        reply(&mut observer).await,
        S::ModelsChanged { .. }
    ));
}

/// E-013: a key held on the remote is let go though the model that came lacks it.
#[tokio::test]
async fn a_key_the_new_model_lacks_is_still_released() {
    const LOWEST_TINE: u8 = 28;
    let mut r = Rig::with_instrument(None, ElectricPiano::new().unwrap());
    let (mut ws, _) = r.connect().await;
    assert!(pair(&mut ws, "123456").await);
    let manager = r.player.model_manager.clone();
    let entries = ElectricPiano::embedded_models();
    let reeds = entries
        .iter()
        .position(|e| e.id.name == "reed-piano-published")
        .unwrap();
    let held = |r: &Rig<ElectricPiano>| r.player.telemetry().held[0].load(Relaxed);
    let on = C::NoteOn {
        key: LOWEST_TINE,
        velocity: 90,
    };
    send(&mut ws, on.clone()).await;
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while held(&r) == 0 {
        assert!(std::time::Instant::now() < until, "the key goes down");
        r.render();
        sleep(Duration::from_millis(2)).await;
    }
    for (target, message) in [(reeds, Some(C::NoteOff { key: LOWEST_TINE })), (0, None)] {
        manager.request_switch(&entries[target].key).unwrap();
        while manager.active_entry().key != entries[target].key {
            assert!(std::time::Instant::now() < until, "{:?}", manager.status());
            r.render();
            sleep(Duration::from_millis(2)).await;
        }
        if let Some(message) = message {
            send(&mut ws, message).await;
            // Answered after the release; the reeds refuse the key itself.
            send(&mut ws, on.clone()).await;
            loop {
                match reply(&mut ws).await {
                    S::Error { code, .. } => break assert_eq!(code, "invalid"),
                    S::ModelsChanged { .. } => {}
                    other => panic!("{other:?}"),
                }
            }
            send(&mut ws, C::SetTranspose { transpose: 1 }).await;
            loop {
                match reply(&mut ws).await {
                    S::TransposeChanged { .. } => break,
                    S::ModelsChanged { .. } => {}
                    other => panic!("only one refusal: {other:?}"),
                }
            }
            send(&mut ws, C::SetTranspose { transpose: 0 }).await;
        }
    }
    while !matches!(reply(&mut ws).await, S::TransposeChanged { transpose: 0 }) {}
    // Nothing holds the key any more: a keyboard's release ends it.
    let mut keyboard = r.ports.lock().unwrap().add().unwrap();
    keyboard.send(&[0x90, LOWEST_TINE, 90]);
    r.render();
    assert_eq!(held(&r), 1 << LOWEST_TINE);
    keyboard.send(&[0x80, LOWEST_TINE, 0]);
    r.render();
    assert_eq!(held(&r), 0);
}

/// The window's in-process client (T-112 B): no web server needed, paired from the start,
/// and its changes reach the engine like a paired phone's.
#[test]
fn local_client_is_paired_and_changes_the_engine_without_http() {
    let piano = Piano::new().unwrap();
    let (player, ports) = Player::with_midi_map(piano, 48000, 64, 1, 0, &MidiMap::new()).unwrap();
    let ports = Arc::new(Mutex::new(ports));
    let remote = web::Remote::start(&Web::default(), false, &player, ports).unwrap();
    assert_eq!(remote.http, None);
    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = woken.clone();
    let client = remote.connect_local(move || {
        counter.fetch_add(1, Relaxed);
    });
    let wait = || client.recv_timeout(Duration::from_secs(5));
    let Some(S::Hello { paired, .. }) = wait() else {
        panic!("no Hello")
    };
    assert!(paired);
    // The wake follows its message, on the server's thread.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while woken.load(Relaxed) == 0 {
        assert!(std::time::Instant::now() < deadline, "never woken");
        std::thread::sleep(Duration::from_millis(1));
    }
    let gain = Piano::PARAMETERS.index(GAIN_ID).unwrap();
    client.send(&C::SetParam {
        id: GAIN_ID,
        value: -12.,
    });
    client.send(&C::GestureEnd { id: GAIN_ID });
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match wait() {
            Some(S::ParamChanged { id, value }) if id == GAIN_ID && value == -12. => break,
            Some(S::Error { message, .. }) => panic!("{message}"),
            Some(_) if std::time::Instant::now() < deadline => {}
            other => panic!("no ParamChanged: {other:?}"),
        }
    }
    assert_eq!(player.instrument().store().cells()[gain].value(), -12.);
    // A Pair from the window needs no code.
    client.send(&C::Pair {
        code: String::new(),
    });
    while !matches!(wait(), Some(S::Paired { ok: true, .. }) | None) {}
    drop(remote);
    // The remote has ended: the window sees the disconnect.
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while client.try_recv().is_ok() {
        assert!(std::time::Instant::now() < deadline);
    }
}

/// *Setup* through the remote (T-112 C): requests reach the audio thread's handler and its
/// answer comes back as `SetupChanged`; without a handler the client is told so.
#[test]
fn setup_requests_reach_the_audio_thread() {
    use instruments_remote_protocol::setup::{SetupChoice, SetupWire};
    use instruments_standalone::setup::{Request, SetupHandle};
    let piano = Piano::new().unwrap();
    let (player, ports) = Player::with_midi_map(piano, 48000, 64, 1, 0, &MidiMap::new()).unwrap();
    let remote =
        web::Remote::start(&Web::default(), false, &player, Arc::new(Mutex::new(ports))).unwrap();
    let client = remote.connect_local(|| {});
    let wait = || loop {
        match client.recv_timeout(Duration::from_secs(5)) {
            Some(S::Telemetry { .. } | S::Hello { .. }) => {}
            other => return other,
        }
    };
    client.send(&C::GetSetup);
    assert!(matches!(wait(), Some(S::Error { message, .. }) if message.contains("no audio setup")));

    // A stand-in for the audio thread: answers with what it was asked for, and refuses
    // a buffer of 4 frames the way the real one does.
    let (handle, requests) = SetupHandle::new();
    remote.set_setup(handle);
    let audio = std::thread::spawn(move || {
        let mut current = SetupWire {
            choice: SetupChoice {
                buffer: 128,
                ..Default::default()
            },
            ..Default::default()
        };
        for request in requests {
            match request {
                Request::Get(reply) => {
                    let _ = reply.send(current.clone());
                }
                Request::Set(base, choice, reply) => {
                    match instruments_standalone::setup::merge(&current.choice, &base, &choice) {
                        Err(error) => current.error = Some(error),
                        Ok(choice) if choice.buffer < 16 => {
                            current.error = Some("audio.buffer must be in 16..=8192".into());
                        }
                        Ok(choice) => {
                            current.choice = choice;
                            current.error = None;
                        }
                    }
                    let _ = reply.send(current.clone());
                }
            }
        }
    });
    client.send(&C::GetSetup);
    let Some(S::SetupChanged { setup }) = wait() else {
        panic!("no SetupChanged")
    };
    assert_eq!(setup.choice.buffer, 128);
    let choice = SetupChoice {
        system: Some("alsa".into()),
        buffer: 256,
        ..Default::default()
    };
    client.send(&C::SetSetup {
        base: setup.choice,
        choice: choice.clone(),
    });
    let Some(S::SetupChanged { setup }) = wait() else {
        panic!("no SetupChanged")
    };
    assert_eq!((setup.choice, setup.error), (choice.clone(), None));
    client.send(&C::SetSetup {
        base: choice.clone(),
        choice: SetupChoice {
            buffer: 4,
            ..Default::default()
        },
    });
    let Some(S::SetupChanged { setup }) = wait() else {
        panic!("no SetupChanged")
    };
    assert_eq!(setup.choice, choice);
    assert!(setup.error.unwrap().contains("buffer"));
    drop(client);
    drop(remote);
    audio.join().unwrap();
}

#[tokio::test]
async fn read_only_remote_can_inspect_the_selected_keys_physical_values() {
    use instruments_piano::dsp::readouts::PhysicalValues;

    let rig = Rig::new(None);
    let (mut ws, _) = rig.connect().await;
    send(&mut ws, C::GetPhysicalValues { note: 60 }).await;
    let S::PhysicalValues { note: 60, values } = reply(&mut ws).await else {
        panic!("expected key 60 readout");
    };
    let values: PhysicalValues = serde_json::from_value(values).unwrap();
    assert_eq!(values.key.midi, 60);
    assert!(values.key.f0_hz.is_some());
    assert!(values.key.free_t60_s.is_some());
    assert!(values.key.contact_mf_ms > 0.0);
    assert!(values.baseline.is_none());
    assert!(values.key.geometry.is_none());

    send(&mut ws, C::GetPhysicalValues { note: 0 }).await;
    assert!(matches!(
        reply(&mut ws).await,
        S::PhysicalValues { note: 0, values } if values.is_null()
    ));
}

/// After a rescan the remote still describes the model that plays, not what its folder holds now.
#[test]
fn a_rescan_keeps_the_entry_of_the_model_that_plays() {
    use instruments_remote_protocol::ModelsStateWire;
    let piano = std::sync::Arc::new(ElectricPiano::new().unwrap());
    let scan = || instruments_instrument::ModelCatalog::scan_only_dirs::<ElectricPiano>(&[]);
    let manager = instruments_instrument::ModelManager::new(piano, scan());
    let playing = manager.active_entry();
    let mut changed = scan();
    let entry = changed.entries.iter_mut().find(|e| e.key == playing.key);
    entry.unwrap().capabilities.key_range = Some((60, 1));
    let count = changed.entries.len();
    manager.rescan(changed);
    let wire = ModelsStateWire::read(&manager);
    let active = wire.active().unwrap();
    assert_eq!(
        active.capabilities.key_range,
        playing.capabilities.key_range
    );
    assert_eq!(wire.models.len(), count);
}

/// T-143: a paired client turns a pedal round, every client hears of it, the file keeps it.
#[tokio::test]
async fn pedal_polarity_is_shared_and_saved() {
    use instruments_instrument::midi_map_file::{UserPedals, load_pedals};
    use instruments_params::midi_map::Pedal;

    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("MIDI map.toml");
    let pedals = Arc::new(UserPedals::open(file.clone(), PARAMETERS));
    pedals.set(Pedal::Soft, true).unwrap();
    let (player, ports) = Player::with_user_midi(
        Arc::new(Piano::new().unwrap()),
        48000,
        64,
        1,
        0,
        &MidiMap::new(),
        pedals.clone(),
    )
    .unwrap();
    let r = Rig::with_player(None, player, ports);
    let set = |inverted| C::SetPedalInverted {
        pedal: Pedal::Sustain.into(),
        inverted,
    };
    let (mut a, hello) = r.connect().await;
    let (mut b, _) = r.connect().await;
    assert!(
        matches!(hello, S::Hello { inverted_pedals, .. } if inverted_pedals == [false, false, true])
    );
    send(&mut a, set(true)).await;
    assert!(matches!(reply(&mut a).await, S::Error { code, .. } if code == "unauthorized"));
    assert_eq!(load_pedals(&file), [false, false, true]);
    assert!(pair(&mut a, "123456").await);
    send(&mut a, set(true)).await;
    let changed = S::InvertedPedalsChanged {
        inverted_pedals: [true, false, true],
    };
    assert_eq!(reply(&mut a).await, changed);
    assert_eq!(reply(&mut b).await, changed);
    // The broadcast may come before the file is written: a second round trip follows it.
    send(&mut a, C::GetPhysicalValues { note: 0 }).await;
    assert!(matches!(reply(&mut a).await, S::PhysicalValues { .. }));
    assert_eq!(load_pedals(&file), [true, false, true]);
}
