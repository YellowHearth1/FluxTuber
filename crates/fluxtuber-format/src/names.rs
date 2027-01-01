//! File names that every system FluxTuber runs on can hold.

/// Names Windows keeps for devices. A file called `con.fluxtuber` or `NUL.png` can not be made
/// there, whatever comes after the dot, so a folder copied from Linux would lose it.
const WINDOWS_DEVICES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// True when `stem`, the part of a file name before its first dot, is a Windows device name in
/// any case.
pub fn is_windows_device(stem: &str) -> bool {
    WINDOWS_DEVICES
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
}

/// `stem` itself, or with `suffix` after it when Windows could not hold it as a file name.
pub fn usable_stem(stem: String, suffix: &str) -> String {
    if is_windows_device(&stem) {
        format!("{stem}-{suffix}")
    } else {
        stem
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names_get_a_suffix_in_any_case() {
        for stem in ["con", "CON", "Nul", "com1", "LPT9"] {
            assert!(is_windows_device(stem), "{stem}");
        }
        for stem in ["cone", "console", "com10", "com", "nul-avatar", "кон"] {
            assert!(!is_windows_device(stem), "{stem}");
        }
        assert_eq!(usable_stem("aux".into(), "avatar"), "aux-avatar");
        assert_eq!(usable_stem("cat".into(), "avatar"), "cat");
    }
}
