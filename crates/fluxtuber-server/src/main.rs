//! FluxTuber server.

use std::sync::Arc;

use clap::Parser;
use fluxtuber_redeems::twitch::Endpoints;
use fluxtuber_server::autostart::{Autostart, Unavailable};
use fluxtuber_server::config::{AccessMode, Args, AutostartAction, Command};
use fluxtuber_server::http::{AppState, router};
use fluxtuber_server::hub::Hub;
use fluxtuber_server::library::Library;
use fluxtuber_server::redeems::Redeems;
use tokio::sync::RwLock;
use tracing::{error, info, warn};

#[tokio::main]
async fn main() -> std::process::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    match run(Args::parse()).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            error!("{message}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run(args: Args) -> Result<(), String> {
    match args.command {
        None => serve(args).await,
        Some(Command::Health) => {
            let body = fluxtuber_server::health::check(args.listen)?;
            println!("{body}");
            Ok(())
        }
        Some(Command::Autostart { action }) => autostart(&args, action),
        Some(Command::Restore { ref file }) => restore(&args, file),
    }
}

/// `fluxtuber restore FILE`: only while no FluxTuber answers on --listen, because a running
/// one keeps its own copy of the settings and would write it over the restored files.
fn restore(args: &Args, file: &std::path::Path) -> Result<(), String> {
    if fluxtuber_server::health::check(args.listen).is_ok() {
        return Err(format!(
            "FluxTuber is running on {}; stop it first, then restore",
            args.listen
        ));
    }
    let input =
        std::fs::File::open(file).map_err(|e| format!("cannot open {}: {e}", file.display()))?;
    let (files, skipped) = fluxtuber_format::backup::read_from(input)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let dir = args.resolved_data_dir();
    let written = fluxtuber_server::backup::restore(&dir, &files)
        .map_err(|e| format!("cannot write into {}: {e}", dir.display()))?;
    println!("Restored {written} files into {}.", dir.display());
    if skipped > 0 {
        println!("Left out {skipped} files that do not belong in a backup.");
    }
    println!("Start FluxTuber and connect Twitch, SyrnykCast and Fluxer again where you use them.");
    Ok(())
}

/// `fluxtuber autostart on|off|status`.
fn autostart(args: &Args, action: AutostartAction) -> Result<(), String> {
    let auto = Autostart::for_this_program(args).map_err(|reason| match reason {
        Unavailable::Container => "autostart does not work inside a container; let the container \
                                   engine restart FluxTuber instead"
            .to_owned(),
        Unavailable::NoHome => "neither XDG_CONFIG_HOME nor HOME is set".to_owned(),
        Unavailable::Path => {
            "the program or data folder path can not be written into an autostart file".to_owned()
        }
        Unavailable::NotHere => "starting at login is not there yet on this system".to_owned(),
    })?;
    let file = auto.file().display();
    let status = match action {
        AutostartAction::On => auto.enable().map_err(|e| e.to_string())?,
        AutostartAction::Off => auto.disable().map_err(|e| e.to_string())?,
        AutostartAction::Status => auto.status(),
    };
    match (status.on, status.ours, status.current) {
        (false, _, _) => println!("FluxTuber does not start at login ({file} is absent)."),
        (true, false, _) => println!("{file} exists but was not written by FluxTuber."),
        (true, true, true) => println!("FluxTuber starts at login: {file}"),
        (true, true, false) => println!(
            "FluxTuber starts at login, but with other options or from another place: {file}\n\
             Run `fluxtuber autostart on` with the options you want to update it."
        ),
    }
    Ok(())
}

