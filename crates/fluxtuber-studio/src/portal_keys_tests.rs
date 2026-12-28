//! Tests of portal_keys.rs: the key names, and a whole session against a pretend portal on a
//! private session bus.

use super::*;

fn combo(key: &str, ctrl: bool, alt: bool, logo: bool) -> Combo {
    Combo {
        key: key.into(),
        ctrl,
        shift: false,
        alt,
        logo,
    }
}

#[test]
fn combinations_are_written_as_the_shortcuts_specification_asks() {
    assert_eq!(
        trigger(&combo("KeyA", true, false, false)).as_deref(),
        Some("CTRL+a")
    );
    assert_eq!(
        trigger(&combo("Digit1", true, true, false)).as_deref(),
        Some("CTRL+ALT+1")
    );
    assert_eq!(
        trigger(&combo("F5", false, false, true)).as_deref(),
        Some("LOGO+F5")
    );
    assert_eq!(
        trigger(&combo("Numpad7", false, false, false)).as_deref(),
        Some("KP_7")
    );
    assert_eq!(
        trigger(&combo("NumpadAdd", true, false, false)).as_deref(),
        Some("CTRL+KP_Add")
    );
    assert_eq!(
        trigger(&combo("ScrollLock", false, false, false)).as_deref(),
        Some("Scroll_Lock")
    );
    assert_eq!(trigger(&combo("F25", true, false, false)), None);
    assert_eq!(trigger(&combo("Lang1", true, false, false)), None);
    assert_eq!(trigger(&combo("KeyAB", true, false, false)), None);
    let mut shifted = combo("KeyV", true, false, false);
    shifted.shift = true;
    assert_eq!(trigger(&shifted).as_deref(), Some("CTRL+SHIFT+v"));
}

