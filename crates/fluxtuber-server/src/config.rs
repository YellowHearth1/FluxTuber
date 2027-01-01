//! Command-line options and where FluxTuber keeps its files.

use std::net::SocketAddr;
use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

/// Port used when none is given. Chosen to be easy to remember and unlikely to clash with OBS
/// (4455), common web servers or SyrnykCast.
pub const DEFAULT_PORT: u16 = 7878;

/// Who may use this FluxTuber server.
///
/// Without a public address the streamer sets everything up
/// alone; with a public address or a VPS the host picks between open and moderated sign-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessMode {
    /// Only the streamer. They add friends by Fluxer ID or from the voice channel and give
    /// them avatars and redeems. Works on a home computer with no open ports.
    Private,
    /// Anyone who signs in with Fluxer on the public door's page `/join` comes into the room
    /// and can set their own avatar. Needs the public door.
    Open,
    /// Like `Open`, but the host approves every new person first.
    Moderated,
}

/// FluxTuber: a PNGTuber overlay for streamers who talk on Fluxer.
#[derive(Debug, Clone, Parser)]
#[command(name = "fluxtuber", version, about)]
pub struct Args {
    /// Address and port to listen on. The default only accepts connections from this computer.
    #[arg(long, global = true, default_value_t = SocketAddr::from(([127, 0, 0, 1], DEFAULT_PORT)))]
    pub listen: SocketAddr,

    /// Folder for avatars and settings. Default: $XDG_DATA_HOME/fluxtuber or
    /// ~/.local/share/fluxtuber; on Windows %LOCALAPPDATA%\FluxTuber.
    #[arg(long, global = true)]
    pub data_dir: Option<PathBuf>,

    /// Who may use the server.
    #[arg(long, value_enum, default_value_t = AccessMode::Private)]
    pub access: AccessMode,

    /// Domain name the server is reached by, for example tuber.example.org. Needed only when
    /// the server is opened to other people by name.
    #[arg(long)]
    pub public_host: Option<String>,

    /// Address and port of the public door: the join page and sign-in with Fluxer for friends,
    /// and nothing else. Off unless given. Put a Caddy with HTTPS in front of it, for example
    /// 127.0.0.1:7879, and give --public-host and --trusted-proxy too.
    #[arg(long)]
    pub public_listen: Option<SocketAddr>,

    /// Address of the reverse proxy in front of the public door, usually 127.0.0.1. Only its
    /// X-Forwarded-For and X-Forwarded-Proto headers are believed.
    #[arg(long)]
    pub trusted_proxy: Option<std::net::IpAddr>,

    /// One address for collabs by key to listen on instead of every one, such as
    /// 127.0.0.1:7880 for two servers on one computer. The port in the settings is then unused.
    #[arg(long, hide = true)]
    pub p2p_listen: Option<SocketAddr>,

    /// What to do. Without a command the server starts.
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Commands besides starting the server.
#[derive(Debug, Clone, Subcommand)]
pub enum Command {
    /// Checks that a server on --listen answers. Exit code 0 means it does. Used by container
    /// health checks.
    Health,
    /// Starts FluxTuber when you log in to your desktop, with the options given before this
    /// command (works with any desktop that follows the XDG autostart rules: KDE, GNOME, Xfce,
    /// LXQt, Cinnamon, MATE and others).
    Autostart {
        /// `on`, `off` or `status`.
        #[arg(value_enum)]
        action: AutostartAction,
    },
    /// Puts a settings backup (saved from the FluxTuber window or `/api/backup`) into the data
    /// folder: the list of people, reward rules, the Fluxer address, avatars and effects.
    /// Stop FluxTuber first. Sign-ins to Twitch, SyrnykCast and Fluxer are not in a backup and
    /// are made again afterwards.
    Restore {
        /// The `.fluxtuber-backup` file.
        file: std::path::PathBuf,
    },
}

/// What `fluxtuber autostart` should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AutostartAction {
    /// Start FluxTuber at login from now on.
    On,
    /// Stop starting FluxTuber at login.
    Off,
    /// Say whether FluxTuber starts at login.
    Status,
}

impl Args {
    /// The data folder after applying the default.
    pub fn resolved_data_dir(&self) -> PathBuf {
        if let Some(dir) = &self.data_dir {
            return dir.clone();
        }
        // On Windows the user's own local application data, which only they and the system can
        // read, as the secrets in it need.
        #[cfg(windows)]
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            return local.join("FluxTuber");
        }
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("fluxtuber")
    }
}
