//! «Пульт»: what a tile or its key combination does, and how a tile gets its combination
//! (crate::deck has the rules).

use std::collections::BTreeMap;

use fluxtuber_redeems::EffectId;
use iced::Task;
use iced::keyboard::Modifiers;
use iced::keyboard::key::Physical;

use super::{App, Message};
use crate::deck::{Action, Combo};
use crate::global_keys::Heard;
use crate::i18n::t;
use crate::widgets::Tone;

/// What the pult page keeps while it is open.
#[derive(Debug, Default)]
pub struct Form {
    /// Whose tiles show; `None` picks the program's microphone's person or the first one.
    pub person: Option<String>,
    /// The tile waiting for its key combination.
    pub listening: Option<(String, Action)>,
    /// People whose push-to-talk is held down now, by a key or a tile.
    pub held: Vec<String>,
    /// What the last new combination did, shown where the waiting line was, so the tiles
    /// do not move.
    pub said: Option<(String, Tone)>,
}

/// Pult messages.
#[derive(Debug, Clone)]
pub enum DeckMsg {
    /// Show this person's tiles.
    Person(String),
    /// A tile was pressed.
    Run(String, Action),
    /// The push-to-talk tile went down (`true`) or came up.
    Hold(String, bool),
    /// Wait for the next key combination for this tile.
    Listen(String, Action),
    /// Take a tile's combination away.
    Forget(String, Action),
    /// Stop waiting for a combination.
    Cancel,
    /// A key went down where no field took it: the key, what was held with it, and whether
    /// it is the key repeating.
    KeyDown(Physical, Modifiers, bool),
    /// A key came up.
    KeyUp(Physical),
    /// A combination heard while another window is in front.
    Heard(crate::global_keys::Heard),
    /// Switch combinations outside the window on or off.
    Everywhere(bool),
    /// Offer the combinations to the desktop's portal on Wayland, or stop.
    Portal(bool),
    /// Listen to gamepads and MIDI controllers, or stop.
    Controllers(bool),
    /// A gamepad button or a MIDI pad went down or up.
    Controller(crate::global_keys::Heard),
    /// Copy the tile's command, for the desktop's own hotkeys.
    Copy(String, Action),
    /// Give the number keys to this person's looks, as PNGTuber Plus does for its costumes.
    NumberKeys(String),
}

impl App {
    /// The person whose tiles show.
    pub(crate) fn deck_person(&self) -> Option<String> {
        let data = self.data.as_ref()?;
        let on_roster = |id: &str| data.participants.iter().any(|p| p.fluxer_user_id == id);
        self.deck
            .person
            .clone()
            .filter(|id| on_roster(id))
            .or_else(|| {
                data.local_mic
                    .settings
                    .person
                    .clone()
                    .filter(|id| on_roster(id))
            })
            .or_else(|| data.participants.first().map(|p| p.fluxer_user_id.clone()))
    }

