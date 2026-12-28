//! The pult's key combinations while another window is in front, on Wayland: the desktop's
//! GlobalShortcuts portal. FluxTuber names the combinations it would like; the desktop asks the
//! streamer, may give them other keys, and tells FluxTuber when one goes down and up. Desktops
//! without the portal (many smaller compositors) keep the tile's command for their own hotkeys.
//!
//! Facts from xdg-desktop-portal's interface files (`org.freedesktop.portal.GlobalShortcuts`,
//! `org.freedesktop.portal.Request`, `org.freedesktop.host.portal.Registry`, read 2026-12-27):
//! `CreateSession` and `BindShortcuts` answer through a `Response` signal on a request object at
//! `/org/freedesktop/portal/desktop/request/SENDER/TOKEN`, so the signal is watched before the
//! call. `session_handle` comes back as a string. `BindShortcuts` is allowed once per session and
//! answers with the shortcuts that were bound. `Activated` and `Deactivated` name the session
//! and the shortcut id. A program outside a sandbox says its application id with `Register`
//! before any other portal call on its connection.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::time::Duration;

use futures_util::StreamExt;
use iced::futures::channel::mpsc;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Proxy};

use crate::deck::Combo;
use crate::global_keys::Heard;

const DEST: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

/// How often the listening task looks whether the window still wants the keys.
const POLL: Duration = Duration::from_millis(200);

/// One combination the pult asks the desktop for, with words the desktop's dialog shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Wanted {
    pub combo: Combo,
    pub description: String,
}

/// A Wayland session with a session bus, where a portal may answer.
pub fn available() -> bool {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v.eq_ignore_ascii_case("wayland"));
    let bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty())
        || std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|d| std::path::Path::new(&d).join("bus").exists());
    wayland && bus
}

/// The version of the desktop's GlobalShortcuts portal, for the settings page's checkup:
/// `None` outside Wayland, with no session bus, or when no portal answers with global
/// shortcuts within two seconds.
pub async fn version() -> Option<u32> {
    if !available() {
        return None;
    }
    let ask = async {
        let conn = Connection::session().await.ok()?;
        version_on(&conn).await
    };
    tokio::time::timeout(Duration::from_secs(2), ask)
        .await
        .ok()
        .flatten()
}

/// The same on one bus connection.
pub async fn version_on(conn: &Connection) -> Option<u32> {
    let portal = Proxy::new(conn, DEST, PATH, SHORTCUTS).await.ok()?;
    portal.get_property("version").await.ok()
}

/// The shortcut id the desktop keeps for a combination, the same in every session.
pub fn id(combo: &Combo) -> String {
    let mut out = String::from("fluxtuber");
    for (on, name) in [
        (combo.ctrl, "-ctrl"),
        (combo.shift, "-shift"),
        (combo.alt, "-alt"),
        (combo.logo, "-super"),
    ] {
        if on {
            out += name;
        }
    }
    out + "-" + &combo.key
}

/// The combination as the shortcuts specification writes it (`CTRL+ALT+a`, `LOGO+F5`,
/// `KP_1`), from the key names of the X keyboard, or `None` for a key without one; the desktop
/// then lets the streamer choose.
pub fn trigger(combo: &Combo) -> Option<String> {
    let key = combo.key.as_str();
    let name = if let Some(letter) = key.strip_prefix("Key") {
        (letter.len() == 1 && letter.as_bytes()[0].is_ascii_uppercase())
            .then(|| letter.to_ascii_lowercase())?
    } else if let Some(d) = key.strip_prefix("Digit") {
        (d.len() == 1 && d.as_bytes()[0].is_ascii_digit()).then(|| d.to_owned())?
    } else if let Some(f) = key.strip_prefix('F').and_then(|f| f.parse::<u8>().ok()) {
        (1..=24).contains(&f).then(|| format!("F{f}"))?
    } else if let Some(rest) = key.strip_prefix("Numpad") {
        match rest {
            d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() => format!("KP_{d}"),
            "Add" => "KP_Add".into(),
            "Subtract" => "KP_Subtract".into(),
            "Multiply" => "KP_Multiply".into(),
            "Divide" => "KP_Divide".into(),
            "Decimal" => "KP_Decimal".into(),
            "Enter" => "KP_Enter".into(),
            _ => return None,
        }
    } else {
        match key {
            "Space" => "space",
            "Enter" => "Return",
            "Tab" => "Tab",
            "Backspace" => "BackSpace",
            "Insert" => "Insert",
            "Delete" => "Delete",
            "Home" => "Home",
            "End" => "End",
            "PageUp" => "Page_Up",
            "PageDown" => "Page_Down",
            "ArrowUp" => "Up",
            "ArrowDown" => "Down",
            "ArrowLeft" => "Left",
            "ArrowRight" => "Right",
            "Pause" => "Pause",
            "ScrollLock" => "Scroll_Lock",
            "Minus" => "minus",
            "Equal" => "equal",
            "Comma" => "comma",
            "Period" => "period",
            "Slash" => "slash",
            "Semicolon" => "semicolon",
            "Quote" => "apostrophe",
            "BracketLeft" => "bracketleft",
            "BracketRight" => "bracketright",
            "Backslash" => "backslash",
            "Backquote" => "grave",
            _ => return None,
        }
        .to_owned()
    };
    let mut out = String::new();
    for (on, name) in [
        (combo.ctrl, "CTRL+"),
        (combo.alt, "ALT+"),
        (combo.shift, "SHIFT+"),
        (combo.logo, "LOGO+"),
    ] {
        if on {
            out += name;
        }
    }
    Some(out + &name)
}

