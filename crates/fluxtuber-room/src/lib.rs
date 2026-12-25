//! FluxTuber rooms (docs/instance-voice/DESIGN.md §5): who may come in and how they prove it.
//! Plain data and rules with no I/O; the server stores it and makes the random tokens.

pub mod b64;
pub mod room;
pub mod sha256;

pub use room::{
    Ban, Invite, Member, NewInvite, PersonId, Profile, Refused, Request, Room, Session, Settings,
    Standing, token_hash,
};
