//! All HTTP, authentication and JSON work lives on a separate runtime thread.
mod assets;
mod auth;
use crate::{
    Input, Player, Ports, RemoteInstrument, RemoteTelemetry,
    settings::{Web, default_path},
};
pub use auth::{
    constant_time_eq, generate_pairing_code, is_local_network_ip, load_or_create_pairing_code,
};
use axum::{
    Router,
    extract::{
        ConnectInfo, Request, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use instruments_remote_protocol::{
    ClientMessage as C, MAX_MESSAGE_BYTES, PROTOCOL_VERSION, ParamSpec, ParamValue,
    ServerMessage as S,
};
use std::{
    collections::BTreeMap,
    io,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicI8, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};
use tokio::sync::{Notify, broadcast, oneshot};

/// The remote's runtime: the parameter poller, and with HTTP the web server. Dropping it stops
/// both and ends every connection, the window's ([`Remote::connect_local`]) included.
pub struct Remote {
    /// Where the web server listens, if it was started.
    pub http: Option<SocketAddr>,
    handle: tokio::runtime::Handle,
    connect: Arc<dyn Fn(LocalLink) + Send + Sync>,
    setup: Arc<std::sync::OnceLock<crate::setup::SetupHandle>>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Drop for Remote {
    fn drop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}
/// The web server alone (kept for the tests and callers of [`start`]).
pub struct WebServer {
    pub local_addr: SocketAddr,
    _remote: Remote,
}
use instruments_remote_protocol::{ModelAction, ModelSwitchStatusWire, ModelsStateWire};
/// A broadcast message: what everyone gets, and what paired clients get instead.
type Event = (String, Option<String>);
struct Shared<I: RemoteInstrument> {
    manager: Arc<instruments_instrument::ModelManager<I>>,
    paths: crate::ModelPaths,
    instrument: Arc<I>,
    ports: Arc<Mutex<Ports>>,
    transpose: Arc<AtomicI8>,
    pedals: Arc<instruments_instrument::midi_map_file::UserPedals>,
    telemetry: Arc<RemoteTelemetry>,
    dir: Option<PathBuf>,
    /// The pairing code, when the web server runs; the window needs none.
    code: Option<String>,
    attempts: Mutex<auth::Attempts>,
    events: broadcast::Sender<Event>,
    wake: Notify,
    /// Model keys behind the wire keys `m0`, `m1`, …: keys name filesystem paths.
    model_keys: Mutex<Vec<String>>,
    /// The audio thread's end of the *Setup* page, once it is running (T-112 C).
    setup: Arc<std::sync::OnceLock<crate::setup::SetupHandle>>,
}
fn shared<I: RemoteInstrument>(
    settings: &Web,
    player: &Player<I>,
    ports: Arc<Mutex<Ports>>,
    code: Option<String>,
) -> Arc<Shared<I>> {
    Arc::new(Shared {
        manager: player.model_manager.clone(),
        paths: player.paths.clone(),
        instrument: player.instrument().clone(),
        ports,
        transpose: player.transpose().clone(),
        pedals: player.pedals().clone(),
        telemetry: player.telemetry().clone(),
        dir: settings.dir.clone(),
        code,
        attempts: Mutex::default(),
        events: broadcast::channel(128).0,
        wake: Notify::new(),
        model_keys: Mutex::default(),
        setup: Arc::default(),
    })
}
fn pairing_code(settings: &Web) -> io::Result<String> {
    load_or_create_pairing_code(
        settings.pairing_code.as_deref(),
        default_path()
            .map(|p| p.with_file_name("pairing-code"))
            .as_deref(),
    )
}
fn routes<I: RemoteInstrument>(shared: Arc<Shared<I>>) -> Router {
    Router::new()
        .route("/ws", get(upgrade::<I>))
        .fallback(get(asset::<I>))
        .layer(middleware::from_fn(local))
        .with_state(shared)
}
/// Construct the remote for a custom transport. Supply trusted peer addresses via
/// ConnectInfo and drive the returned polling future alongside the HTTP service.
pub fn router<I: RemoteInstrument>(
    settings: &Web,
    player: &Player<I>,
    ports: Arc<Mutex<Ports>>,
) -> io::Result<(
    Router,
    impl Future<Output = ()> + Send + 'static + use<I>,
    String,
)> {
    let code = pairing_code(settings)?;
    let shared = shared(settings, player, ports, Some(code.clone()));
    Ok((routes(shared.clone()), poll(shared), code))
}
pub fn start<I: RemoteInstrument>(
    settings: &Web,
    player: &Player<I>,
    ports: Arc<Mutex<Ports>>,
) -> io::Result<WebServer> {
    let remote = Remote::start(settings, true, player, ports)?;
    Ok(WebServer {
        local_addr: remote.http.expect("started with HTTP"),
        _remote: remote,
    })
}
impl Remote {
    /// Starts the remote's runtime thread, with the web server when `http`.
    pub fn start<I: RemoteInstrument>(
        settings: &Web,
        http: bool,
        player: &Player<I>,
        ports: Arc<Mutex<Ports>>,
    ) -> io::Result<Self> {
        let listener = http
            .then(|| -> io::Result<_> {
                let bind: SocketAddr = settings.bind.parse().map_err(io::Error::other)?;
                let listener = std::net::TcpListener::bind(bind).map_err(|e| match e.kind() {
                    io::ErrorKind::AddrInUse => io::Error::new(
                        e.kind(),
                        format!(
                            "port {} is already in use; choose another with --port",
                            bind.port()
                        ),
                    ),
                    _ => io::Error::new(e.kind(), format!("{bind}: {e}")),
                })?;
                listener.set_nonblocking(true)?;
                Ok(listener)
            })
            .transpose()?;
        let code = http.then(|| pairing_code(settings)).transpose()?;
        let shared = shared(settings, player, ports, code.clone());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let handle = runtime.handle().clone();
        let (listener, local_addr) = match listener {
            Some(listener) => {
                let local_addr = listener.local_addr()?;
                let _guard = runtime.enter();
                (
                    Some(tokio::net::TcpListener::from_std(listener)?),
                    Some(local_addr),
                )
            }
            None => (None, None),
        };
        let router = routes(shared.clone());
        let poller = poll(shared.clone());
        let (stop, rx) = oneshot::channel();
        let thread = thread::Builder::new()
            .name("web-remote".into())
            .spawn(move || {
                runtime.block_on(async move {
                    tokio::spawn(poller);
                    match listener {
                        Some(listener) => {
                            let server = axum::serve(
                                listener,
                                router.into_make_service_with_connect_info::<SocketAddr>(),
                            )
                            .with_graceful_shutdown(async {
                                let _ = rx.await;
                            });
                            if let Err(e) = server.await {
                                eprintln!("Web remote unavailable: {e}");
                            }
                        }
                        None => {
                            let _ = rx.await;
                        }
                    }
                })
            })?;
        if let (Some(addr), Some(code)) = (local_addr, &code) {
            eprintln!("Web remote listening on http://{addr} (pairing code: {code})");
        }
        let setup = shared.setup.clone();
        let connect: Arc<dyn Fn(LocalLink) + Send + Sync> = {
            let handle = handle.clone();
            Arc::new(move |link| {
                handle.spawn(connection(shared.clone(), link, None));
            })
        };
        Ok(Self {
            http: local_addr,
            handle,
            connect,
            setup,
            stop: Some(stop),
            thread: Some(thread),
        })
    }
    /// Lets clients see and change the audio and MIDI setup through `setup` (the audio thread).
    /// Without it, the *Setup* messages answer that there is no setup to change.
    pub fn set_setup(&self, setup: crate::setup::SetupHandle) {
        let _ = self.setup.set(setup);
    }
    /// Connects the window: an in-process client, paired from the start. `wake` is called
    /// (on the runtime thread) after each message for it, to repaint the window.
    pub fn connect_local(&self, wake: impl Fn() + Send + Sync + 'static) -> LocalClient {
        let (to_server, from_client) = tokio::sync::mpsc::unbounded_channel();
        let (to_client, from_server) = std::sync::mpsc::channel();
        let _guard = self.handle.enter();
        (self.connect)(LocalLink {
            rx: from_client,
            tx: to_client,
            wake: Box::new(wake),
        });
        LocalClient {
            tx: to_server,
            rx: from_server,
        }
    }
}
/// The window's end of an in-process connection. Messages travel as the same JSON as over
/// `/ws`, so the window takes exactly the path a phone takes.
pub struct LocalClient {
    tx: tokio::sync::mpsc::UnboundedSender<String>,
    rx: std::sync::mpsc::Receiver<String>,
}
impl LocalClient {
    pub fn send(&self, msg: &C) {
        let _ = self.tx.send(serde_json::to_string(msg).unwrap());
    }
    /// The next message, `Ok(None)` when there is none yet, `Err` when the remote has ended.
    pub fn try_recv(&self) -> Result<Option<S>, Disconnected> {
        match self.rx.try_recv() {
            Ok(json) => Ok(serde_json::from_str(&json).ok()),
            Err(std::sync::mpsc::TryRecvError::Empty) => Ok(None),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err(Disconnected),
        }
    }
    /// Waits up to `timeout` for the next message (for tests).
    pub fn recv_timeout(&self, timeout: Duration) -> Option<S> {
        self.rx
            .recv_timeout(timeout)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
    }
}
/// The remote of a [`LocalClient`] has ended.
#[derive(Debug, PartialEq, Eq)]
pub struct Disconnected;

/// The server's end of a [`LocalClient`].
pub struct LocalLink {
    rx: tokio::sync::mpsc::UnboundedReceiver<String>,
    tx: std::sync::mpsc::Sender<String>,
    wake: Box<dyn Fn() + Send + Sync>,
}
/// The CJK font the remote serves, for the window (it has no HTTP to fetch it with).
pub fn cjk_font() -> io::Result<Vec<u8>> {
    assets::cjk_font()
}
async fn local(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if !is_local_network_ip(peer.ip()) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(next.run(req).await)
}
async fn asset<I: RemoteInstrument>(
    State(s): State<Arc<Shared<I>>>,
    uri: Uri,
    h: HeaderMap,
) -> Result<Response, StatusCode> {
    tokio::task::spawn_blocking(move || assets::serve(s.dir.as_deref(), uri.path(), &h))
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}
async fn upgrade<I: RemoteInstrument>(
    State(s): State<Arc<Shared<I>>>,
    headers: HeaderMap,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    ws: WebSocketUpgrade,
) -> Response {
    if !auth::valid_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| connection(s, socket, Some(peer.ip())))
}
impl<I: RemoteInstrument> Shared<I> {
    fn values(&self) -> impl Iterator<Item = ParamValue> + '_ {
        I::PARAMETERS
            .entries()
            .iter()
            .zip(self.instrument.store().cells())
            .map(|(d, c)| ParamValue {
                id: d.id,
                value: c.applied_value(),
            })
    }
    fn broadcast(&self, msg: S) {
        let _ = self
            .events
            .send((serde_json::to_string(&msg).unwrap(), None));
    }
    fn broadcast_models(&self, disabled_reasons: Vec<(u32, String)>) {
        let public = self.models_changed(disabled_reasons.clone(), false);
        let paired = self.models_changed(disabled_reasons, true);
        let _ = self.events.send((
            serde_json::to_string(&public).unwrap(),
            Some(serde_json::to_string(&paired).unwrap()),
        ));
    }
    /// The model list as a client may see it: keys are opaque for all, and filesystem
    /// paths (folder, scan warnings, load errors) are for paired clients only.
    fn models(&self, paired: bool) -> ModelsStateWire {
        let mut models = ModelsStateWire::read(&self.manager);
        let mut known = self.model_keys.lock().unwrap_or_else(|p| p.into_inner());
        let mut hide = |key: &mut String| {
            if key.starts_with("builtin:") {
                return;
            }
            let index = known.iter().position(|k| *k == *key).unwrap_or_else(|| {
                known.push(key.clone());
                known.len() - 1
            });
            *key = format!("m{index}");
        };
        for entry in &mut models.models {
            hide(&mut entry.key);
        }
        hide(&mut models.active_key);
        for key in [&mut models.slot_a, &mut models.slot_b]
            .into_iter()
            .flatten()
        {
            hide(key);
        }
        if !paired {
            models.user_models_dir = None;
            models.warnings.clear();
            if let ModelSwitchStatusWire::Failed(_, message) = &mut models.status {
                message.clear();
            }
        }
        models
    }
    fn model_key(&self, wire: String) -> Result<String, String> {
        if wire.starts_with("builtin:") {
            return Ok(wire);
        }
        let known = self.model_keys.lock().unwrap_or_else(|p| p.into_inner());
        wire.strip_prefix('m')
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| known.get(n).cloned())
            .ok_or_else(|| "Unknown model".into())
    }
    fn reasons(&self) -> Vec<(u32, String)> {
        I::PARAMETERS
            .entries()
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                self.instrument
                    .param_disabled_reason(i)
                    .map(|key| (d.id, key.into()))
            })
            .collect()
    }
    fn models_changed(&self, disabled_reasons: Vec<(u32, String)>, paired: bool) -> S {
        S::ModelsChanged {
            models: self.models(paired),
            title: self.instrument.title(),
            attribution: self.instrument.attribution().unwrap_or_default(),
            piano_init: self.instrument.piano_init(),
            disabled_reasons,
        }
    }
    fn hello(&self, paired: bool) -> S {
        S::Hello {
            models: self.models(paired),
            disabled_reasons: self.reasons(),
            protocol_version: PROTOCOL_VERSION,
            instrument_id: I::INFO.id.into(),
            instrument_name: I::INFO.name.into(),
            title: self.instrument.title(),
            attribution: self.instrument.attribution().unwrap_or_default(),
            paired,
            params: I::PARAMETERS
                .entries()
                .iter()
                .map(ParamSpec::from_desc)
                .collect(),
            values: self.values().collect(),
            transpose: self.transpose.load(Relaxed),
            inverted_pedals: self.pedals.polarity.load(),
            piano: self.instrument.piano_init(),
            cjk_font_url: Some(assets::font_url()),
        }
    }
}
async fn poll<I: RemoteInstrument>(s: Arc<Shared<I>>) {
    let mut last: Vec<_> = s.values().collect();
    let mut shift = s.transpose.load(Relaxed);
    let mut inverted = s.pedals.polarity.load();
    let mut generation = s.manager.generation();
    let mut reasons = s.reasons();
    let idle = S::Telemetry {
        active_voices: 0,
        active_partials: 0,
        latency_samples: 0,
        sample_rate_hz: 0,
        cpu_load_percent: 0.,
        held: [0; 4],
        sounding: [0; 4],
        sustain: 0,
        sostenuto: false,
        soft: 0,
        peaks: [0.; 2],
        rotor_hz: None,
    };
    let mut previous = idle.clone();
    let mut clients = 0;
    loop {
        while s.events.receiver_count() == 0 {
            s.wake.notified().await;
            clients = 0;
        }
        // A newly connected client needs the current pedals even when idle.
        let current = s.events.receiver_count();
        if current > clients {
            previous = idle.clone();
        }
        clients = current;
        let changes: Vec<_> = last
            .iter_mut()
            .zip(s.values())
            .filter_map(|(old, v)| {
                if old.value.to_bits() == v.value.to_bits() {
                    None
                } else {
                    *old = v;
                    Some(v)
                }
            })
            .collect();
        match changes.as_slice() {
            [] => {}
            [v] => s.broadcast(S::ParamChanged {
                id: v.id,
                value: v.value,
            }),
            _ => s.broadcast(S::ParamsChanged { values: changes }),
        }
        let transpose = s.transpose.load(Relaxed);
        if transpose != shift {
            shift = transpose;
            s.broadcast(S::TransposeChanged { transpose });
        }
        let inverted_pedals = s.pedals.polarity.load();
        if inverted_pedals != inverted {
            inverted = inverted_pedals;
            s.broadcast(S::InvertedPedalsChanged { inverted_pedals });
        }
        let current = s.manager.generation();
        let next = s.reasons();
        if generation != current {
            generation = current;
            s.broadcast_models(next.clone());
        } else if next != reasons {
            s.broadcast(S::DisabledReasonsChanged {
                disabled_reasons: next.clone(),
            });
        }
        reasons = next;
        let t = &s.telemetry;
        let held = t.held.each_ref().map(|a| a.load(Relaxed));
        let sounding = t.sounding.each_ref().map(|a| a.load(Relaxed));
        let peaks = t.take_peaks();
        let instruments_instrument::EngineTelemetry {
            active_voices,
            active_partials,
            latency_samples,
            sample_rate_hz,
            cpu_load_percent,
        } = t.engine.read();
        let frame = S::Telemetry {
            active_voices,
            active_partials,
            latency_samples,
            sample_rate_hz,
            cpu_load_percent,
            held,
            sounding,
            peaks,
            sustain: t.sustain.load(Relaxed),
            sostenuto: t.sostenuto.load(Relaxed),
            soft: t.soft.load(Relaxed),
            rotor_hz: t.rotor_hz(),
        };
        if held != [0; 4] || sounding != [0; 4] || peaks != [0.; 2] || previous != frame {
            previous = frame.clone();
            s.broadcast(frame);
        }
        // MIDI is polled on the clock. Browser writes also wake us immediately.
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(33)) => {},
            _ = s.wake.notified() => {},
        }
    }
}
/// The keys a client holds, by key code, with the MIDI channel and key each was played at.
#[derive(Default)]
struct Notes {
    input: Option<Input>,
    held: BTreeMap<u8, (u8, u8)>,
}
impl Notes {
    fn on(
        &mut self,
        ports: &Mutex<Ports>,
        key: u8,
        (channel, note): (u8, u8),
        velocity: u8,
    ) -> Result<(), String> {
        if self.input.is_none() {
            self.input = ports.lock().unwrap_or_else(|p| p.into_inner()).add_screen();
        }
        let port = self.input.as_mut().ok_or("No free MIDI input")?;
        port.send(&[0x90 | channel, note, velocity.clamp(1, 127)]);
        self.held.insert(key, (channel, note));
        Ok(())
    }
    fn off(&mut self, key: u8) {
        if let Some((channel, note)) = self.held.remove(&key)
            && let Some(port) = &mut self.input
        {
            port.send(&[0x80 | channel, note, 0]);
        }
    }
    fn release(&mut self) {
        while let Some((&key, _)) = self.held.first_key_value() {
            self.off(key);
        }
    }
}
impl Drop for Notes {
    fn drop(&mut self) {
        self.release()
    }
}
fn apply<I: RemoteInstrument>(
    s: &Shared<I>,
    notes: &mut Notes,
    msg: C,
) -> Result<Option<S>, String> {
    let index = |id| I::PARAMETERS.index(id).ok_or("Unknown parameter");
    // Errors name no model key: those contain paths.
    let action = |a: ModelAction| {
        a.apply(&s.manager, || s.paths.scan::<I>())
            .map_err(|_| "Model not available".to_string())
    };
    match msg {
        C::SelectModel { key } => action(ModelAction::Select(s.model_key(key)?))?,
        C::AssignAbSlot { is_b, key } => {
            let key = s.model_key(key)?;
            action(if is_b {
                ModelAction::AssignSlotB(key)
            } else {
                ModelAction::AssignSlotA(key)
            })?
        }
        C::ToggleAb => action(ModelAction::ToggleAb)?,
        C::SetParam { id, value } if value.is_finite() => {
            s.instrument.store().cells()[index(id)?].set_from_host(value);
            s.wake.notify_one();
        }
        C::GestureEnd { id } => {
            let cell = &s.instrument.store().cells()[index(id)?];
            return Ok(Some(S::ParamChanged {
                id,
                value: cell.applied_value(),
            }));
        }
        C::GestureBegin { id } => {
            index(id)?;
        }
        C::SetTranspose { transpose } => {
            use instruments_params::MAX_TRANSPOSE;
            s.transpose
                .store(transpose.clamp(-MAX_TRANSPOSE, MAX_TRANSPOSE), Relaxed);
            s.wake.notify_one();
        }
        C::SetNoteEdits { .. } | C::SetStringEdits { .. } => {
            let note = matches!(msg, C::SetNoteEdits { .. });
            match msg {
                C::SetNoteEdits { edits } => s.instrument.apply_note_edits(&edits)?,
                C::SetStringEdits { edits } => s.instrument.apply_string_edits(&edits)?,
                _ => unreachable!(),
            }
            if let Some(p) = s.instrument.piano_init() {
                s.broadcast(S::PianoEditsChanged {
                    note_edits: note.then_some(p.note_edits),
                    string_edits: (!note).then_some(p.string_edits),
                    mts_has_master: None,
                    mts_scale_name: None,
                    scala_name: None,
                    scala_description: None,
                    scala_has_mapping: None,
                });
            }
        }
        C::NoteOn { key, velocity } if velocity > 0 => {
            let address = s.instrument.midi_address(key).ok_or("Unknown key")?;
            notes.on(&s.ports, key, address, velocity)?;
        }
        // Ends at the address it was played at: another model may lack the key by now.
        C::NoteOn { key, .. } | C::NoteOff { key } => {
            if !notes.held.contains_key(&key) {
                s.instrument.midi_address(key).ok_or("Unknown key")?;
            }
            notes.off(key);
        }
        C::ReleaseAllNotes => notes.release(),
        _ => return Err("Invalid message".into()),
    }
    Ok(None)
}
/// What a connection receives.
enum Frame {
    Text(String),
    Pong,
    Skip,
    Closed,
}
/// One client's connection: a WebSocket, or the window's in-process channel.
trait Link: Send + 'static {
    /// Does the client need pinging to find out it vanished (a phone leaving the Wi-Fi).
    const HEARTBEAT: bool;
    fn send(&mut self, json: String) -> impl Future<Output = bool> + Send;
    fn recv(&mut self) -> impl Future<Output = Frame> + Send;
    fn ping(&mut self) -> impl Future<Output = bool> + Send;
    fn close(&mut self) -> impl Future<Output = ()> + Send;
}
impl Link for WebSocket {
    const HEARTBEAT: bool = true;
    async fn send(&mut self, json: String) -> bool {
        write(self, Message::Text(json.into())).await
    }
    async fn recv(&mut self) -> Frame {
        match WebSocket::recv(self).await {
            Some(Ok(Message::Text(data))) => Frame::Text(data.to_string()),
            Some(Ok(Message::Pong(_))) => Frame::Pong,
            Some(Ok(Message::Ping(_))) => Frame::Skip,
            _ => Frame::Closed,
        }
    }
    async fn ping(&mut self) -> bool {
        write(self, Message::Ping(Default::default())).await
    }
    async fn close(&mut self) {
        write(self, Message::Close(None)).await;
    }
}
impl Link for LocalLink {
    const HEARTBEAT: bool = false;
    async fn send(&mut self, json: String) -> bool {
        let sent = self.tx.send(json).is_ok();
        (self.wake)();
        sent
    }
    async fn recv(&mut self) -> Frame {
        self.rx.recv().await.map_or(Frame::Closed, Frame::Text)
    }
    async fn ping(&mut self) -> bool {
        true
    }
    async fn close(&mut self) {}
}
async fn write(socket: &mut WebSocket, frame: Message) -> bool {
    matches!(
        tokio::time::timeout(Duration::from_secs(5), socket.send(frame)).await,
        Ok(Ok(()))
    )
}
/// Serves one client. `peer_ip` is `None` for the window, which is trusted: paired from the
/// start, with nothing to pair.
async fn connection<I: RemoteInstrument, L: Link>(
    s: Arc<Shared<I>>,
    mut socket: L,
    peer_ip: Option<IpAddr>,
) {
    let mut events = s.events.subscribe();
    s.wake.notify_one();
    let mut paired = peer_ip.is_none();
    if !socket
        .send(serde_json::to_string(&s.hello(paired)).unwrap())
        .await
    {
        return;
    }
    let mut failures = 0;
    let mut notes = Notes::default();
    // A vanished Wi-Fi peer may never send a TCP close. Bound how long its
    // MIDI port and notes survive in the absence of pong frames.
    let mut heartbeat = tokio::time::interval(Duration::from_secs(10));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    heartbeat.tick().await;
    let mut awaiting_pong = false;
    loop {
        let msg = tokio::select! {
            _ = heartbeat.tick(), if L::HEARTBEAT => {
                if awaiting_pong || !socket.ping().await { break; }
                awaiting_pong = true;
                continue;
            }
            event = events.recv() => {
                match event {
                    Ok((public, private)) => {
                        let json = private.filter(|_| paired).unwrap_or(public);
                        if !socket.send(json).await {break;}
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        // Skip queued deltas older than the snapshot.
                        events = events.resubscribe();
                        let params = S::ParamsChanged { values:s.values().collect() };
                        let transpose = S::TransposeChanged { transpose:s.transpose.load(Relaxed) };
                        let pedals = S::InvertedPedalsChanged { inverted_pedals: s.pedals.polarity.load() };
                        if !socket.send(serde_json::to_string(&s.models_changed(s.reasons(), paired)).unwrap()).await || !socket.send(serde_json::to_string(&params).unwrap()).await
                            || !socket.send(serde_json::to_string(&transpose).unwrap()).await
                            || !socket.send(serde_json::to_string(&pedals).unwrap()).await {break;}
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
                continue;
            }
            frame = socket.recv() => match frame {
                Frame::Text(data) => serde_json::from_str::<C>(&data),
                Frame::Pong => {awaiting_pong=false;continue;}
                Frame::Skip => continue,
                Frame::Closed => break,
            }
        };
        let reply = match msg {
            Ok(C::Pair { code }) => {
                use auth::AuthOutcome;
                let outcome = match (peer_ip, &s.code) {
                    (None, _) => AuthOutcome::Ok,
                    (Some(ip), Some(expected)) => s
                        .attempts
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .verify(ip, expected, &code),
                    (Some(_), None) => AuthOutcome::Wrong,
                };
                let error = match outcome {
                    AuthOutcome::Ok => None,
                    AuthOutcome::Wrong => Some("Incorrect pairing code".into()),
                    AuthOutcome::RateLimited => {
                        Some("Too many failed attempts; wait before retrying".into())
                    }
                };
                paired = outcome == AuthOutcome::Ok;
                if !paired {
                    notes.release();
                    failures += 1;
                }
                S::Paired {
                    ok: paired,
                    error,
                    rate_limited: outcome == AuthOutcome::RateLimited,
                }
            }
            Ok(C::GetPhysicalValues { note }) => {
                let values = if (21..=108).contains(&note) {
                    let shared = s.clone();
                    tokio::task::spawn_blocking(move || shared.instrument.physical_values(note))
                        .await
                        .ok()
                        .flatten()
                        .and_then(|v| serde_json::to_value(v).ok())
                        .unwrap_or_default()
                } else {
                    serde_json::Value::Null
                };
                S::PhysicalValues { note, values }
            }
            Ok(_) if !paired => S::Error {
                code: "unauthorized".into(),
                message: "Pairing required before changing settings".into(),
            },
            Ok(msg @ (C::GetSetup | C::SetSetup { .. })) => {
                let Some(setup) = s.setup.get().cloned() else {
                    let reply = S::Error {
                        code: "invalid".into(),
                        message: "This app has no audio setup to change".into(),
                    };
                    if !socket.send(serde_json::to_string(&reply).unwrap()).await {
                        break;
                    }
                    continue;
                };
                let answer = match msg {
                    C::SetSetup { base, choice } => setup.set(base, choice).await,
                    _ => setup.get().await,
                };
                match answer {
                    Some(setup) => S::SetupChanged { setup },
                    None => S::Error {
                        code: "invalid".into(),
                        message: "The audio has stopped".into(),
                    },
                }
            }
            Ok(C::SetPedalInverted { pedal, inverted }) => {
                // Saving writes the map file: keep it off the runtime thread.
                let shared = s.clone();
                let saved = tokio::task::spawn_blocking(move || {
                    let saved = shared.pedals.set(pedal.into(), inverted);
                    shared.wake.notify_one();
                    saved.map_err(|error| eprintln!("Cannot save the pedal polarity: {error}"))
                });
                match saved.await {
                    Ok(Ok(())) => continue,
                    _ => S::Error {
                        code: "invalid".into(),
                        message: "The pedal polarity could not be saved".into(),
                    },
                }
            }
            Ok(C::RescanModels) => {
                // Discovery reads directories: keep it off the runtime thread.
                let shared = s.clone();
                let scan = tokio::task::spawn_blocking(move || {
                    ModelAction::Rescan.apply(&shared.manager, || shared.paths.scan::<I>())
                });
                match scan.await {
                    Ok(Ok(())) => continue,
                    _ => S::Error {
                        code: "invalid".into(),
                        message: "Rescan failed".into(),
                    },
                }
            }
            Ok(msg) => match apply(&s, &mut notes, msg) {
                Ok(None) => continue,
                Ok(Some(reply)) => reply,
                Err(message) => S::Error {
                    code: "invalid".into(),
                    message,
                },
            },
            Err(_) => S::Error {
                code: "invalid".into(),
                message: "Invalid message".into(),
            },
        };
        if !socket.send(serde_json::to_string(&reply).unwrap()).await {
            break;
        }
        // What was withheld before pairing.
        if matches!(reply, S::Paired { ok: true, .. }) {
            let update = s.models_changed(s.reasons(), true);
            if !socket.send(serde_json::to_string(&update).unwrap()).await {
                break;
            }
        }
        if failures >= 5 {
            socket.close().await;
            break;
        }
    }
}