/// A token for a request or session: an object path element nobody else guesses.
fn token() -> String {
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    h.write_u32(std::process::id());
    format!("fluxtuber_{:016x}", h.finish())
}

/// The request object a call with `token` answers on.
fn request_path(conn: &Connection, token: &str) -> Option<String> {
    let sender = conn
        .unique_name()?
        .as_str()
        .trim_start_matches(':')
        .replace('.', "_");
    Some(format!("{PATH}/request/{sender}/{token}"))
}

/// The combinations, heard from anywhere on the desktop, until the receiver is dropped.
// iced's `Subscription::run_with` hands its data over as `&Vec`, so a slice does not fit.
#[allow(clippy::ptr_arg)]
pub fn listen(wanted: &Vec<Wanted>) -> mpsc::UnboundedReceiver<Heard> {
    let wanted = wanted.clone();
    let (tx, rx) = mpsc::unbounded();
    let started = std::thread::Builder::new()
        .name("fluxtuber-portal-keys".into())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            let done = runtime.block_on(async {
                let conn = Connection::session().await?;
                run(&conn, &wanted, &tx).await
            });
            if let Err(e) = done {
                eprintln!("FluxTuber: the desktop gives no global shortcuts: {e}");
                let _ = tx.unbounded_send(Heard::NoPortal);
            }
        });
    drop(started);
    rx
}

/// Waits for the answer of one portal request, or `None` once the window stops listening.
async fn answer(
    response: &mut zbus::proxy::SignalStream<'_>,
    tx: &mpsc::UnboundedSender<Heard>,
) -> zbus::Result<Option<(u32, HashMap<String, OwnedValue>)>> {
    loop {
        tokio::select! {
            message = response.next() => {
                let Some(message) = message else {
                    return Err(zbus::Error::Failure("the portal went away".into()));
                };
                return Ok(Some(message.body().deserialize()?));
            }
            () = tokio::time::sleep(POLL) => {
                if tx.is_closed() {
                    return Ok(None);
                }
            }
        }
    }
}

/// Watches the request object for `token` before the call that answers on it.
async fn watch_request<'a>(
    conn: &'a Connection,
    token: &str,
) -> zbus::Result<zbus::proxy::SignalStream<'a>> {
    let path = request_path(conn, token).ok_or(zbus::Error::Failure("no bus name".into()))?;
    let request = Proxy::new_owned(
        conn.clone(),
        DEST.to_owned(),
        path,
        "org.freedesktop.portal.Request".to_owned(),
    )
    .await?;
    request.receive_signal("Response").await
}

