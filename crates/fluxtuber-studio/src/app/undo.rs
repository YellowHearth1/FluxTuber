//! Taking back the last deletion or shrink: a person taken off the list, a reward rule or an
//! avatar deleted by mistake, or an avatar shrunk too far comes back with one press, until
//! another page is opened.

use fluxtuber_redeems::Rule;
use iced::Task;

use super::{App, Message};
use crate::api::Participant;
use crate::i18n::t;

/// What was deleted last, kept so it can come back.
#[derive(Debug, Clone)]
pub enum Undo {
    /// A person taken off the list, with their name, avatar and whether they showed.
    Person(Participant),
    /// A reward rule and its place in the list.
    Rule(usize, Rule),
    /// An avatar's id, name and whole file from before it was shrunk.
    Avatar(String, String, Vec<u8>),
    /// A deleted avatar's name and whole file.
    Deleted(String, Vec<u8>),
}

impl Undo {
    /// The line shown beside the button that brings it back.
    pub fn line(&self) -> String {
        match self {
            Undo::Person(p) => {
                let name = if p.display_name.trim().is_empty() {
                    p.fluxer_user_id.clone()
                } else {
                    p.display_name.clone()
                };
                t!("undo-person", name = name)
            }
            Undo::Rule(_, rule) => t!("undo-rule", reward = rule.reward.clone()),
            Undo::Avatar(_, name, _) => t!("undo-shrink", name = name.clone()),
            Undo::Deleted(name, _) => t!("undo-avatar-deleted", name = name.clone()),
        }
    }
}

/// Where a deleted rule goes back: its old place, or the end when the list got shorter.
pub fn put_back(mut rules: Vec<Rule>, index: usize, rule: Rule) -> Vec<Rule> {
    let at = index.min(rules.len());
    rules.insert(at, rule);
    rules
}

impl App {
    /// Brings back what was deleted last.
    pub(super) fn undo_delete(&mut self) -> Task<Message> {
        match self.undo.take() {
            Some(Undo::Person(person)) => {
                let client = self.client.clone();
                self.act(client.put_participant(person))
            }
            Some(Undo::Rule(index, rule)) => {
                let rules = put_back(self.rules(), index, rule);
                self.save_rules(rules)
            }
            Some(Undo::Avatar(id, _, bytes)) => {
                let client = self.client.clone();
                self.act(client.replace_avatar(id, bytes))
            }
            Some(Undo::Deleted(_, bytes)) => {
                let client = self.client.clone();
                self.act(client.upload_avatar(bytes))
            }
            None => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(reward: &str) -> Rule {
        serde_json::from_value(serde_json::json!({
            "id": reward, "reward": reward, "effect": "shake", "target": { "kind": "everyone" }
        }))
        .expect("a rule")
    }

    #[test]
    fn a_rule_goes_back_to_its_place_or_the_end() {
        let names = |rules: &[Rule]| rules.iter().map(|r| r.reward.clone()).collect::<Vec<_>>();
        let back = put_back(vec![rule("a"), rule("c")], 1, rule("b"));
        assert_eq!(names(&back), ["a", "b", "c"]);
        let back = put_back(vec![rule("a")], 5, rule("b"));
        assert_eq!(names(&back), ["a", "b"]);
    }
}
