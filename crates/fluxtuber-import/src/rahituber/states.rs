//! RahiTuber states: hotkeys that show or hide layers, folders and tags.
//!
//! The file keeps them in `<hotkeys>`: one `<hotkey name=… enabled=…>` per state, with
//! `<state id=LAYER state=0|1/>` children (0 hides, 1 shows; older files write `visible=`) and
//! `<tagState tagId=TAG state=0|1/>` children for every layer that carries the tag. A layer
//! lists its tags as `<TagList><Tag visible=…>name</Tag></TagList>`; `visible` there is the
//! tag's own starting value. A layer shows when it, its folder and all of its tags show.
//! A layer that moves with another one (`motionParent`) also hides with it unless
//! `hideWithParent` is off, and so on up while each layer hides with its own.
//!
//! In FluxTuber a state that only brings in layers that are hidden at first becomes a toggle,
//! so several can be on together as in RahiTuber; any other state becomes an expression.

use std::collections::{BTreeSet, HashMap};

use fluxtuber_format::costume::MAX_COSTUME_LABEL;
use fluxtuber_format::expression::{MAX_EXPRESSIONS, MAX_LISTED_PARTS, MAX_TOGGLES};
use fluxtuber_format::{Expression, Toggle};
use roxmltree::Node;

use super::{child, flag};
use crate::error::{WarningCode, Warnings};

/// One state as the file has it: what it sets for layers (and folders) and for tags.
#[derive(Debug, Default)]
struct Hotkey {
    name: String,
    layers: HashMap<String, bool>,
    tags: HashMap<String, bool>,
}

/// A state after working out which layers it brings in and which it takes away.
#[derive(Debug, PartialEq)]
pub(super) struct Change {
    pub name: String,
    pub label: Option<String>,
    pub show: Vec<String>,
    pub hide: Vec<String>,
}

impl Change {
    /// Only brings in layers that are hidden at first: a toggle.
    fn adds_only(&self) -> bool {
        self.hide.is_empty()
    }
}

/// The states of a layer set and the starting values of its tags.
#[derive(Debug, Default)]
pub(super) struct States {
    hotkeys: Vec<Hotkey>,
    tag_defaults: HashMap<String, bool>,
}

/// One layer as the states see it: its id, its own and its folder's starting visibility, and
/// its tags.
pub(super) struct Layer<'a> {
    pub id: &'a str,
    pub visible: bool,
    pub folder: Option<(&'a str, bool)>,
    pub tags: Vec<String>,
    /// The layers it moves with and hides with, nearest first: each one's id, starting
    /// visibility and tags.
    pub parents: Vec<Parent<'a>>,
}

/// A layer another one hides with.
pub(super) struct Parent<'a> {
    pub id: &'a str,
    pub visible: bool,
    pub tags: Vec<String>,
}

/// The most motion parents followed up, which also stops a loop.
const MAX_PARENTS: usize = 64;

impl<'a> Layer<'a> {
    pub fn of(layer: Node<'a, 'a>, folder: Option<Node<'a, 'a>>) -> Self {
        Self {
            id: layer.attribute("id").unwrap_or(""),
            visible: flag(layer, "visible", true),
            folder: folder.map(|f| (f.attribute("id").unwrap_or(""), flag(f, "visible", true))),
            tags: tags(layer).into_iter().map(|(name, _)| name).collect(),
            parents: Vec::new(),
        }
    }

    /// The same layer with the motion parents it hides with, found in `by_id`.
    pub fn hiding_with(
        mut self,
        layer: Node<'a, 'a>,
        by_id: &HashMap<&'a str, Node<'a, 'a>>,
    ) -> Self {
        let mut current = layer;
        while flag(current, "hideWithParent", true) && self.parents.len() < MAX_PARENTS {
            let Some(parent) = current
                .attribute("motionParent")
                .and_then(|id| by_id.get(id))
                .copied()
            else {
                break;
            };
            self.parents.push(Parent {
                id: parent.attribute("id").unwrap_or(""),
                visible: flag(parent, "visible", true),
                tags: tags(parent).into_iter().map(|(name, _)| name).collect(),
            });
            current = parent;
        }
        self
    }
}

/// The tag names of a layer with each tag's starting value.
fn tags(layer: Node) -> Vec<(String, bool)> {
    let Some(list) = child(layer, "TagList") else {
        return Vec::new();
    };
    list.children()
        .filter(|n| n.has_tag_name("Tag"))
        .filter_map(|t| {
            let name = t.text()?.trim();
            (!name.is_empty()).then(|| (name.to_owned(), flag(t, "visible", true)))
        })
        .collect()
}

/// Reads `<hotkeys>` and the tags of `layers`. Turned-off states are left out.
pub(super) fn read(root: Node, layers: &[Node]) -> States {
    let mut tag_defaults = HashMap::new();
    for layer in layers {
        for (name, visible) in tags(*layer) {
            tag_defaults.entry(name).or_insert(visible);
        }
    }
    let hotkeys = child(root, "hotkeys")
        .map(|h| {
            h.children()
                .filter(|n| n.has_tag_name("hotkey") && flag(*n, "enabled", true))
                .map(hotkey)
                .collect()
        })
        .unwrap_or_default();
    States {
        hotkeys,
        tag_defaults,
    }
}