async fn serve(args: Args) -> Result<(), String> {
    if args.access != AccessMode::Private && args.public_listen.is_none() {
        // Open and moderated rooms are reached through the public door only.
        return Err(
            "--access open and --access moderated need the public door: --public-listen, --public-host and --trusted-proxy"
                .into(),
        );
    }
    let data_dir = args.resolved_data_dir();
    let library =
        Library::open(&data_dir).map_err(|e| format!("cannot open {}: {e}", data_dir.display()))?;
    if std::env::var_os(fluxtuber_server::autostart::CONTAINER_ENV).is_some() {
        info!(
            "running in a container on {}; publish the port to 127.0.0.1 only",
            args.listen
        );
    } else if !args.listen.ip().is_loopback() {
        warn!(
            "listening on {}: anyone on your network can open the control page",
            args.listen
        );
    }
    let redeems = Redeems::open(&data_dir, Endpoints::default())
        .map_err(|e| format!("cannot read redeem settings: {e}"))?;
    let fluxer = fluxtuber_server::fluxer::Fluxer::open(&data_dir)
        .map_err(|e| format!("cannot read Fluxer settings: {e}"))?;
    let state = Arc::new(AppState {
        hub: {
            let hub = Hub::new();
            hub.set_voice_rules(library.voice_rules());
            hub.set_voice_delays(library.voice_delays());
            hub
        },
        library: RwLock::new(library),
        access: args.access,
        public_host: args.public_host.clone(),
        redeems,
        fluxer,
        autostart: Autostart::for_this_program(&args),
        room: fluxtuber_server::room::RoomStore::open(&data_dir)
            .map_err(|e| format!("cannot read the room: {e}"))?,
        public: fluxtuber_server::public::Public::new(args.public_listen, args.trusted_proxy),
        local_mic: fluxtuber_server::local_mic::LocalMic::open(&data_dir)
            .map_err(|e| format!("cannot read the microphone settings: {e}"))?,
        face: fluxtuber_server::face::Face::open(&data_dir)
            .map_err(|e| format!("cannot read the face tracking settings: {e}"))?,
        member_link: fluxtuber_server::member_link::MemberLink::open(&data_dir)
            .map_err(|e| format!("cannot read the link to a friend's room: {e}"))?,
        collab: fluxtuber_server::federation::Collab::open(&data_dir)
            .map_err(|e| format!("cannot read the instance key: {e}"))?,
        p2p: fluxtuber_server::p2p::P2p::open(&data_dir, args.p2p_listen)
            .map_err(|e| format!("cannot read the settings of collabs by key: {e}"))?,
    });
    fluxtuber_server::redeems::start(&state);
    // Opening the microphone can take seconds (or not answer at all); the rest starts meanwhile.
    let mic_state = state.clone();
    drop(tokio::task::spawn_blocking(move || {
        fluxtuber_server::local_mic::apply(&mic_state);
    }));
    fluxtuber_server::face::apply(&state).await;
    fluxtuber_server::member_link::resume(&state);
    fluxtuber_server::p2p::start(&state).await;
    fluxtuber_server::federation::start(&state).await;
    state.fluxer.start();
    fluxtuber_server::presence::start(&state);
    fluxtuber_server::open_door::start(&state)?;
    if let Some(public) = args.public_listen {
        start_public_door(&state, public, &args).await?;
    }
    let listener = tokio::net::TcpListener::bind(args.listen)
        .await
        .map_err(|e| format!("cannot listen on {}: {e}", args.listen))?;
    info!(
        "FluxTuber {} is ready: open http://{}/",
        env!("CARGO_PKG_VERSION"),
        fluxtuber_server::health::target(args.listen)
    );
    info!("data folder: {}", data_dir.display());
    axum::serve(listener, router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| format!("server stopped: {e}"))
}

/// Opens the public door on its own address, after checking that it can be used safely.
async fn start_public_door(
    state: &Arc<AppState>,
    public: std::net::SocketAddr,
    args: &Args,
) -> Result<(), String> {
    if public == args.listen {
        return Err("--public-listen must be another address than --listen".into());
    }
    if args.public_host.is_none() {
        return Err("--public-listen needs --public-host, the name friends open".into());
    }
    if args.trusted_proxy.is_none() {
        return Err(
            "--public-listen needs --trusted-proxy: FluxTuber speaks no HTTPS itself, a Caddy in front of it does"
                .into(),
        );
    }
    if public.ip().is_unspecified() {
        warn!(
            "the public door listens on every address ({public}); only the proxy should reach it, \
             so give it the address the proxy uses, such as 127.0.0.1:7879"
        );
    }
    let listener = tokio::net::TcpListener::bind(public)
        .await
        .map_err(|e| format!("cannot listen on {public}: {e}"))?;
    let router = fluxtuber_server::public_http::router(state.clone());
    info!("the public door is open on {public}");
    tokio::spawn(async move {
        let serve = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        );
        if let Err(e) = serve.await {
            warn!("the public door stopped: {e}");
        }
    });
    Ok(())
}
