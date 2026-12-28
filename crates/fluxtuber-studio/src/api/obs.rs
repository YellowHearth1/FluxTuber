//! The OBS link the window builds from the options the streamer chose.

use super::Client;
use crate::prefs::ObsOptions;

impl Client {
    /// The OBS link with the voice key and the chosen options.
    pub fn obs_url(&self, voice_key: &str, options: ObsOptions) -> String {
        self.obs_url_with(voice_key, options, None)
    }

    /// The same, with people standing where a scene layout puts them.
    pub fn obs_url_with(
        &self,
        voice_key: &str,
        options: ObsOptions,
        layout: Option<&str>,
    ) -> String {
        let mut query = Vec::new();
        if !voice_key.is_empty() {
            query.push(format!("voice={voice_key}"));
        }
        if options.everyone {
            query.push("all=1".to_owned());
        }
        if options.marks {
            query.push("marks=1".to_owned());
        }
        if options.no_pictures {
            query.push("pictures=0".to_owned());
        }
        if options.no_sound {
            query.push("sound=0".to_owned());
        } else if let Some(pct) = options.volume_pct.filter(|p| *p < 100) {
            query.push(format!("volume={:.2}", f32::from(pct) / 100.0));
        }
        if options.labels {
            query.push("labels=1".to_owned());
        }
        if let Some(ms) = options.fade.ms() {
            query.push(format!("fade={ms}"));
        }
        if let Some(gif) = options.gif.query() {
            query.push(format!("gif={gif}"));
        }
        if let Some(align) = options.align.query() {
            query.push(format!("align={align}"));
        }
        if let Some(room) = options.room.query() {
            query.push(format!("room={room}"));
        }
        if let Some(name) = layout.filter(|n| super::scenes::valid_name(n)) {
            query.push(format!("layout={name}"));
        }
        if query.is_empty() {
            format!("{}/overlay", self.base)
        } else {
            format!("{}/overlay?{}", self.base, query.join("&"))
        }
    }
}
