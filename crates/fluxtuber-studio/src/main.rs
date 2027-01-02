//! FluxTuber Studio: the settings window. It talks to the `fluxtuber` program over its local API
//! and starts it when it is not running, so closing this window never stops the overlay.

// A Windows release opens the window alone, without a console window beside it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod api;
mod app;
mod arrange;
mod avatar_pose;
mod checklist;
mod controllers;
mod costume_edit;
mod deck;
mod effect_template;
mod fx_layers;
mod global_keys;
mod i18n;
mod look_edit;
mod pages;
mod picker;
mod portal_keys;
mod prefs;
mod qr;
mod server;
mod shot;
mod theme;
mod widgets;
#[cfg(windows)]
mod win_keys;

/// Reverse-DNS id shared by the desktop file, the icon and the Wayland window.
pub const APP_ID: &str = "io.github.yellowhearth1.FluxTuber";

fn main() -> iced::Result {
    let options = app::Options::from_env_and_args();
    i18n::init(options.prefs.language.as_deref());
    let window = iced::window::Settings {
        size: start_size(),
        min_size: Some(iced::Size::new(380.0, 480.0)),
        icon: window_icon(),
        // The desktop matches the window to its .desktop file by this id, on X11 and Wayland.
        #[cfg(target_os = "linux")]
        platform_specific: iced::window::settings::PlatformSpecific {
            application_id: APP_ID.to_owned(),
            ..Default::default()
        },
        ..Default::default()
    };
    iced::application(
        move || app::App::boot(options.clone()),
        app::App::update,
        app::App::view,
    )
    .title(app::App::title)
    .theme(app::App::theme)
    .subscription(app::App::subscription)
    .window(window)
    .antialiasing(false)
    .run()
}

/// The program's icon for the window. Wayland compositors find the icon through the app id and
/// the desktop file; many X11 window managers and task bars only show the icon a window sets
/// itself. `assets/window-icon.png` is the desktop icon
/// (`packaging/desktop/io.github.yellowhearth1.FluxTuber.svg`) rendered at 64 × 64.
fn window_icon() -> Option<iced::window::Icon> {
    let picture = image::load_from_memory(include_bytes!("../assets/window-icon.png")).ok()?;
    let rgba = picture.into_rgba8();
    let (width, height) = rgba.dimensions();
    iced::window::icon::from_rgba(rgba.into_raw(), width, height).ok()
}

/// Window size: 1080 × 720, or `APP_SIZE=420x760` for checks of the narrow layout.
fn start_size() -> iced::Size {
    std::env::var("APP_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some(iced::Size::new(w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or(iced::Size::new(1080.0, 720.0))
}
