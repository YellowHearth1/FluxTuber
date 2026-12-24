//! FluxTuber redeems: Twitch channel points and SyrnykCast points that play effects on the
//! avatars of people talking in Fluxer.
//!
//! The rules and the dispatcher are plain data and logic. The platform clients live in
//! [`syrnykcast`] and [`twitch`]; both hand over [`Redemption`]s through a channel.

pub mod dispatch;
pub mod effect;
pub mod rules;

pub use dispatch::{Dispatcher, Fired, OnStream, Outcome, Redemption, Skipped};
pub use effect::EffectId;
pub use rules::{Happened, MoodAction, Rule, Source, SourceFilter, Target, Trigger};
pub mod link;
pub mod syrnykcast;
pub mod twitch;
