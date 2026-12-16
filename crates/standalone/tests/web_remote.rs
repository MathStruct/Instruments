use axum::extract::ConnectInfo;
use futures_util::{SinkExt, StreamExt};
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
struct Rig {
    player: Player<Piano>,
    ports: Arc<Mutex<Ports>>,
    transport: Transport,
}
impl Rig {
    fn new(dir: Option<PathBuf>) -> Self {
        Self::with_piano(dir, Piano::new().unwrap())
    }
    fn with_piano(dir: Option<PathBuf>, piano: Piano) -> Self {
        let map = MidiMap::from([(GAIN_ID, Mapping::new(Source::Cc(11), 2))]);
        let (player, ports) = Player::with_midi_map(piano, 48000, 64, 1, 0, &map).unwrap();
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
    ok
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
    let mask = 1 << (60 - FIRST_KEY);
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
const FIRST_KEY: u8 = instruments_piano::model_file::FIRST_MIDI;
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
    let r = Rig::with_piano(None, Piano::from_model(model, Default::default()));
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
            r.player.telemetry().held[0].load(Relaxed) & (1 << (60 - FIRST_KEY)) != 0,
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
            S::PianoEditsChanged { .. } => continue,
            S::ParamsChanged { values } => {
                assert_eq!(values.len(), PARAM_COUNT);
                break;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(reply(&mut slow).await, S::TransposeChanged { transpose: 0 });
    assert!(pair(&mut slow, "123456").await);
}
