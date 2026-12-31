use roxmltree::Document;

use super::*;

const XML: &str = r#"<Config>
  <layers>
    <layer id="head" visible="1"/>
    <layer id="hat" visible="1"/>
    <layer id="glasses" visible="0"/>
    <layer id="tears" visible="1"><TagList><Tag visible="0">sad</Tag></TagList></layer>
    <layer id="frown" visible="1"/>
    <layer id="box" isFolder="1" visible="0"/>
    <layer id="bat" inFolder="box" visible="1"/>
  </layers>
  <hotkeys>
    <hotkey name="Glasses" enabled="1"><state id="glasses" state="1"/></hotkey>
    <hotkey name="Сумний" enabled="1"><state id="hat" state="0"/><tagState tagId="sad" state="1"/></hotkey>
    <hotkey name="Off" enabled="0"><state id="hat" state="0"/></hotkey>
    <hotkey name="Same as glasses"><state id="glasses" visible="1"/></hotkey>
    <hotkey name="Nothing"><state id="head" state="1"/><state id="bat" state="2"/></hotkey>
    <hotkey name="Bat"><state id="box" state="1"/></hotkey>
  </hotkeys>
</Config>"#;

fn parsed<T>(f: impl FnOnce(&States, &[Layer]) -> T) -> T {
    let doc = Document::parse(XML).expect("test xml should parse");
    let root = doc.root_element();
    let nodes: Vec<Node> = child(root, "layers")
        .expect("layers")
        .children()
        .filter(|n| n.has_tag_name("layer"))
        .collect();
    let folder = |n: &Node| {
        n.attribute("inFolder").and_then(|id| {
            nodes
                .iter()
                .find(|f| f.attribute("id") == Some(id))
                .copied()
        })
    };
    let layers: Vec<Layer> = nodes
        .iter()
        .filter(|n| !flag(**n, "isFolder", false))
        .map(|n| Layer::of(*n, folder(n)))
        .collect();
    let states = read(root, &nodes);
    f(&states, &layers)
}

fn ids(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

#[test]
fn a_layer_shows_when_it_its_folder_and_its_tags_show() {
    parsed(|states, layers| {
        let first: Vec<&str> = layers
            .iter()
            .filter(|l| states.shows_at_first(l))
            .map(|l| l.id)
            .collect();
        assert_eq!(first, ["head", "hat", "frown"]);
    });
}

#[test]
fn states_become_changes_without_repeats_or_empty_ones() {
    let mut warnings = Warnings::default();
    let changes = parsed(|states, layers| states.changes(layers, &mut warnings));
    let short: Vec<(&str, Vec<&str>, Vec<&str>)> = changes
        .iter()
        .map(|c| (c.name.as_str(), ids(&c.show), ids(&c.hide)))
        .collect();
    assert_eq!(
        short,
        [
            ("glasses", vec!["glasses"], vec![]),
            ("state-2", vec!["tears"], vec!["hat"]),
            ("bat", vec!["bat"], vec![]),
        ]
    );
    assert_eq!(changes[1].label.as_deref(), Some("Сумний"));
    assert!(warnings.into_vec().is_empty());
}

#[test]
fn adding_states_become_toggles_unless_another_state_shares_their_layers() {
    let parts: HashMap<String, Vec<String>> = [
        ("glasses", vec!["p3"]),
        ("frown", vec!["p4", "p5"]),
        ("hat", vec!["p2"]),
        ("bat", vec!["p6"]),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.into_iter().map(str::to_owned).collect()))
    .collect();
    let change = |name: &str, show: &[&str], hide: &[&str]| Change {
        name: name.to_owned(),
        label: None,
        show: show.iter().map(|s| (*s).to_owned()).collect(),
        hide: hide.iter().map(|s| (*s).to_owned()).collect(),
    };
    let changes = [
        change("glasses", &["glasses"], &[]),
        change("sad", &["frown"], &["hat"]),
        change("bat", &["bat"], &[]),
        change("bat-and-glasses", &["bat", "glasses"], &["hat"]),
    ];
    let mut warnings = Warnings::default();
    let (expressions, toggles) = to_moods(&changes, &parts, &mut warnings);
    let names = |v: Vec<&str>| v.into_iter().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(
        expressions
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["glasses", "sad", "bat", "bat-and-glasses"],
        "the last state brings in the glasses and the bat too"
    );
    assert!(toggles.is_empty());
    assert_eq!(expressions[1].show, names(vec!["p4", "p5"]));
    assert_eq!(expressions[1].hide, names(vec!["p2"]));

    let (expressions, toggles) = to_moods(&changes[..3], &parts, &mut warnings);
    assert_eq!(
        toggles.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        ["glasses", "bat"]
    );
    assert_eq!(toggles[0].parts, names(vec!["p3"]));
    assert_eq!(expressions.len(), 1);
}

#[test]
fn names_are_safe_and_unique() {
    let mut taken = BTreeSet::new();
    assert_eq!(unique_name("Happy Face!", 0, &mut taken), "happy-face");
    assert_eq!(unique_name("happy  face", 1, &mut taken), "happy-face-2");
    assert_eq!(unique_name("Злий", 2, &mut taken), "state-3");
    assert_eq!(unique_name("", 3, &mut taken), "state-4");
    let long = unique_name(&"a".repeat(80), 4, &mut taken);
    assert!(fluxtuber_format::costume::is_costume_name(&long));
    assert_eq!(label("  "), None);
    assert_eq!(
        label(&"я".repeat(100)).map(|l| l.chars().count()),
        Some(MAX_COSTUME_LABEL)
    );
}

#[test]
fn a_layer_hides_with_the_layer_it_moves_with_unless_told_not_to() {
    let xml = r#"<Config><layers>
        <layer id="hat" visible="1"/>
        <layer id="feather" motionParent="hat"/>
        <layer id="tip" motionParent="feather"/>
        <layer id="pin" motionParent="hat" hideWithParent="0"/>
        <layer id="loop" motionParent="loop"/>
      </layers><hotkeys>
        <hotkey name="No hat"><state id="hat" state="0"/></hotkey>
      </hotkeys></Config>"#;
    let doc = Document::parse(xml).expect("test xml should parse");
    let root = doc.root_element();
    let nodes: Vec<Node> = child(root, "layers")
        .expect("layers")
        .children()
        .filter(|n| n.has_tag_name("layer"))
        .collect();
    let by_id: HashMap<&str, Node> = nodes
        .iter()
        .filter_map(|n| n.attribute("id").map(|id| (id, *n)))
        .collect();
    let layers: Vec<Layer> = nodes
        .iter()
        .map(|n| Layer::of(*n, None).hiding_with(*n, &by_id))
        .collect();
    let states = read(root, &nodes);
    let mut warnings = Warnings::default();
    let changes = states.changes(&layers, &mut warnings);
    assert_eq!(changes.len(), 1);
    assert_eq!(ids(&changes[0].hide), ["hat", "feather", "tip"]);
    assert!(layers.iter().all(|l| l.parents.len() <= MAX_PARENTS));
}
