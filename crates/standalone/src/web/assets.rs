use axum::{
    body::Body,
    http::{HeaderMap, StatusCode, header::*},
    response::Response,
};
use std::{fs, io::Read, path::Path};
include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));
pub(super) fn font_url() -> String {
    FONT.into()
}

/// The embedded CJK font, unpacked.
pub(super) fn cjk_font() -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(&include_bytes!(concat!(env!("OUT_DIR"), "/cjk.ttf.gz"))[..])
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn disk(root: &Path, file: &str) -> Option<(Vec<u8>, bool)> {
    let root = root.canonicalize().ok()?;
    for gzip in [true, false] {
        let path = root.join(if gzip {
            format!("{file}.gz")
        } else {
            file.into()
        });
        if let Ok(path) = path.canonicalize()
            && path.starts_with(&root)
            && path.is_file()
        {
            return Some((fs::read(path).ok()?, gzip));
        }
    }
    None
}

pub(super) fn serve(
    root: Option<&Path>,
    path: &str,
    headers: &HeaderMap,
) -> Result<Response, StatusCode> {
    let index = matches!(path, "/" | "/index.html");
    let file = if index {
        "index.html"
    } else {
        let name = path.strip_prefix("/assets/").ok_or(StatusCode::NOT_FOUND)?;
        if name.is_empty()
            || name.starts_with('.')
            || name.contains("..")
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(StatusCode::NOT_FOUND);
        }
        &path[1..]
    };
    let mime = match file.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "application/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("ttf") => "font/ttf",
        Some("css") => "text/css; charset=utf-8",
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let (mut bytes, gzip) = if path == FONT {
        (
            include_bytes!(concat!(env!("OUT_DIR"), "/cjk.ttf.gz")).to_vec(),
            true,
        )
    } else if let Some(dir) = root {
        disk(dir, file).ok_or(StatusCode::NOT_FOUND)?
    } else if let Some((_, data)) = BUNDLE.iter().find(|(name, _)| *name == file) {
        (data.to_vec(), true)
    } else if index {
        (b"<!doctype html><title>Instruments</title>Build the remote with scripts/build-web-remote.sh and pass --web-dir target/web-remote or rebuild with INSTRUMENTS_WEB_DIR set.".to_vec(),false)
    } else {
        return Err(StatusCode::NOT_FOUND);
    };
    let accepts = headers
        .get_all(ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|v| {
            let mut parts = v.split(';');
            parts.next().unwrap().trim().eq_ignore_ascii_case("gzip")
                && parts.all(|p| {
                    p.trim()
                        .strip_prefix("q=")
                        .and_then(|q| q.parse::<f32>().ok())
                        .is_some_and(|q| q > 0.)
                })
        });
    let mut response = Response::builder()
        .header(CONTENT_TYPE, mime)
        .header(VARY, "Accept-Encoding")
        .header(
            CACHE_CONTROL,
            if index {
                "no-cache"
            } else {
                "public, max-age=31536000, immutable"
            },
        );
    if gzip && accepts {
        response = response.header(CONTENT_ENCODING, "gzip")
    } else if gzip {
        let mut plain = vec![];
        flate2::read::GzDecoder::new(bytes.as_slice())
            .read_to_end(&mut plain)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        bytes = plain;
    }
    Ok(response.body(Body::from(bytes)).unwrap())
}