    pub(super) fn update_deck(&mut self, message: DeckMsg) -> Task<Message> {
        match message {
            DeckMsg::Person(id) => {
                self.deck.person = Some(id);
                Task::none()
            }
            DeckMsg::Run(person, action) => self.run_tile(person, action),
            DeckMsg::Hold(person, down) => self.hold(person, down),
            DeckMsg::Listen(person, action) => {
                self.deck.said = None;
                self.deck.listening = Some((person, action));
                Task::none()
            }
            DeckMsg::Forget(person, action) => {
                self.prefs.keys.forget(&person, &action);
                self.prefs.save();
                Task::none()
            }
            DeckMsg::Cancel => {
                self.deck.listening = None;
                Task::none()
            }
            DeckMsg::KeyDown(physical, modifiers, repeat) => {
                let Some(combo) = Combo::of(&physical, modifiers) else {
                    return Task::none();
                };
                if let Some((person, action)) = self.deck.listening.take() {
                    return self.bind(person, action, combo);
                }
                if repeat {
                    return Task::none();
                }
                self.pressed(&combo)
            }
            DeckMsg::KeyUp(physical) => match Combo::of(&physical, Modifiers::empty()) {
                Some(combo) => self.key_up(&combo.key),
                None => Task::none(),
            },
            DeckMsg::Heard(Heard::Down(combo)) => self.pressed(&combo),
            DeckMsg::Heard(Heard::Up(key)) => self.key_up(&key),
            DeckMsg::Heard(Heard::Taken(combo)) => {
                self.deck.said = Some((t!("deck-key-taken", keys = combo.label()), Tone::Wait));
                Task::none()
            }
            DeckMsg::Heard(Heard::NoPortal) => {
                self.deck.said = Some((t!("deck-portal-missing"), Tone::Wait));
                Task::none()
            }
            DeckMsg::Everywhere(on) => {
                self.prefs.keys_everywhere = on;
                self.prefs.save();
                Task::none()
            }
            DeckMsg::Portal(on) => {
                self.prefs.keys_portal = on;
                self.prefs.save();
                if on {
                    self.deck.said = Some((t!("deck-portal-asked"), Tone::Wait));
                }
                Task::none()
            }
            DeckMsg::Controllers(on) => {
                self.prefs.controllers = on;
                self.prefs.save();
                Task::none()
            }
            // A controller is heard while a tile waits too, so it can give the tile its input.
            DeckMsg::Controller(Heard::Down(combo)) => match self.deck.listening.take() {
                Some((person, action)) => self.bind(person, action, combo),
                None => self.pressed(&combo),
            },
            DeckMsg::Controller(Heard::Up(key)) => self.key_up(&key),
            DeckMsg::Controller(_) => Task::none(),
            DeckMsg::NumberKeys(person) => {
                let names: Vec<String> = self
                    .deck_avatar()
                    .map(|a| a.expressions.into_iter().map(|e| e.name).collect())
                    .unwrap_or_default();
                let given = self.prefs.keys.number_keys(&person, &names);
                self.prefs.save();
                self.deck.said = Some((t!("deck-number-keys-done", count = given), Tone::Good));
                Task::none()
            }
            DeckMsg::Copy(person, action) => {
                let hold = (t!("hotkeys-mic-hold"), t!("hotkeys-mic-release"));
                let command =
                    crate::deck::command(self.client.base(), &person, &action, (&hold.0, &hold.1));
                self.deck.said = Some((
                    t!("deck-copied", tile = self.tile_name(&action)),
                    Tone::Good,
                ));
                iced::clipboard::write(command)
            }
        }
    }

    /// A combination went down: its tile acts.
    fn pressed(&mut self, combo: &Combo) -> Task<Message> {
        let Some(b) = self.prefs.keys.find(combo).cloned() else {
            return Task::none();
        };
        if b.action == Action::MicHold {
            self.hold(b.person, true)
        } else {
            self.run_tile(b.person, b.action)
        }
    }

    /// A key came up: push-to-talk held by it lets go.
    fn key_up(&mut self, key: &str) -> Task<Message> {
        let people: Vec<String> = self
            .prefs
            .keys
            .held_by(key)
            .map(|b| b.person.clone())
            .filter(|p| self.deck.held.contains(p))
            .collect();
        Task::batch(people.into_iter().map(|p| self.hold(p, false)))
    }

    fn bind(&mut self, person: String, action: Action, combo: Combo) -> Task<Message> {
        let label = combo.label();
        let taken = self.prefs.keys.set(&person, action, combo);
        self.prefs.save();
        self.error = None;
        let said = match taken {
            Some(b) => t!(
                "deck-key-moved",
                keys = label,
                from = self.tile_name(&b.action)
            ),
            None => t!("deck-key-set", keys = label),
        };
        self.deck.said = Some((said, Tone::Good));
        Task::none()
    }

    /// Push-to-talk down or up, once per change.
    fn hold(&mut self, person: String, down: bool) -> Task<Message> {
        let was = self.deck.held.contains(&person);
        if was == down {
            return Task::none();
        }
        if down {
            self.deck.held.push(person.clone());
        } else {
            self.deck.held.retain(|p| p != &person);
        }
        let client = self.client.clone();
        self.switch(client.mic(person, Some(down), false))
    }

    /// Runs a tile's request; the page does not move for a notice, so tiles stay put.
    fn switch<F>(&mut self, action: F) -> Task<Message>
    where
        F: Future<Output = Result<(), crate::api::ApiError>> + Send + 'static,
    {
        self.error = None;
        Task::perform(action, Message::Switched)
    }

