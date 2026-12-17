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

pub struct WebServer {
    pub local_addr: SocketAddr,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Drop for WebServer {
    fn drop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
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
    telemetry: Arc<RemoteTelemetry>,
    dir: Option<PathBuf>,
    code: String,
    attempts: Mutex<auth::Attempts>,
    events: broadcast::Sender<Event>,
    wake: Notify,
    /// Model keys behind the wire keys `m0`, `m1`, …: keys name filesystem paths.
    model_keys: Mutex<Vec<String>>,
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
    let code = load_or_create_pairing_code(
        settings.pairing_code.as_deref(),
        default_path()
            .map(|p| p.with_file_name("pairing-code"))
            .as_deref(),
    )?;
    let shared = Arc::new(Shared {
        manager: player.model_manager.clone(),
        paths: player.paths.clone(),
        instrument: player.instrument().clone(),
        ports,
        transpose: player.transpose().clone(),
        telemetry: player.telemetry().clone(),
        dir: settings.dir.clone(),
        code: code.clone(),
        attempts: Mutex::default(),
        events: broadcast::channel(128).0,
        wake: Notify::new(),
        model_keys: Mutex::default(),
    });
    let router = Router::new()
        .route("/ws", get(upgrade::<I>))
        .fallback(get(asset::<I>))
        .layer(middleware::from_fn(local))
        .with_state(shared.clone());
    Ok((router, poll(shared), code))
}
pub fn start<I: RemoteInstrument>(
    settings: &Web,
    player: &Player<I>,
    ports: Arc<Mutex<Ports>>,
) -> io::Result<WebServer> {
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
    let local_addr = listener.local_addr()?;
    let (router, poller, code) = router(settings, player, ports)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = {
        let _guard = runtime.enter();
        tokio::net::TcpListener::from_std(listener)?
    };
    let (stop, rx) = oneshot::channel();
    let thread = thread::Builder::new()
        .name("web-remote".into())
        .spawn(move || {
            runtime.block_on(async move {
                tokio::spawn(poller);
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
            })
        })?;
    eprintln!("Web remote listening on http://{local_addr} (pairing code: {code})");
    Ok(WebServer {
        local_addr,
        stop: Some(stop),
        thread: Some(thread),
    })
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
        .on_upgrade(move |socket| connection(s, socket, peer.ip()))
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
            attribution: self.instrument.attribution().unwrap_or_default(),
            piano_init: self.instrument.piano_init(),
            disabled_reasons,
        }
    }
    fn hello(&self) -> S {
        S::Hello {
            models: self.models(false),
            disabled_reasons: self.reasons(),
            protocol_version: PROTOCOL_VERSION,
            instrument_id: I::INFO.id.into(),
            instrument_name: I::INFO.name.into(),
            title: self.instrument.title(),
            attribution: self.instrument.attribution().unwrap_or_default(),
            paired: false,
            params: I::PARAMETERS
                .entries()
                .iter()
                .map(ParamSpec::from_desc)
                .collect(),
            values: self.values().collect(),
            transpose: self.transpose.load(Relaxed),
            piano: self.instrument.piano_init(),
            cjk_font_url: Some(assets::font_url()),
        }
    }
}
async fn poll<I: RemoteInstrument>(s: Arc<Shared<I>>) {
    let mut last: Vec<_> = s.values().collect();
    let mut shift = s.transpose.load(Relaxed);
    let mut generation = s.manager.generation();
    let mut reasons = s.reasons();
    let idle = S::Telemetry {
        active_voices: 0,
        active_partials: 0,
        latency_samples: 0,
        sample_rate_hz: 0,
        cpu_load_percent: 0.,
        held: [0; 2],
        sounding: [0; 2],
        sustain: 0,
        sostenuto: false,
        soft: 0,
        peaks: [0.; 2],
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
        };
        if held != [0; 2] || sounding != [0; 2] || peaks != [0.; 2] || previous != frame {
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
#[derive(Default)]
struct Notes {
    input: Option<Input>,
    held: [u64; 2],
}
impl Notes {
    fn off(&mut self, key: u8) {
        let bits = &mut self.held[usize::from(key / 64)];
        let mask = 1 << (key % 64);
        if *bits & mask != 0 {
            *bits &= !mask;
            if let Some(port) = &mut self.input {
                port.send(&[0x80, key, 0]);
            }
        }
    }
    fn release(&mut self) {
        for key in 0..128 {
            self.off(key)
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
        C::NoteOn { key, velocity: 0 } | C::NoteOff { key } if key < 128 => notes.off(key),
        C::NoteOn { key, velocity } if key < 128 => {
            if notes.input.is_none() {
                notes.input = s.ports.lock().unwrap_or_else(|p| p.into_inner()).add();
            }
            let port = notes.input.as_mut().ok_or("No free MIDI input")?;
            port.send(&[0x90, key, velocity.clamp(1, 127)]);
            notes.held[usize::from(key / 64)] |= 1 << (key % 64);
        }
        C::ReleaseAllNotes => notes.release(),
        _ => return Err("Invalid message".into()),
    }
    Ok(None)
}
async fn send(socket: &mut WebSocket, json: String) -> bool {
    write(socket, Message::Text(json.into())).await
}
async fn write(socket: &mut WebSocket, frame: Message) -> bool {
    matches!(
        tokio::time::timeout(Duration::from_secs(5), socket.send(frame)).await,
        Ok(Ok(()))
    )
}
async fn connection<I: RemoteInstrument>(
    s: Arc<Shared<I>>,
    mut socket: WebSocket,
    peer_ip: IpAddr,
) {
    let mut events = s.events.subscribe();
    s.wake.notify_one();
    if !send(&mut socket, serde_json::to_string(&s.hello()).unwrap()).await {
        return;
    }
    let mut paired = false;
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
            _ = heartbeat.tick() => {
                if awaiting_pong || !write(&mut socket,Message::Ping(Default::default())).await { break; }
                awaiting_pong = true;
                continue;
            }
            event = events.recv() => {
                match event {
                    Ok((public, private)) => {
                        let json = private.filter(|_| paired).unwrap_or(public);
                        if !send(&mut socket,json).await {break;}
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        // Skip queued deltas older than the snapshot.
                        events = events.resubscribe();
                        let params = S::ParamsChanged { values:s.values().collect() };
                        let transpose = S::TransposeChanged { transpose:s.transpose.load(Relaxed) };
                        if !send(&mut socket,serde_json::to_string(&s.models_changed(s.reasons(), paired)).unwrap()).await || !send(&mut socket,serde_json::to_string(&params).unwrap()).await
                            || !send(&mut socket,serde_json::to_string(&transpose).unwrap()).await {break;}
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
                continue;
            }
            frame = socket.recv() => match frame {
                Some(Ok(Message::Text(data))) => serde_json::from_str::<C>(&data),
                Some(Ok(Message::Pong(_))) => {awaiting_pong=false;continue;}
                Some(Ok(Message::Ping(_))) => continue,
                _ => break,
            }
        };
        let reply = match msg {
            Ok(C::Pair { code }) => {
                use auth::AuthOutcome;
                let outcome = s
                    .attempts
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .verify(peer_ip, &s.code, &code);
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
            Ok(_) if !paired => S::Error {
                code: "unauthorized".into(),
                message: "Pairing required before changing settings".into(),
            },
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
        if !send(&mut socket, serde_json::to_string(&reply).unwrap()).await {
            break;
        }
        // What was withheld before pairing.
        if matches!(reply, S::Paired { ok: true, .. }) {
            let update = s.models_changed(s.reasons(), true);
            if !send(&mut socket, serde_json::to_string(&update).unwrap()).await {
                break;
            }
        }
        if failures >= 5 {
            write(&mut socket, Message::Close(None)).await;
            break;
        }
    }
}
