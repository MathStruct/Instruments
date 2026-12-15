use crate::{C, CANVAS_ID, ConnectionStatus, Language, PROTOCOL_VERSION, RemoteApp, S, i18n};
use eframe::WebRunner;
use std::{cell::RefCell, rc::Rc, time::Duration};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{MessageEvent, WebSocket};
use web_time::Instant;
const STORAGE: &str = "instruments.pairing_code";
struct Socket {
    ws: WebSocket,
    _messages: Closure<dyn FnMut(MessageEvent)>,
    inbox: Rc<RefCell<Vec<S>>>,
}
impl Drop for Socket {
    fn drop(&mut self) {
        self.ws.set_onmessage(None);
        let _ = self.ws.close();
    }
}
impl Socket {
    fn connect(ctx: egui::Context) -> Result<Self, JsValue> {
        let location = web_sys::window().unwrap().location();
        let scheme = if location.protocol()? == "https:" {
            "wss"
        } else {
            "ws"
        };
        let ws = WebSocket::new(&format!("{scheme}://{}/ws", location.host()?))?;
        let inbox = Rc::new(RefCell::new(Vec::new()));
        let messages = inbox.clone();
        let connection = ws.clone();
        let callback = Closure::wrap(Box::new(move |event: MessageEvent| {
            if let Some(json) = event.data().as_string()
                && let Ok(msg) = serde_json::from_str(&json)
            {
                // Background tabs can suspend animation frames while messages
                // keep arriving. Reconnect for a fresh Hello on overflow.
                let mut queue = messages.borrow_mut();
                if queue.len() >= 256 {
                    let _ = connection.close();
                } else {
                    queue.push(msg);
                }
                ctx.request_repaint();
            }
        }) as Box<dyn FnMut(MessageEvent)>);
        ws.set_onmessage(Some(callback.as_ref().unchecked_ref()));
        Ok(Self {
            ws,
            _messages: callback,
            inbox,
        })
    }
}
async fn fetch(url: String) -> Result<Vec<u8>, JsValue> {
    let response = JsFuture::from(web_sys::window().unwrap().fetch_with_str(&url))
        .await?
        .dyn_into::<web_sys::Response>()?;
    if !response.ok() {
        return Err("Font unavailable".into());
    }
    let bytes = JsFuture::from(response.array_buffer()?).await?;
    Ok(js_sys::Uint8Array::new(&bytes).to_vec())
}
type FontResult = Rc<RefCell<Option<Result<Vec<u8>, String>>>>;
struct Browser {
    app: RemoteApp,
    socket: Option<Socket>,
    retry: Instant,
    delay: u32,
    storage: Option<web_sys::Storage>,
    pending: Option<String>,
    font: FontResult,
}
impl Browser {
    fn new() -> Self {
        let window = web_sys::window().unwrap();
        if let Some(locale) = window.navigator().language() {
            i18n::set_language(Language::from_locale(&locale));
        }
        Self {
            app: RemoteApp::new(),
            socket: None,
            retry: Instant::now(),
            delay: 1,
            storage: window.local_storage().ok().flatten(),
            pending: None,
            font: Default::default(),
        }
    }
    fn disconnect(&mut self) {
        self.socket = None;
        self.pending = None;
        self.retry = Instant::now() + Duration::from_secs(self.delay.into());
        self.app
            .set_connection_status(ConnectionStatus::Disconnected {
                retry_in_secs: self.delay,
            });
        self.delay = (self.delay * 2).min(10);
    }
    fn receive(&mut self, msg: S) {
        match &msg {
            S::Hello {
                paired: false,
                protocol_version: PROTOCOL_VERSION,
                ..
            } => {
                self.delay = 1;
                self.app.handle_server_message(msg);
                if let Some(code) = self
                    .storage
                    .as_ref()
                    .and_then(|s| s.get_item(STORAGE).ok().flatten())
                {
                    self.app.submit_pairing_code(&code);
                }
                return;
            }
            S::Paired {
                ok, rate_limited, ..
            } => {
                if let Some(s) = &self.storage {
                    if *ok {
                        if let Some(code) = self.pending.take() {
                            let _ = s.set_item(STORAGE, &code);
                        }
                    } else {
                        self.pending = None;
                        if !rate_limited {
                            let _ = s.remove_item(STORAGE);
                        }
                    }
                }
            }
            _ => {}
        }
        self.app.handle_server_message(msg);
    }
}
impl eframe::App for Browser {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint_after(Duration::from_millis(250));
        if self.socket.is_none() && Instant::now() >= self.retry {
            self.app.set_connection_status(ConnectionStatus::Connecting);
            match Socket::connect(ctx.clone()) {
                Ok(s) => self.socket = Some(s),
                Err(_) => self.disconnect(),
            }
        }
        if let Some(s) = &self.socket {
            let closed = s.ws.ready_state() >= WebSocket::CLOSING;
            let messages = std::mem::take(&mut *s.inbox.borrow_mut());
            for msg in messages {
                self.receive(msg);
            }
            if closed {
                self.disconnect();
            }
        }
        if let Some(result) = self.font.borrow_mut().take() {
            self.app.install_cjk_font_bytes(&ctx, result);
        }
        self.app.draw(ui);
        if std::mem::take(&mut self.app.forget) {
            if let Some(s) = &self.storage {
                let _ = s.remove_item(STORAGE);
            }
            self.delay = 1;
            self.disconnect();
            self.retry = Instant::now();
            return;
        }
        for msg in self.app.take_outgoing() {
            if let C::Pair { code } = &msg {
                self.pending = Some(code.clone());
            }
            if let Some(socket) = &self.socket
                && socket
                    .ws
                    .send_with_str(&serde_json::to_string(&msg).unwrap())
                    .is_err()
            {
                self.disconnect();
                break;
            }
        }
        if let Some(url) = self.app.take_cjk_font_request() {
            let result = self.font.clone();
            spawn_local(async move {
                *result.borrow_mut() = Some(
                    fetch(url)
                        .await
                        .map_err(|_| "Chinese font download failed".into()),
                );
                ctx.request_repaint();
            });
        }
    }
}
/// Runs when the WASM module loads: starts the editor on the page's canvas.
#[wasm_bindgen(start)]
pub fn start() {
    let Some(canvas) = canvas(CANVAS_ID) else {
        fail(&format!(
            "This page needs a canvas with the id '{CANVAS_ID}'."
        ));
        return;
    };
    wasm_bindgen_futures::spawn_local(async move {
        let runner = WebRunner::new();
        if let Err(error) = runner
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| {
                    instruments_gui::configure(&cc.egui_ctx);
                    Ok(Box::new(Browser::new()))
                }),
            )
            .await
        {
            fail(&format!(
                "Could not start the editor (WebGL or WebAssembly): {error:?}"
            ));
        } else {
            hide_loading();
        }
    });
}

/// The editor is up: take the page's loading text away.
fn hide_loading() {
    if let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("loading"))
    {
        element.set_attribute("style", "display:none").ok();
    }
}

/// The page's canvas, `None` if the element is missing or not a canvas.
fn canvas(id: &str) -> Option<web_sys::HtmlCanvasElement> {
    web_sys::window()?
        .document()?
        .get_element_by_id(id)?
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .ok()
}

/// Writes `message` into the page's error box (`index.html`).
fn fail(message: &str) {
    if let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id("error"))
    {
        element.set_text_content(Some(message));
        element.set_attribute("style", "display:block").ok();
    }
}