    /// Does what a tile says, now.
    fn run_tile(&mut self, person: String, action: Action) -> Task<Message> {
        let client = self.client.clone();
        match action {
            Action::AsDrawn => self.switch(client.set_expression(person, None)),
            Action::Expression(name) => self.switch(client.set_expression(person, Some(name))),
            Action::Toggle(name) => {
                let on = !self.toggle_on(&person, &name);
                self.switch(client.set_toggle(person, name, on))
            }
            Action::NextExpression => self.switch(client.next_expression(person)),
            Action::NextInGroup(group) => self.switch(client.next_in_group(person, group)),
            Action::NextAvatar => self.switch(client.next_avatar(person)),
            Action::TakeOff => self.switch(client.take_off_costume(person)),
            Action::MicFlip => self.switch(client.mic(person, None, true)),
            // The tile holds while it is pressed (DeckMsg::Hold); a click alone says nothing.
            Action::MicHold => Task::none(),
            Action::Effect(id) => {
                self.switch(client.play(EffectId::new(id), Some(person), BTreeMap::new()))
            }
            Action::StopEffects => self.switch(client.stop_effects()),
        }
    }

    /// Whether a person's toggle is on now.
    pub(crate) fn toggle_on(&self, person: &str, name: &str) -> bool {
        let Some(data) = self.data.as_ref() else {
            return false;
        };
        let toggle = data
            .participants
            .iter()
            .find(|p| p.fluxer_user_id == person)
            .and_then(|p| data.avatars.iter().find(|a| a.id == p.avatar))
            .and_then(|a| a.toggles.iter().find(|t| t.name == name));
        let mood = data.moods.get(person).cloned().unwrap_or_default();
        toggle.is_some_and(|t| mood.is_on(t))
    }

    /// The words on a tile.
    pub(crate) fn tile_name(&self, action: &Action) -> String {
        let named = |name: &str| {
            crate::deck::tiles(
                self.deck_avatar().as_ref(),
                true,
                self.data
                    .as_ref()
                    .map_or(&[][..], |d| d.rewards.effects.as_slice()),
                crate::i18n::current(),
            )
            .into_iter()
            .find(|t| &t.action == action)
            .and_then(|t| t.name)
            .unwrap_or_else(|| name.to_owned())
        };
        match action {
            Action::AsDrawn => t!("deck-as-drawn"),
            Action::Expression(name) | Action::Toggle(name) => named(name),
            Action::NextExpression => t!("deck-next-expression"),
            Action::NextInGroup(group) => t!("deck-next-in-group", group = group.clone()),
            Action::NextAvatar => t!("deck-next-avatar"),
            Action::TakeOff => t!("deck-take-off"),
            Action::MicFlip => t!("deck-mic-flip"),
            Action::MicHold => t!("deck-mic-hold"),
            Action::Effect(id) => named(id),
            Action::StopEffects => t!("deck-stop-effects"),
        }
    }

    /// The combinations the desktop's portal is asked for, each with the words its dialog
    /// shows: what the tile does, and to whom. They depend on nothing that changes while the
    /// pult is used, so the desktop is not asked again for nothing.
    pub(crate) fn portal_wanted(&self) -> Vec<crate::portal_keys::Wanted> {
        let people = self.data.as_ref().map(|d| &d.participants);
        self.prefs
            .keys
            .0
            .iter()
            .filter(|b| crate::global_keys::goes_far(&b.combo))
            .map(|b| {
                let what = match &b.action {
                    Action::Expression(name) | Action::Toggle(name) | Action::Effect(name) => {
                        name.clone()
                    }
                    other => self.tile_name(other),
                };
                let who = people
                    .and_then(|all| all.iter().find(|p| p.fluxer_user_id == b.person))
                    .map_or_else(|| b.person.clone(), |p| p.display_name.clone());
                crate::portal_keys::Wanted {
                    combo: b.combo.clone(),
                    description: format!("FluxTuber: {what} ({who})"),
                }
            })
            .collect()
    }

    /// The avatar the pult's person wears.
    pub(crate) fn deck_avatar(&self) -> Option<crate::api::Avatar> {
        let data = self.data.as_ref()?;
        let person = self.deck_person()?;
        let p = data
            .participants
            .iter()
            .find(|p| p.fluxer_user_id == person)?;
        data.avatars.iter().find(|a| a.id == p.avatar).cloned()
    }
}
