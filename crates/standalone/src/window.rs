//! The editor in its own window where there is a screen (T-112 B, ADR-0008 point 4).
//!
//! The window runs the web remote's editor ([`RemoteApp`]) natively, connected to the same
//! remote server through an in-process channel instead of a WebSocket ([`LocalClient`]). The
//! person at the screen is trusted, so the window is paired from the start. Window and phone
//! therefore show the same pages, *Setup* included, and change the engine the same way.

use crate::web::{LocalClient, Remote};
use instruments_gui::i18n::{self, Language};
use instruments_remote_ui::{ConnectionStatus, RemoteApp};
use std::{
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};

/// The 𝄞 icon of the window and the desktop entry.
const ICON: &[u8] = include_bytes!("../../../release/icon/icon-256.png");

/// The language the editor starts in: `INSTRUMENTS_LANGUAGE`, else the session's locale.
fn language(var: impl Fn(&str) -> Option<String>) -> Language {
    if let Some(language) = var("INSTRUMENTS_LANGUAGE")
        .as_deref()
        .and_then(Language::from_tag)
    {
        return language;
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(&var)
        .find(|v| !v.is_empty())
        .map_or(Language::English, |locale| Language::from_locale(&locale))
}

struct Window {
    app: RemoteApp,
    client: LocalClient,
    /// Set when the app is to end without the window being closed (signal, audio failure).
    stop: &'static AtomicBool,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.stop.load(Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // Notices the stop flag even while nothing else repaints.
        ctx.request_repaint_after(Duration::from_millis(250));
        let mut connected = true;
        loop {
            match self.client.try_recv() {
                Ok(Some(msg)) => self.app.handle_server_message(msg),
                Ok(None) => break,
                Err(_) => {
                    connected = false;
                    break;
                }
            }
        }
        if !connected {
            self.app
                .set_connection_status(ConnectionStatus::Disconnected { retry_in_secs: 0 });
        }
        self.app.draw(ui);
        for msg in self.app.take_outgoing() {
            self.client.send(&msg);
        }
        if self.app.take_cjk_font_request().is_some() {
            self.app
                .install_cjk_font_bytes(&ctx, crate::web::cjk_font().map_err(|e| e.to_string()));
        }
    }
}

/// Opens the window and returns when it is closed, or when `stop` is set.
pub fn run(remote: &Remote, title: &str, stop: &'static AtomicBool) -> Result<(), String> {
    i18n::set_language(language(|name| std::env::var(name).ok()));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_app_id("instruments-standalone")
        .with_inner_size([1100., 680.])
        .with_min_inner_size([360., 420.]);
    match eframe::icon_data::from_png_bytes(ICON) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(error) => eprintln!("Window icon unavailable: {error}"),
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            instruments_gui::configure(&cc.egui_ctx);
            let ctx = cc.egui_ctx.clone();
            let client = remote.connect_local(move || ctx.request_repaint());
            let mut app = RemoteApp::new();
            app.set_local(true);
            eprintln!("Window open: {}", cc.egui_ctx.pixels_per_point());
            Ok(Box::new(Window { app, client, stop }))
        }),
    )
    .map_err(|e| format!("could not open the window: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_from_the_environment() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert_eq!(language(env(&[])), Language::English);
        assert_eq!(language(env(&[("LANG", "de_DE.UTF-8")])), Language::German);
        assert_eq!(
            language(env(&[("LANG", "de_DE.UTF-8"), ("LC_ALL", "zh_CN.UTF-8")])),
            Language::SimplifiedChinese
        );
        assert_eq!(
            language(env(&[
                ("LANG", "de_DE.UTF-8"),
                ("INSTRUMENTS_LANGUAGE", "en")
            ])),
            Language::English
        );
    }

    #[test]
    fn the_icon_decodes() {
        assert!(eframe::icon_data::from_png_bytes(ICON).is_ok());
    }
}
