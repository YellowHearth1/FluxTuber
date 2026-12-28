use super::*;

fn js(value: i16, kind: u8, number: u8) -> [u8; 8] {
    let v = value.to_le_bytes();
    [0, 0, 0, 0, v[0], v[1], kind, number]
}

fn keys(heard: &[Heard]) -> Vec<String> {
    heard
        .iter()
        .map(|h| match h {
            Heard::Down(c) => format!("down {}", c.key),
            Heard::Up(k) => format!("up {k}"),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn gamepad_buttons_and_the_d_pad_go_down_and_up() {
    let mut pad = Pad::default();
    // How things stand on opening says nothing, but is kept.
    assert!(pad.event(js(1, 0x81, 0)).is_empty());
    assert!(pad.event(js(-32767, 0x82, 7)).is_empty());
    assert_eq!(keys(&pad.event(js(1, 1, 2))), ["down PadButton3"]);
    assert_eq!(keys(&pad.event(js(0, 1, 2))), ["up PadButton3"]);
    // The d-pad was held up when it opened; let go, then pushed down.
    assert_eq!(keys(&pad.event(js(0, 2, 7))), ["up PadAxis7-"]);
    assert!(pad.event(js(9_000, 2, 7)).is_empty(), "a little is nothing");
    assert_eq!(keys(&pad.event(js(32767, 2, 7))), ["down PadAxis7+"]);
    assert!(pad.event(js(30000, 2, 7)).is_empty(), "still down");
    assert_eq!(
        keys(&pad.event(js(-32767, 2, 7))),
        ["up PadAxis7+", "down PadAxis7-"],
        "straight across"
    );
}

#[test]
fn midi_notes_and_knobs_with_running_status() {
    let mut midi = Midi::default();
    let mut heard =
        |bytes: &[u8]| -> Vec<Heard> { bytes.iter().filter_map(|b| midi.byte(*b)).collect() };
    assert_eq!(keys(&heard(&[0x90, 60, 100])), ["down MidiNote60"]);
    // Running status: the next note needs no new status, and clock bytes in between change
    // nothing.
    assert_eq!(keys(&heard(&[62, 0xf8, 90])), ["down MidiNote62"]);
    assert_eq!(
        keys(&heard(&[60, 0])),
        ["up MidiNote60"],
        "velocity 0 lets go"
    );
    assert_eq!(keys(&heard(&[0x83, 62, 40])), ["up MidiNote62"]);
    assert_eq!(keys(&heard(&[0xb0, 20, 127])), ["down MidiCc20"]);
    assert_eq!(keys(&heard(&[20, 3])), ["up MidiCc20"]);
    // A program change has one data byte and does nothing; system messages stop running status.
    assert!(heard(&[0xc0, 5, 0xf0, 1, 2, 3, 0xf7, 60, 100]).is_empty());
}

#[test]
fn a_device_is_read_to_its_end() {
    let dir = std::env::temp_dir().join(format!("fluxtuber-pad-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let pad = dir.join("js0");
    let mut bytes = Vec::new();
    bytes.extend(js(1, 1, 0));
    bytes.extend(js(0, 1, 0));
    std::fs::write(&pad, &bytes[..12]).expect("write");
    // Half an event at the end waits for the rest; a file has no rest, so it is dropped.
    let (tx, mut rx) = mpsc::unbounded();
    read(&pad, Kind::Pad, &tx);
    drop(tx);
    let mut got = Vec::new();
    while let Ok(h) = rx.try_recv() {
        got.push(h);
    }
    assert_eq!(keys(&got), ["down PadButton1"]);
    let midi = dir.join("midiC1D0");
    std::fs::write(&midi, [0x99u8, 36, 127, 36, 0]).expect("write");
    let (tx, mut rx) = mpsc::unbounded();
    read(&midi, Kind::Midi, &tx);
    drop(tx);
    let mut got = Vec::new();
    while let Ok(h) = rx.try_recv() {
        got.push(h);
    }
    assert_eq!(keys(&got), ["down MidiNote36", "up MidiNote36"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn controller_inputs_have_short_names_and_never_go_to_x11_or_a_portal() {
    assert_eq!(label("PadButton3").as_deref(), Some("Pad 3"));
    assert_eq!(label("PadAxis7+").as_deref(), Some("Pad axis 7+"));
    assert_eq!(label("MidiNote60").as_deref(), Some("MIDI 60"));
    assert_eq!(label("MidiCc20").as_deref(), Some("MIDI CC 20"));
    assert_eq!(label("KeyQ"), None);
    for key in ["PadButton3", "MidiNote60"] {
        assert!(is_controller(key));
        assert!(!crate::global_keys::goes_far(&combo(key.into())));
    }
}
