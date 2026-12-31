//! The scripts and the style sheet the pages load, built into the program, at `/assets/…`.

use std::sync::Arc;

use axum::Router;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::http::AppState;

const JS: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";

/// Every file, by its path under `/assets/`, with its content type.
const FILES: &[(&str, &str, &str)] = &[
    ("overlay.js", include_str!("../assets/overlay.js"), JS),
    (
        "overlay-options.js",
        include_str!("../assets/overlay-options.js"),
        JS,
    ),
    (
        "overlay-view.js",
        include_str!("../assets/overlay-view.js"),
        JS,
    ),
    ("control.js", include_str!("../assets/control.js"), JS),
    (
        "i18n.js",
        // One file for the pages; kept as three so each stays short.
        concat!(
            include_str!("../assets/i18n/uk.js"),
            include_str!("../assets/i18n/en.js"),
            include_str!("../assets/i18n.js")
        ),
        JS,
    ),
    ("zip.js", include_str!("../assets/zip.js"), JS),
    ("chroma.js", include_str!("../assets/chroma.js"), JS),
    ("effects.js", include_str!("../assets/effects.js"), JS),
    ("costumes.js", include_str!("../assets/costumes.js"), JS),
    (
        "expressions.js",
        include_str!("../assets/expressions.js"),
        JS,
    ),
    ("animation.js", include_str!("../assets/animation.js"), JS),
    ("mic.js", include_str!("../assets/mic.js"), JS),
    ("bounce.js", include_str!("../assets/bounce.js"), JS),
    ("tint.js", include_str!("../assets/tint.js"), JS),
    ("motion.js", include_str!("../assets/motion.js"), JS),
    ("clip.js", include_str!("../assets/clip.js"), JS),
    ("layout.js", include_str!("../assets/layout.js"), JS),
    ("bend.js", include_str!("../assets/bend.js"), JS),
    ("shade.js", include_str!("../assets/shade.js"), JS),
    ("mouths.js", include_str!("../assets/mouths.js"), JS),
    ("face.js", include_str!("../assets/face.js"), JS),
    ("sheets.js", include_str!("../assets/sheets.js"), JS),
    (
        "mic-worklet.js",
        include_str!("../assets/mic-worklet.js"),
        JS,
    ),
    ("vowel-ear.js", include_str!("../assets/vowel-ear.js"), JS),
    ("mic-vowels.js", include_str!("../assets/mic-vowels.js"), JS),
    (
        "effects-core.js",
        include_str!("../assets/effects-core.js"),
        JS,
    ),
    ("redeems.js", include_str!("../assets/redeems.js"), JS),
    ("editor.js", include_str!("../assets/editor.js"), JS),
    ("voice.js", include_str!("../assets/voice.js"), JS),
    ("voice-ears.js", include_str!("../assets/voice-ears.js"), JS),
    // The official LiveKit browser client, unchanged (see `assets/vendor/README.md`).
    (
        "vendor/livekit-client.umd.js",
        include_str!("../assets/vendor/livekit-client.umd.js"),
        JS,
    ),
    (
        "editor-core.js",
        include_str!("../assets/editor-core.js"),
        JS,
    ),
    (
        "editor-texts.js",
        include_str!("../assets/editor-texts.js"),
        JS,
    ),
    (
        "chroma-panel.js",
        include_str!("../assets/chroma-panel.js"),
        JS,
    ),
    ("guest.js", include_str!("../assets/guest.js"), JS),
    ("guest-mic.js", include_str!("../assets/guest-mic.js"), JS),
    ("guest-pair.js", include_str!("../assets/guest-pair.js"), JS),
    ("review.js", include_str!("../assets/review.js"), JS),
    ("style.css", include_str!("../assets/style.css"), CSS),
];

/// The built-in effect sounds (`builtin:<name>` in an effect), made by
/// `tools/sounds/make_sounds.py`: FluxTuber's own, under its licence.
const SOUNDS: &[(&str, &[u8])] = &[
    ("splat", include_bytes!("../assets/sounds/splat.wav")),
    ("bonk", include_bytes!("../assets/sounds/bonk.wav")),
    ("boing", include_bytes!("../assets/sounds/boing.wav")),
    ("pop", include_bytes!("../assets/sounds/pop.wav")),
    ("twinkle", include_bytes!("../assets/sounds/twinkle.wav")),
    ("whoosh", include_bytes!("../assets/sounds/whoosh.wav")),
];

pub fn routes() -> Router<Arc<AppState>> {
    let router = FILES
        .iter()
        .fold(Router::new(), |router, &(path, body, content_type)| {
            router.route(
                &format!("/assets/{path}"),
                get(move || asset(body, content_type)),
            )
        });
    SOUNDS.iter().fold(router, |router, &(name, bytes)| {
        router.route(
            &format!("/assets/sounds/{name}.wav"),
            get(move || async move {
                (
                    [
                        (header::CONTENT_TYPE, "audio/wav"),
                        (header::CACHE_CONTROL, "max-age=86400"),
                    ],
                    bytes,
                )
                    .into_response()
            }),
        )
    })
}

/// One built-in file by its path under `/assets/`, for routers that serve only a few.
pub(crate) async fn asset_named(path: &str) -> Response {
    match FILES.iter().find(|(p, _, _)| *p == path) {
        Some(&(_, body, content_type)) => asset(body, content_type).await,
        None => axum::http::StatusCode::NOT_FOUND.into_response(),
    }
}

/// A built-in page.
pub(crate) fn html(body: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

/// A built-in file. `no-cache` makes the browser ask again each time, so a new version of the
/// program is used at once; the files are small and come from the same computer.
pub(crate) async fn asset(body: &'static str, content_type: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_built_in_sound_is_served() {
        let names: Vec<&str> = super::SOUNDS.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, fluxtuber_format::effect::check::BUILTIN_SOUNDS);
        for (name, bytes) in super::SOUNDS {
            assert_eq!(
                fluxtuber_format::effect::SoundKind::sniff(bytes),
                Some(fluxtuber_format::effect::SoundKind::Wav),
                "{name}"
            );
        }
    }
}
