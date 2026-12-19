//! Interface texts in Ukrainian and English (Fluent files in `i18n/`). Russian system settings
//! get Ukrainian.

use std::sync::LazyLock;

use i18n_embed::fluent::{FluentLanguageLoader, fluent_language_loader};
use i18n_embed::unic_langid::LanguageIdentifier;
use i18n_embed::{DesktopLanguageRequester, LanguageLoader};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "i18n"]
struct Texts;

/// The loaded texts. Views read them through [`t!`].
pub static LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let loader = fluent_language_loader!();
    // No invisible direction marks around names and numbers: both languages read left to right.
    loader.set_use_isolating(false);
    if let Err(e) = loader.load_fallback_language(&Texts) {
        eprintln!("fluxtuber-studio: texts are broken: {e}");
    }
    loader
});

/// A text by key, with optional Fluent arguments: `t!("key")`, `t!("key", count = n)`.
macro_rules! t {
    ($id:literal) => {
        i18n_embed_fl::fl!($crate::i18n::LOADER, $id)
    };
    ($id:literal, $($args:tt)*) => {
        i18n_embed_fl::fl!($crate::i18n::LOADER, $id, $($args)*)
    };
}
pub(crate) use t;

/// Picks `choice` ("uk", "en") or the system language.
pub fn init(choice: Option<&str>) {
    let requested: Vec<LanguageIdentifier> = match choice {
        Some(code) => code.parse().into_iter().collect(),
        None => DesktopLanguageRequester::requested_languages()
            .into_iter()
            .map(|lang| {
                if lang.language.as_str() == "ru" {
                    ukrainian()
                } else {
                    lang
                }
            })
            .collect(),
    };
    if let Err(e) = i18n_embed::select(&*LOADER, &Texts, &requested) {
        eprintln!("fluxtuber-studio: could not pick a language: {e}");
    }
}

fn ukrainian() -> LanguageIdentifier {
    LanguageIdentifier::from_parts("uk".parse().unwrap_or_default(), None, None, &[])
}

/// The language shown now ("uk" or "en").
pub fn current() -> &'static str {
    let lang = LOADER.current_language();
    if lang.language.as_str() == "uk" {
        "uk"
    } else {
        "en"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both files have the same keys, so no screen shows a raw key in one language.
    #[test]
    fn both_languages_have_the_same_keys() {
        let keys = |lang: &str| -> Vec<String> {
            let file = Texts::get(&format!("{lang}/fluxtuber-studio.ftl")).expect("file");
            let text = std::str::from_utf8(&file.data).expect("utf-8").to_owned();
            let mut keys: Vec<String> = text
                .lines()
                .filter(|l| !l.starts_with([' ', '#', '\t', '[', '*', '}']) && l.contains(" ="))
                .map(|l| l.split(" =").next().unwrap_or_default().trim().to_owned())
                .collect();
            keys.sort();
            keys
        };
        let uk = keys("uk");
        assert!(!uk.is_empty());
        assert_eq!(uk, keys("en"));
        let mut unique = uk.clone();
        unique.dedup();
        assert_eq!(unique.len(), uk.len(), "a key is written twice");
    }

    /// Every label the code asks for exists and has words in it: no button or line is blank.
    #[test]
    fn every_label_in_the_code_has_text() {
        for lang in ["uk", "en"] {
            let loader = loader_for(lang);
            for key in keys_in_code() {
                assert!(loader.has(&key), "{lang}: no text for {key}");
                // Labels with arguments are checked by the key alone; plain ones by their text.
                let text = loader.get(&key);
                if !text.contains('{') {
                    assert!(!text.trim().is_empty(), "{lang}: {key} is empty");
                }
            }
        }
    }

    fn loader_for(lang: &str) -> FluentLanguageLoader {
        let loader = fluent_language_loader!();
        let id: LanguageIdentifier = lang.parse().expect("language id");
        loader.load_languages(&Texts, &[id]).expect("load texts");
        loader.set_use_isolating(false);
        loader
    }

    /// Keys written as `t!("key"` anywhere in this crate's sources.
    fn keys_in_code() -> Vec<String> {
        let mut keys = Vec::new();
        let mut folders = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        while let Some(dir) = folders.pop() {
            for entry in std::fs::read_dir(dir).expect("read src") {
                let path = entry.expect("entry").path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                // This file only shows `t!` in its own examples.
                if path.ends_with("i18n.rs") {
                    continue;
                }
                let code = std::fs::read_to_string(&path).expect("read file");
                for part in code.split("t!(\"").skip(1) {
                    if let Some(key) = part.split('"').next()
                        && key.chars().all(|ch| ch.is_ascii_lowercase() || ch == '-')
                        && !key.is_empty()
                    {
                        keys.push(key.to_owned());
                    }
                }
            }
        }
        keys.sort();
        keys.dedup();
        assert!(keys.len() > 50, "found only {} keys", keys.len());
        keys
    }
}
