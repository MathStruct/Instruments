//! The browser entry point (T-027): finds the canvas, starts eframe's [`WebRunner`] and
//! reports failures into the page, readable on a phone without DevTools.

use eframe::WebRunner;
use wasm_bindgen::prelude::*;

use crate::{CANVAS_ID, WebSpikeApp};

/// eframe 0.37 calls [`eframe::App::ui`] with a root `Ui` covering the viewport; the spike's
/// shell draws into it directly (the plugin's `egui_baseview::App` has the same shape).
impl eframe::App for WebSpikeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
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
                    Ok(Box::new(WebSpikeApp::new()))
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
