use super::*;
use crate::api::{FaceView, Link, Snapshot};

fn tones(lines: &[Line]) -> Vec<Tone> {
    lines.iter().map(|l| l.tone).collect()
}

#[test]
fn with_the_server_off_only_this_computer_is_told() {
    let found = Found {
        session: "x11".into(),
        x11: true,
        ..Found::default()
    };
    let lines = lines(&found, None);
    assert_eq!(
        tones(&lines),
        [Tone::Bad, Tone::Quiet, Tone::Good, Tone::Quiet]
    );
}

#[test]
fn wayland_keys_go_by_the_portal() {
    let found = Found {
        server: Some("0.0.1".into()),
        session: "wayland".into(),
        desktop: "KDE".into(),
        x11: true,
        portal: Some(1),
        overlay: true,
        ..Found::default()
    };
    let with_portal = lines(&found, None);
    assert_eq!(with_portal[1].text, "Wayland (KDE)");
    assert_eq!(with_portal[2].tone, Tone::Good);
    let without = lines(
        &Found {
            portal: None,
            ..found
        },
        None,
    );
    assert_eq!(
        without[2].tone,
        Tone::Wait,
        "XWayland does not count on Wayland"
    );
}

#[test]
fn every_part_is_looked_at_and_the_report_keeps_secrets_out() {
    let mut data = Snapshot::default();
    data.fluxer.has_token = true;
    data.fluxer.voice_key = "very-secret-voice-key".into();
    data.fluxer.bot.link = Link::Connected {
        name: Some("Mira's bot".into()),
    };
    data.local_mic.available = true;
    data.collab.p2p.status.running = true;
    data.collab.p2p.status.id = Some("k3y-of-this-room".into());
    let mut face = FaceView {
        camera_built_in: true,
        ..FaceView::default()
    };
    face.models.ready = true;
    face.models.folder = "/var/lib/fluxtuber/face".into();
    let found = Found {
        server: Some("0.0.1".into()),
        session: "x11".into(),
        x11: true,
        face: Some(face),
        cameras: Some(2),
        overlay: true,
        pads: 1,
        ..Found::default()
    };
    let shown = lines(&found, Some(&data));
    // FluxTuber, desktop, keys, controllers, OBS, microphone, Fluxer, key link, camera, models.
    assert_eq!(
        tones(&shown),
        [
            Tone::Good,
            Tone::Quiet,
            Tone::Good,
            Tone::Good,
            Tone::Good,
            Tone::Bad,
            Tone::Good,
            Tone::Good,
            Tone::Good,
            Tone::Good,
        ]
    );
    let text = report(&shown);
    assert_eq!(text.lines().count(), shown.len() + 1);
    assert!(
        !text.contains('\u{2068}'),
        "no direction marks in pasted text"
    );
    for secret in ["very-secret", "Mira", "k3y", "/var/lib"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}