#[test]
fn ids_stay_the_same_for_the_same_combination() {
    assert_eq!(
        id(&combo("KeyA", true, false, false)),
        "fluxtuber-ctrl-KeyA"
    );
    assert_eq!(
        id(&combo("F5", true, true, true)),
        "fluxtuber-ctrl-alt-super-F5"
    );
    let t = token();
    assert!(t.starts_with("fluxtuber_"));
    assert!(t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
    assert_ne!(t, token());
}

/// What the pretend portal was asked: id, description, preferred trigger.
type Asked = std::sync::Arc<std::sync::Mutex<Vec<(String, String, Option<String>)>>>;

/// A pretend desktop portal: answers `CreateSession` and `BindShortcuts` the way the interface
/// files describe, binds every shortcut but the ones on F5, and keeps what it was asked.
#[derive(Default)]
struct Pretend {
    asked: Asked,
    session: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

fn text(options: &HashMap<String, OwnedValue>, key: &str) -> zbus::fdo::Result<String> {
    let value = options
        .get(key)
        .ok_or_else(|| zbus::fdo::Error::InvalidArgs(key.into()))?;
    String::try_from(value.try_clone().map_err(zbus::Error::from)?)
        .map_err(|e| zbus::fdo::Error::InvalidArgs(e.to_string()))
}

fn caller(header: &zbus::message::Header<'_>) -> String {
    header
        .sender()
        .map(|s| s.as_str().trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default()
}

#[zbus::interface(name = "org.freedesktop.portal.GlobalShortcuts")]
impl Pretend {
    // The real interface spells its one property in lower case.
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        1
    }

    async fn create_session(
        &self,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let who = caller(&header);
        let request = format!("{PATH}/request/{who}/{}", text(&options, "handle_token")?);
        let session = format!(
            "{PATH}/session/{who}/{}",
            text(&options, "session_handle_token")?
        );
        *self.session.lock().expect("session") = Some(session.clone());
        let results = HashMap::from([("session_handle", Value::from(session.as_str()))]);
        conn.emit_signal(
            header.sender().map(|s| s.as_str()),
            request.as_str(),
            "org.freedesktop.portal.Request",
            "Response",
            &(0u32, results),
        )
        .await?;
        Ok(OwnedObjectPath::try_from(request).map_err(zbus::Error::from)?)
    }

    async fn bind_shortcuts(
        &self,
        _session: OwnedObjectPath,
        shortcuts: Vec<(String, HashMap<String, OwnedValue>)>,
        _parent_window: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let request = format!(
            "{PATH}/request/{}/{}",
            caller(&header),
            text(&options, "handle_token")?
        );
        let mut bound: Vec<(String, HashMap<&str, Value<'_>>)> = Vec::new();
        for (id, about) in &shortcuts {
            self.asked.lock().expect("asked").push((
                id.clone(),
                text(about, "description")?,
                text(about, "preferred_trigger").ok(),
            ));
            if !id.ends_with("F5") {
                bound.push((
                    id.clone(),
                    HashMap::from([("trigger_description", Value::from("x"))]),
                ));
            }
        }
        let results = HashMap::from([("shortcuts", Value::from(bound))]);
        conn.emit_signal(
            header.sender().map(|s| s.as_str()),
            request.as_str(),
            "org.freedesktop.portal.Request",
            "Response",
            &(0u32, results),
        )
        .await?;
        Ok(OwnedObjectPath::try_from(request).map_err(zbus::Error::from)?)
    }
}

/// A bus daemon that goes when the test ends, passed or not.
struct Daemon(std::process::Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A private session bus, or `None` where dbus-daemon is not installed.
fn private_bus() -> Option<(Daemon, String)> {
    use std::io::BufRead;
    let mut child = std::process::Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut line = String::new();
    let out = child.stdout.take()?;
    let daemon = Daemon(child);
    std::io::BufReader::new(out).read_line(&mut line).ok()?;
    Some((daemon, line.trim().to_owned()))
}

async fn next(rx: &mut mpsc::UnboundedReceiver<Heard>) -> Heard {
    tokio::time::timeout(Duration::from_secs(5), rx.next())
        .await
        .expect("an answer in time")
        .expect("the listener is running")
}

#[tokio::test]
async fn a_whole_session_against_a_pretend_portal() {
    let Some((_daemon, address)) = private_bus() else {
        eprintln!("no dbus-daemon here; skipped");
        return;
    };
    let pretend = Pretend::default();
    let (asked, session) = (pretend.asked.clone(), pretend.session.clone());
    let desktop = zbus::connection::Builder::address(address.as_str())
        .expect("address")
        .name(DEST)
        .expect("name")
        .serve_at(PATH, pretend)
        .expect("serve")
        .build()
        .await
        .expect("portal");
    let me = zbus::connection::Builder::address(address.as_str())
        .expect("address")
        .build()
        .await
        .expect("program");
    assert_eq!(
        version_on(&me).await,
        Some(1),
        "the checkup sees the portal"
    );

    let wanted = vec![
        Wanted {
            combo: combo("KeyA", true, false, false),
            description: "FluxTuber: Hat (Mira)".into(),
        },
        Wanted {
            combo: combo("F5", false, false, false),
            description: "FluxTuber: Confetti (Mira)".into(),
        },
    ];
    let (tx, mut rx) = mpsc::unbounded();
    let listening = {
        let wanted = wanted.clone();
        tokio::spawn(async move { run(&me, &wanted, &tx).await })
    };

    // The desktop gave Ctrl+A but not F5.
    let first = tokio::time::timeout(Duration::from_secs(5), rx.next())
        .await
        .expect("an answer in time");
    let Some(first) = first else {
        panic!("the listener stopped: {:?}", listening.await);
    };
    match first {
        Heard::Taken(c) => assert_eq!(c.key, "F5"),
        other => panic!("expected F5 not given, got {other:?}"),
    }
    assert_eq!(
        *asked.lock().expect("asked"),
        [
            (
                "fluxtuber-ctrl-KeyA".to_owned(),
                "FluxTuber: Hat (Mira)".to_owned(),
                Some("CTRL+a".to_owned())
            ),
            (
                "fluxtuber-F5".to_owned(),
                "FluxTuber: Confetti (Mira)".to_owned(),
                Some("F5".to_owned())
            ),
        ]
    );

    let ours = session.lock().expect("session").clone().expect("a session");
    let say = |signal: &'static str, from: String, id: &'static str| {
        let desktop = desktop.clone();
        async move {
            let from = OwnedObjectPath::try_from(from).expect("path");
            desktop
                .emit_signal(
                    None::<()>,
                    PATH,
                    SHORTCUTS,
                    signal,
                    &(from, id, 7u64, HashMap::<&str, Value<'_>>::new()),
                )
                .await
                .expect("signal");
        }
    };
    // Another program's session and unknown ids are not ours.
    say(
        "Activated",
        format!("{PATH}/session/other/x"),
        "fluxtuber-ctrl-KeyA",
    )
    .await;
    say("Activated", ours.clone(), "fluxtuber-ctrl-KeyQ").await;
    say("Activated", ours.clone(), "fluxtuber-ctrl-KeyA").await;
    match next(&mut rx).await {
        Heard::Down(c) => assert_eq!(c, wanted[0].combo),
        other => panic!("expected Ctrl+A down, got {other:?}"),
    }
    say("Deactivated", ours, "fluxtuber-ctrl-KeyA").await;
    match next(&mut rx).await {
        Heard::Up(key) => assert_eq!(key, "KeyA"),
        other => panic!("expected Ctrl+A up, got {other:?}"),
    }

    // The window stops listening: the session ends by itself.
    drop(rx);
    tokio::time::timeout(Duration::from_secs(3), listening)
        .await
        .expect("stopped in time")
        .expect("task")
        .expect("no error");
}

#[tokio::test]
async fn a_desktop_without_the_portal_says_so() {
    let Some((_daemon, address)) = private_bus() else {
        eprintln!("no dbus-daemon here; skipped");
        return;
    };
    let me = zbus::connection::Builder::address(address.as_str())
        .expect("address")
        .build()
        .await
        .expect("program");
    let (tx, _rx) = mpsc::unbounded();
    let wanted = vec![Wanted {
        combo: combo("KeyA", true, false, false),
        description: "x".into(),
    }];
    assert!(run(&me, &wanted, &tx).await.is_err());
    assert_eq!(version_on(&me).await, None);
}
