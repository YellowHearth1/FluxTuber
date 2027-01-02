//! The pult's key combinations while another window is in front, on Windows: each combination
//! is registered with the system (`RegisterHotKey`, through the `global-hotkey` crate), which
//! then tells this program about it wherever the focus is, and about the key coming up again
//! for «Тримати, щоб говорити». The same combinations go this far as on X11
//! (`global_keys::goes_far`): with Ctrl, Alt or the Windows key, or on F1 to F24, the number
//! pad, Pause and Scroll Lock.
//!
//! Windows delivers a registered combination to the thread that registered it, through that
//! thread's message loop. The window's own thread runs one, so the combinations are registered
//! there: `listen` is called by the window's runtime on that thread, and so is `sync`.

use std::cell::RefCell;
use std::str::FromStr;
use std::time::Duration;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use iced::futures::channel::mpsc;

use crate::deck::Combo;
use crate::global_keys::{Heard, goes_far};

/// How long the passing-on thread waits for the system before it looks whether the window
/// still wants the keys.
const POLL: Duration = Duration::from_millis(50);

/// What is registered now, on the window's thread.
struct Registered {
    manager: GlobalHotKeyManager,
    held: Vec<(HotKey, Combo)>,
}

thread_local! {
    static KEYS: RefCell<Option<Registered>> = const { RefCell::new(None) };
}

/// The system's form of a combination, or `None` for a key it has no name for.
pub fn hotkey(combo: &Combo) -> Option<HotKey> {
    let code = Code::from_str(&combo.key).ok()?;
    let mut mods = Modifiers::empty();
    for (on, m) in [
        (combo.ctrl, Modifiers::CONTROL),
        (combo.shift, Modifiers::SHIFT),
        (combo.alt, Modifiers::ALT),
        (combo.logo, Modifiers::META),
    ] {
        if on {
            mods |= m;
        }
    }
    Some(HotKey::new(Some(mods), code))
}

/// Registers exactly `combos`, letting go of the others, and gives back those another program
/// already holds. Call it on the window's own thread.
pub fn sync(combos: &[Combo]) -> Vec<Combo> {
    KEYS.with(|keys| {
        let mut keys = keys.borrow_mut();
        if combos.is_empty() {
            if let Some(Registered { manager, held }) = keys.take() {
                for (hotkey, _) in held {
                    let _ = manager.unregister(hotkey);
                }
            }
            return Vec::new();
        }
        if keys.is_none() {
            let Ok(manager) = GlobalHotKeyManager::new() else {
                // Without it the combinations still work while the window is in front, which
                // the pult says for each of them.
                return combos.to_vec();
            };
            *keys = Some(Registered {
                manager,
                held: Vec::new(),
            });
        }
        let Some(Registered { manager, held }) = keys.as_mut() else {
            return Vec::new();
        };
        held.retain(|(hotkey, combo)| {
            combos.contains(combo) || {
                let _ = manager.unregister(*hotkey);
                false
            }
        });
        let mut taken = Vec::new();
        for combo in combos {
            if held.iter().any(|(_, c)| c == combo) {
                continue;
            }
            let Some(hotkey) = hotkey(combo) else {
                continue;
            };
            match manager.register(hotkey) {
                Ok(()) => held.push((hotkey, combo.clone())),
                Err(_) => taken.push(combo.clone()),
            }
        }
        taken
    })
}

/// The combinations, heard from anywhere, until the receiver is dropped.
// iced's `Subscription::run_with` hands its data over as `&Vec`, so a slice does not fit.
#[allow(clippy::ptr_arg)]
pub fn listen(combos: &Vec<Combo>) -> mpsc::UnboundedReceiver<Heard> {
    let combos: Vec<Combo> = combos.iter().filter(|c| goes_far(c)).cloned().collect();
    let (tx, rx) = mpsc::unbounded();
    for combo in sync(&combos) {
        let _ = tx.unbounded_send(Heard::Taken(combo));
    }
    let by_id: Vec<(u32, Combo)> = combos
        .iter()
        .filter_map(|c| hotkey(c).map(|h| (h.id(), c.clone())))
        .collect();
    let started = std::thread::Builder::new()
        .name("fluxtuber-keys".into())
        .spawn(move || pass_on(&by_id, &tx));
    drop(started);
    rx
}

/// Passes the system's news on to the window while it listens.
fn pass_on(by_id: &[(u32, Combo)], tx: &mpsc::UnboundedSender<Heard>) {
    let events = GlobalHotKeyEvent::receiver();
    while !tx.is_closed() {
        let Ok(event) = events.recv_timeout(POLL) else {
            continue;
        };
        let Some((_, combo)) = by_id.iter().find(|(id, _)| *id == event.id) else {
            continue;
        };
        let heard = match event.state {
            HotKeyState::Pressed => Heard::Down(combo.clone()),
            HotKeyState::Released => Heard::Up(combo.key.clone()),
        };
        let _ = tx.unbounded_send(heard);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combo(key: &str, ctrl: bool, shift: bool) -> Combo {
        Combo {
            key: key.into(),
            ctrl,
            shift,
            alt: false,
            logo: false,
        }
    }

    #[test]
    fn keys_have_their_system_names() {
        let h = hotkey(&combo("KeyV", true, true)).expect("a letter");
        assert_eq!(h.key, Code::KeyV);
        assert_eq!(h.mods, Modifiers::CONTROL | Modifiers::SHIFT);
        for key in ["F13", "Numpad5", "Digit0", "Pause", "ScrollLock"] {
            assert!(hotkey(&combo(key, false, false)).is_some(), "{key}");
        }
        assert!(hotkey(&combo("NoSuchKey", true, false)).is_none());
        assert_ne!(
            hotkey(&combo("KeyV", true, false)).map(|h| h.id()),
            hotkey(&combo("KeyV", true, true)).map(|h| h.id()),
            "two combinations, two ids"
        );
    }

    #[test]
    fn combinations_are_registered_and_let_go() {
        let wanted = [combo("F13", true, false), combo("KeyJ", true, true)];
        let held = || KEYS.with(|k| k.borrow().as_ref().map_or(0, |r| r.held.len()));
        let taken = sync(&wanted);
        if taken.len() == wanted.len() && held() == 0 {
            // No window could be made for the system's messages (Wine without a desktop): every
            // combination is reported as working only in the window.
            return;
        }
        assert_eq!(taken, Vec::<Combo>::new(), "nothing else holds them");
        assert_eq!(held(), 2);
        assert_eq!(sync(&wanted[..1]), Vec::<Combo>::new());
        assert_eq!(held(), 1, "the other one is let go");
        sync(&[]);
        assert_eq!(held(), 0);
    }
}