async fn run(
    conn: &Connection,
    wanted: &[Wanted],
    tx: &mpsc::UnboundedSender<Heard>,
) -> zbus::Result<()> {
    // Old portals have no registry, and a sandbox registers for the program: either way the
    // shortcuts still work, so a refusal changes nothing.
    let _ = conn
        .call_method(
            Some(DEST),
            PATH,
            Some("org.freedesktop.host.portal.Registry"),
            "Register",
            &(crate::APP_ID, HashMap::<&str, Value<'_>>::new()),
        )
        .await;
    let portal = Proxy::new(conn, DEST, PATH, SHORTCUTS).await?;
    // Fails when the desktop's portal has no global shortcuts at all.
    let _version: u32 = portal.get_property("version").await?;

    let handle_token = token();
    let mut response = watch_request(conn, &handle_token).await?;
    let options: HashMap<&str, Value<'_>> = HashMap::from([
        ("handle_token", Value::from(handle_token.as_str())),
        ("session_handle_token", Value::from(token())),
    ]);
    let _: OwnedObjectPath = portal.call("CreateSession", &(options,)).await?;
    let Some((code, results)) = answer(&mut response, tx).await? else {
        return Ok(());
    };
    if code != 0 {
        return Err(zbus::Error::Failure(format!("no session ({code})")));
    }
    let session = results
        .get("session_handle")
        .and_then(|v| match &**v {
            Value::Str(s) => Some(s.as_str().to_owned()),
            Value::ObjectPath(p) => Some(p.as_str().to_owned()),
            _ => None,
        })
        .ok_or(zbus::Error::Failure("no session handle".into()))?;
    let session = OwnedObjectPath::try_from(session)?;

    let mut activated = portal.receive_signal("Activated").await?;
    let mut deactivated = portal.receive_signal("Deactivated").await?;
    let bound = bind(conn, &portal, &session, wanted, tx).await?;
    let Some(bound) = bound else {
        close(conn, &session).await;
        return Ok(());
    };
    for w in wanted {
        if !bound.contains(&id(&w.combo)) {
            let _ = tx.unbounded_send(Heard::Taken(w.combo.clone()));
        }
    }
    let by_id: HashMap<String, &Combo> = wanted.iter().map(|w| (id(&w.combo), &w.combo)).collect();
    loop {
        tokio::select! {
            Some(m) = activated.next() => {
                if let Some(combo) = shortcut(&m, &session, &by_id) {
                    let _ = tx.unbounded_send(Heard::Down(combo.clone()));
                }
            }
            Some(m) = deactivated.next() => {
                if let Some(combo) = shortcut(&m, &session, &by_id) {
                    let _ = tx.unbounded_send(Heard::Up(combo.key.clone()));
                }
            }
            () = tokio::time::sleep(POLL) => {
                if tx.is_closed() {
                    break;
                }
            }
        }
    }
    close(conn, &session).await;
    Ok(())
}

/// Asks the desktop for the combinations; the ids it bound, or `None` once the window stops
/// listening. A streamer who closes the dialog binds nothing.
async fn bind(
    conn: &Connection,
    portal: &Proxy<'_>,
    session: &OwnedObjectPath,
    wanted: &[Wanted],
    tx: &mpsc::UnboundedSender<Heard>,
) -> zbus::Result<Option<Vec<String>>> {
    let shortcuts: Vec<(String, HashMap<&str, Value<'_>>)> = wanted
        .iter()
        .map(|w| {
            let mut about = HashMap::from([("description", Value::from(w.description.as_str()))]);
            if let Some(t) = trigger(&w.combo) {
                about.insert("preferred_trigger", Value::from(t));
            }
            (id(&w.combo), about)
        })
        .collect();
    let handle_token = token();
    let mut response = watch_request(conn, &handle_token).await?;
    let options: HashMap<&str, Value<'_>> =
        HashMap::from([("handle_token", Value::from(handle_token.as_str()))]);
    let _: OwnedObjectPath = portal
        .call("BindShortcuts", &(session, shortcuts, "", options))
        .await?;
    let Some((code, results)) = answer(&mut response, tx).await? else {
        return Ok(None);
    };
    if code != 0 {
        return Ok(Some(Vec::new()));
    }
    let bound: Vec<(String, HashMap<String, OwnedValue>)> = match results.get("shortcuts") {
        Some(v) => v.try_clone()?.try_into()?,
        None => Vec::new(),
    };
    Ok(Some(bound.into_iter().map(|(id, _)| id).collect()))
}

/// The combination an `Activated` or `Deactivated` signal of this session names.
fn shortcut<'a>(
    message: &zbus::Message,
    session: &OwnedObjectPath,
    by_id: &HashMap<String, &'a Combo>,
) -> Option<&'a Combo> {
    let (from, id, _time, _options): (OwnedObjectPath, String, u64, HashMap<String, OwnedValue>) =
        message.body().deserialize().ok()?;
    (from == *session)
        .then(|| by_id.get(&id).copied())
        .flatten()
}

/// Ends the session, so the desktop stops sending this program its keys.
async fn close(conn: &Connection, session: &OwnedObjectPath) {
    let _ = conn
        .call_method(
            Some(DEST),
            session.as_str(),
            Some("org.freedesktop.portal.Session"),
            "Close",
            &(),
        )
        .await;
}

#[cfg(test)]
#[path = "portal_keys_tests.rs"]
mod tests;
