//! FluxTuber server library: everything the `fluxtuber` binary is made of, exposed so the
//! integration tests can start a real server.

pub mod assets;
pub mod autostart;
pub mod autostart_http;
pub mod avatars_http;
pub mod backup;
pub mod backup_http;
pub mod config;
pub mod costume_choice;
pub mod effects_http;
pub mod effects_lib;
pub mod fluxer;
pub mod fluxer_http;
pub mod guest_avatars;
pub mod guest_mic;
pub mod health;
pub mod http;
pub mod hub;
pub mod import_http;
pub mod library;
pub mod local_mic;
pub mod local_mic_http;
pub mod member_link;
pub mod member_link_http;
pub mod mic_http;
pub mod moods;
pub mod moods_http;
pub mod pairing;
pub mod presence;
pub mod public;
pub mod public_http;
pub mod redeems;
pub mod redeems_http;
pub mod room;
pub mod room_http;
pub mod store;
