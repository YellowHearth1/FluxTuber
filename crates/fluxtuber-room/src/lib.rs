//! FluxTuber rooms (docs/instance-voice/DESIGN.md §5): who may come in and how they prove it.
//! Plain data and rules with no I/O; the server stores it and makes the random tokens.

pub mod avatar;
pub mod b64;
pub mod collab;
pub mod devices;
pub mod fed;
pub mod key_link;
pub mod room;
pub mod sha256;

pub use avatar::{GuestAvatar, Review};
pub use devices::Device;
pub use room::{
    Ban, DoorMode, Invite, Member, NewInvite, PersonId, Profile, Refused, Request, Room, Session,
    Settings, Standing, token_hash,
};
