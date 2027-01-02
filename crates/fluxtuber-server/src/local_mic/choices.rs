//! Which of the system's sound devices the microphone list shows. ALSA lists every plugin it
//! knows (rate converters, channel mixers, the discard device) and each sound card several times
//! over (`sysdefault:`, `front:`, `dsnoop:`, `hw:`, `plughw:`), often under the same name. A
//! streamer picking a microphone needs only the sound servers and one entry for each input of
//! each card, with names that differ. The system's default is left out, because the window
//! offers it first on its own.

/// A device as the system lists it: its id (`alsa:plughw:CARD=PCH,DEV=0`) and its name.
pub struct Listed {
    pub id: String,
    pub name: String,
}

/// ALSA devices that are plugins, not microphones. `jack` and `oss` stay out too: a streamer
/// who uses JACK picks it in PipeWire.
const NOT_MICROPHONES: &[&str] = &[
    "null",
    "lavrate",
    "samplerate",
    "speexrate",
    "speex",
    "upmix",
    "vdownmix",
    "jack",
    "oss",
    "default",
    "sysdefault",
    "front",
    "rear",
    "center_lfe",
    "side",
    "surround21",
    "surround40",
    "surround41",
    "surround50",
    "surround51",
    "surround71",
    "iec958",
    "spdif",
    "hdmi",
    "dmix",
    "dsnoop",
    "hw",
    "usbstream",
];

/// The list to show, in the system's order: every device of another sound system as it is,
/// and of ALSA the sound servers and the `plughw:` entry of each card's input (it converts to
/// whatever rate and format is needed). `keep` is the id saved in the settings; it stays in
/// the list even when this filter would drop it, so the choice still shows.
pub fn tidy(listed: Vec<Listed>, keep: Option<&str>) -> Vec<Listed> {
    let mut shown: Vec<Listed> = listed
        .into_iter()
        .filter(|d| keep == Some(d.id.as_str()) || wanted(&d.id))
        .map(|d| Listed {
            name: friendly(&d.id).map_or(d.name, str::to_owned),
            id: d.id,
        })
        .collect();
    // Names that repeat get what tells them apart: the card's device number.
    let names: Vec<String> = shown.iter().map(|d| d.name.clone()).collect();
    for d in &mut shown {
        if names.iter().filter(|n| **n == d.name).count() > 1 {
            let pcm = d.id.strip_prefix("alsa:").unwrap_or(&d.id);
            d.name = format!("{} ({pcm})", d.name);
        }
    }
    shown
}

fn wanted(id: &str) -> bool {
    let Some(pcm) = id.strip_prefix("alsa:") else {
        return true;
    };
    let kind = pcm.split(':').next().unwrap_or(pcm);
    !NOT_MICROPHONES.contains(&kind)
}

/// Shorter names for the sound servers than ALSA's "PipeWire Sound Server".
fn friendly(id: &str) -> Option<&'static str> {
    match id {
        "alsa:pipewire" => Some("PipeWire"),
        "alsa:pulse" => Some("PulseAudio"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(pairs: &[(&str, &str)]) -> Vec<Listed> {
        pairs
            .iter()
            .map(|(id, name)| Listed {
                id: format!("alsa:{id}"),
                name: (*name).to_owned(),
            })
            .collect()
    }

    /// What ALSA lists on a computer with PipeWire, one sound card with two inputs and a
    /// graphics card whose sound has no input.
    fn typical() -> Vec<Listed> {
        listed(&[
            (
                "null",
                "Discard all samples (playback) or generate zero samples (capture)",
            ),
            (
                "lavrate",
                "Rate Converter Plugin Using Libav/FFmpeg Library",
            ),
            (
                "samplerate",
                "Rate Converter Plugin Using Samplerate Library",
            ),
            ("speexrate", "Rate Converter Plugin Using Speex Resampler"),
            ("jack", "JACK Audio Connection Kit"),
            ("oss", "Open Sound System"),
            ("pipewire", "PipeWire Sound Server"),
            ("pulse", "PulseAudio Sound Server"),
            (
                "speex",
                "Plugin using Speex DSP (resample, agc, denoise, echo, dereverb)",
            ),
            ("upmix", "Plugin for channel upmix (4,6,8)"),
            (
                "vdownmix",
                "Plugin for channel downmix (stereo) with a simple spacialization",
            ),
            (
                "default",
                "Default ALSA Output (currently PipeWire Media Server)",
            ),
            ("sysdefault:CARD=PCH", "HDA Intel PCH, ALC887-VD Analog"),
            ("front:CARD=PCH,DEV=0", "HDA Intel PCH, ALC887-VD Analog"),
            ("dsnoop:CARD=PCH,DEV=0", "HDA Intel PCH, ALC887-VD Analog"),
            ("sysdefault:CARD=NVidia", "HDA NVidia"),
            ("hw:CARD=PCH,DEV=0", "HDA Intel PCH, ALC887-VD Analog"),
            ("plughw:CARD=PCH,DEV=0", "HDA Intel PCH, ALC887-VD Analog"),
            ("hw:CARD=PCH,DEV=2", "HDA Intel PCH, ALC887-VD Alt Analog"),
            (
                "plughw:CARD=PCH,DEV=2",
                "HDA Intel PCH, ALC887-VD Alt Analog",
            ),
        ])
    }

    fn names(list: &[Listed]) -> Vec<&str> {
        list.iter().map(|d| d.name.as_str()).collect()
    }

    #[test]
    fn only_sound_servers_and_one_entry_for_each_input_are_shown() {
        let shown = tidy(typical(), None);
        assert_eq!(
            names(&shown),
            [
                "PipeWire",
                "PulseAudio",
                "HDA Intel PCH, ALC887-VD Analog",
                "HDA Intel PCH, ALC887-VD Alt Analog",
            ]
        );
        assert_eq!(shown[2].id, "alsa:plughw:CARD=PCH,DEV=0");
    }

    #[test]
    fn names_that_repeat_say_which_device_they_are() {
        let shown = tidy(
            listed(&[
                ("plughw:CARD=Mic,DEV=0", "USB Microphone"),
                ("plughw:CARD=Mic_1,DEV=0", "USB Microphone"),
            ]),
            None,
        );
        assert_eq!(
            names(&shown),
            [
                "USB Microphone (plughw:CARD=Mic,DEV=0)",
                "USB Microphone (plughw:CARD=Mic_1,DEV=0)",
            ]
        );
    }

    #[test]
    fn the_saved_choice_stays_in_the_list() {
        let shown = tidy(typical(), Some("alsa:dsnoop:CARD=PCH,DEV=0"));
        assert!(shown.iter().any(|d| d.id == "alsa:dsnoop:CARD=PCH,DEV=0"));
    }

    #[test]
    fn other_sound_systems_are_shown_as_they_are() {
        let shown = tidy(
            vec![Listed {
                id: "wasapi:{0.0.1.00000000}".into(),
                name: "Microphone (USB Audio)".into(),
            }],
            None,
        );
        assert_eq!(names(&shown), ["Microphone (USB Audio)"]);
    }
}