fn hotkey(node: Node) -> Hotkey {
    let setting = |n: Node| match n.attribute("state").map(str::trim) {
        Some("0") => Some(false),
        Some("1") => Some(true),
        Some(_) => None,
        None => n.attribute("visible").map(|_| flag(n, "visible", true)),
    };
    let mut out = Hotkey {
        name: node.attribute("name").unwrap_or("").trim().to_owned(),
        ..Hotkey::default()
    };
    for n in node.children() {
        if n.has_tag_name("state")
            && let (Some(id), Some(on)) = (n.attribute("id").filter(|i| !i.is_empty()), setting(n))
        {
            out.layers.insert(id.to_owned(), on);
        } else if n.has_tag_name("tagState")
            && let (Some(tag), Some(on)) =
                (n.attribute("tagId").filter(|t| !t.is_empty()), setting(n))
        {
            out.tags.insert(tag.to_owned(), on);
        }
    }
    out
}

impl States {
    /// Whether `layer` shows with `state` on, or at first when `state` is `None`.
    fn shows(&self, layer: &Layer, state: Option<&Hotkey>) -> bool {
        let own = |id: &str, start: bool| {
            state
                .and_then(|s| s.layers.get(id).copied())
                .unwrap_or(start)
        };
        let tag = |name: &String| {
            state
                .and_then(|s| s.tags.get(name).copied())
                .unwrap_or_else(|| self.tag_defaults.get(name).copied().unwrap_or(true))
        };
        own(layer.id, layer.visible)
            && layer.folder.is_none_or(|(id, start)| own(id, start))
            && layer.tags.iter().all(tag)
            && layer
                .parents
                .iter()
                .all(|p| own(p.id, p.visible) && p.tags.iter().all(tag))
    }

    /// Whether `layer` shows at first.
    pub fn shows_at_first(&self, layer: &Layer) -> bool {
        self.shows(layer, None)
    }

    /// What each state changes, in file order. States that change nothing, or change exactly
    /// what an earlier one does, are left out; states beyond FluxTuber's limits are left out
    /// with a warning.
    pub fn changes(&self, layers: &[Layer], warnings: &mut Warnings) -> Vec<Change> {
        let mut out: Vec<Change> = Vec::new();
        let mut names = BTreeSet::new();
        let (mut expressions, mut toggles) = (0, 0);
        for (k, state) in self.hotkeys.iter().enumerate() {
            let (mut show, mut hide) = (Vec::new(), Vec::new());
            for layer in layers.iter().filter(|l| !l.id.is_empty()) {
                match (self.shows(layer, None), self.shows(layer, Some(state))) {
                    (false, true) => show.push(layer.id.to_owned()),
                    (true, false) => hide.push(layer.id.to_owned()),
                    _ => {}
                }
            }
            let empty = show.is_empty() && hide.is_empty();
            if empty || out.iter().any(|c| c.show == show && c.hide == hide) {
                continue;
            }
            let change = Change {
                name: unique_name(&state.name, k, &mut names),
                label: label(&state.name),
                show,
                hide,
            };
            let count = if change.adds_only() {
                &mut toggles
            } else {
                &mut expressions
            };
            let limit = if change.adds_only() {
                MAX_TOGGLES
            } else {
                MAX_EXPRESSIONS
            };
            if *count == limit {
                warnings.add(WarningCode::ExtraStatesIgnored, &state.name);
                continue;
            }
            *count += 1;
            out.push(change);
        }
        out
    }
}

/// The states as FluxTuber toggles and expressions. `parts` gives the part ids made from each
/// layer id. A toggle whose parts another state also brings in becomes an expression, because a
/// part is either worn on its own or belongs to moods. A state that would list too many parts
/// is left out with a warning.
pub(super) fn to_moods(
    changes: &[Change],
    parts: &HashMap<String, Vec<String>>,
    warnings: &mut Warnings,
) -> (Vec<Expression>, Vec<Toggle>) {
    let ids = |layers: &[String]| -> Vec<String> {
        layers
            .iter()
            .flat_map(|l| parts.get(l).into_iter().flatten().cloned())
            .collect()
    };
    let shared = |c: &Change| {
        changes
            .iter()
            .filter(|o| !std::ptr::eq(*o, c))
            .any(|o| o.show.iter().any(|l| c.show.contains(l)))
    };
    let (mut expressions, mut toggles) = (Vec::new(), Vec::new());
    for change in changes {
        let (show, hide) = (ids(&change.show), ids(&change.hide));
        if show.is_empty() && hide.is_empty() {
            continue;
        }
        if show.len() > MAX_LISTED_PARTS || hide.len() > MAX_LISTED_PARTS {
            warnings.add(WarningCode::ExtraStatesIgnored, &change.name);
            continue;
        }
        if change.adds_only() && !shared(change) && toggles.len() < MAX_TOGGLES {
            toggles.push(Toggle {
                name: change.name.clone(),
                label: change.label.clone(),
                parts: show,
                ..Toggle::default()
            });
        } else if expressions.len() < MAX_EXPRESSIONS {
            expressions.push(Expression {
                name: change.name.clone(),
                label: change.label.clone(),
                show,
                hide,
                ..Expression::default()
            });
        } else {
            warnings.add(WarningCode::ExtraStatesIgnored, &change.name);
        }
    }
    (expressions, toggles)
}

/// The state's name as shown in the program, or none when it has no name.
fn label(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty()).then(|| name.chars().take(MAX_COSTUME_LABEL).collect())
}

/// A name keys and rewards can use: lower-case Latin letters, digits and dashes from the state's
/// own name, else `state-N`, made unique.
fn unique_name(name: &str, index: usize, taken: &mut BTreeSet<String>) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() || c == '_' {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let mut slug: String = slug.trim_end_matches('-').chars().take(24).collect();
    if slug.is_empty() {
        slug = format!("state-{}", index + 1);
    }
    let mut candidate = slug.clone();
    let mut n = 2;
    while !taken.insert(candidate.clone()) {
        candidate = format!("{slug}-{n}");
        n += 1;
    }
    candidate
}

#[cfg(test)]
mod tests;
