//! Runs the real `fluxtuber` program: `health`, the autostart switch on the control page and
//! `fluxtuber autostart`, the way a container engine and a user would.

use std::path::Path;
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const PROGRAM: &str = env!("CARGO_BIN_EXE_fluxtuber");
const START_TIMEOUT: Duration = Duration::from_secs(20);

/// Kills the server when the test ends, even on a failed assertion.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    listener.local_addr().expect("addr").port()
}

/// The program with a clean environment pointing at `home`.
fn program(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(PROGRAM);
    command
        .args(args)
        .env("HOME", home)
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_DATA_HOME")
        .env_remove("FLUXTUBER_IN_CONTAINER");
    command
}

fn run(command: &mut Command) -> Output {
    command.output().expect("run fluxtuber")
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[tokio::test]
async fn health_autostart_switch_and_command() {
    let dir = tempfile::tempdir().expect("temp dir");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let data = dir.path().join("data");
    let listen = format!("127.0.0.1:{}", free_port());
    let data_arg = data.to_str().expect("utf-8 path");
    let options = ["--listen", listen.as_str(), "--data-dir", data_arg];

    // Nothing listens yet.
    let early = run(program(&home, &options).arg("health"));
    assert!(!early.status.success(), "{}", text(&early));

    let _server = Server(program(&home, &options).spawn().expect("start server"));
    let started = Instant::now();
    let health = loop {
        let output = run(program(&home, &options).arg("health"));
        if output.status.success() {
            break output;
        }
        assert!(started.elapsed() < START_TIMEOUT, "{}", text(&output));
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let body: Value = serde_json::from_slice(&health.stdout).expect("health json");
    assert_eq!(body["ok"], true);

    // The switch on the control page.
    let client = reqwest::Client::new();
    let url = format!("http://{listen}/api/autostart");
    let view: Value = client
        .get(&url)
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(view["available"], true);
    assert_eq!(view["status"]["on"], false);
    let on: Value = client
        .put(&url)
        .json(&json!({ "on": true }))
        .send()
        .await
        .expect("put")
        .json()
        .await
        .expect("json");
    assert_eq!(
        on["status"],
        json!({ "on": true, "ours": true, "current": true })
    );
    let file = home.join(".config/autostart/fluxtuber.desktop");
    let entry = std::fs::read_to_string(&file).expect("autostart file");
    let exec = entry
        .lines()
        .find_map(|l| l.strip_prefix("Exec="))
        .expect("Exec line");
    assert!(exec.starts_with(PROGRAM), "{exec}");
    assert!(
        exec.contains(&format!("--listen {listen} --data-dir {data_arg}")),
        "{exec}"
    );

    // The command sees the same file.
    let status = run(program(&home, &options).args(["autostart", "status"]));
    assert!(
        text(&status).contains("starts at login"),
        "{}",
        text(&status)
    );
    // Other options make it outdated until switched on again.
    let other = run(program(&home, &["--listen", "127.0.0.1:9999"]).args(["autostart", "status"]));
    assert!(text(&other).contains("other options"), "{}", text(&other));

    let off = run(program(&home, &options).args(["autostart", "off"]));
    assert!(off.status.success(), "{}", text(&off));
    assert!(!file.exists());
    let off_view: Value = client
        .get(&url)
        .send()
        .await
        .expect("get")
        .json()
        .await
        .expect("json");
    assert_eq!(off_view["status"]["on"], false);

    // A file the user wrote is left alone.
    std::fs::write(&file, "[Desktop Entry]\nExec=mine\n").expect("write");
    let refused = client
        .put(&url)
        .json(&json!({ "on": false }))
        .send()
        .await
        .expect("put");
    assert_eq!(refused.status(), 409);
    assert!(file.exists());

    // Inside a container it is refused.
    let boxed = run(program(&home, &options)
        .env("FLUXTUBER_IN_CONTAINER", "1")
        .args(["autostart", "on"]));
    assert!(!boxed.status.success());
    assert!(text(&boxed).contains("container"), "{}", text(&boxed));
}

/// Starts the program on a free port with this data folder and waits until it answers.
async fn started(home: &Path, data: &Path) -> (Server, String) {
    let listen = format!("127.0.0.1:{}", free_port());
    let options = [
        "--listen",
        listen.as_str(),
        "--data-dir",
        data.to_str().expect("utf-8"),
    ];
    let server = Server(program(home, &options).spawn().expect("start server"));
    let started = Instant::now();
    while !run(program(home, &options).arg("health")).status.success() {
        assert!(
            started.elapsed() < START_TIMEOUT,
            "the server did not start"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (server, listen)
}

#[tokio::test]
async fn a_backup_moves_settings_but_no_keys_to_another_data_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let old = dir.path().join("old");
    std::fs::create_dir_all(&old).expect("old");
    std::fs::write(old.join("secrets.json"), b"{}").expect("secret");

    let (server, listen) = started(&home, &old).await;
    let client = reqwest::Client::new();
    let person =
        json!({ "fluxer_user_id": "123", "display_name": "Lisa", "avatar": "example-rig" });
    let put = client
        .put(format!("http://{listen}/api/participants/123"))
        .json(&person)
        .send()
        .await
        .expect("put");
    assert!(put.status().is_success(), "{}", put.status());
    let reply = client
        .get(format!("http://{listen}/api/backup"))
        .send()
        .await
        .expect("backup");
    assert_eq!(
        reply.headers()["content-type"],
        "application/x-fluxtuber-backup"
    );
    let bytes = reply.bytes().await.expect("bytes");
    let (files, _) = fluxtuber_format::backup::read(&bytes).expect("a backup");
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"roster.json"), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("secret")), "{names:?}");
    let file = dir.path().join("settings.fluxtuber-backup");
    std::fs::write(&file, &bytes).expect("save");

    // A running server refuses a restore into its folder.
    let busy = run(program(
        &home,
        &[
            "--listen",
            listen.as_str(),
            "--data-dir",
            old.to_str().expect("utf-8"),
        ],
    )
    .args(["restore", file.to_str().expect("utf-8")]));
    assert!(!busy.status.success(), "{}", text(&busy));
    drop(server);

    let new = dir.path().join("new");
    let unused = format!("127.0.0.1:{}", free_port());
    let restored = run(program(
        &home,
        &[
            "--listen",
            unused.as_str(),
            "--data-dir",
            new.to_str().expect("utf-8"),
        ],
    )
    .args(["restore", file.to_str().expect("utf-8")]));
    assert!(restored.status.success(), "{}", text(&restored));
    assert!(
        !new.join("secrets.json").exists(),
        "keys stay where they were made"
    );
    let (_server, listen) = started(&home, &new).await;
    let state: Value = client
        .get(format!("http://{listen}/api/state"))
        .send()
        .await
        .expect("state")
        .json()
        .await
        .expect("json");
    assert_eq!(state["participants"][0]["display_name"], "Lisa");
}
