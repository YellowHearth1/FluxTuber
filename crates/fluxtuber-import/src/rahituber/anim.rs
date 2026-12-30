//! RahiTuber sprite sheets. A picture element carries `<anim gridX gridY fps fCount loop/>`
//! (older files keep it on the layer as `<idleAnim>`, `<talkAnim>` and so on): a grid of frames
//! played `fps` times a second, `fCount` of them, again and again unless `loop` is false, and
//! from the first frame each time the layer shows when the layer has `restartAnimsOnVisible`.

use fluxtuber_format::Sheet;
use fluxtuber_format::manifest::{MAX_SHEET_FPS, MAX_SHEET_FRAMES, MAX_SHEET_SIDE};
use roxmltree::Node;

use super::{child, flag, number};

/// The layer-level name older files use for the animation of picture element `element`.
fn old_name(element: &str) -> Option<&'static str> {
    Some(match element {
        "IdleSprite" => "idleAnim",
        "TalkSprite" => "talkAnim",
        "BlinkSprite" => "blinkAnim",
        "TalkBlinkSprite" => "talkBlinkAnim",
        "ScreamSprite" => "screamAnim",
        _ => return None,
    })
}

/// The sheet of picture element `element` of `layer`, and whether it had to be simplified: a
/// sheet whose frames do not fill the grid stands on its first frame, because the empty cells
/// would flash; a grid with too many frames gives none.
pub(super) fn of(layer: Node, element: &str) -> (Option<Sheet>, bool) {
    let anim = child(layer, element)
        .and_then(|e| child(e, "anim"))
        .or_else(|| old_name(element).and_then(|name| child(layer, name)));
    let Some(anim) = anim else {
        return (None, false);
    };
    let side = |key: &str| number(anim, key, 1.0).clamp(1.0, f64::from(MAX_SHEET_SIDE)) as u32;
    let (columns, rows) = (side("gridX"), side("gridY"));
    let cells = columns * rows;
    if cells <= 1 {
        return (None, false);
    }
    if cells > MAX_SHEET_FRAMES {
        return (None, true);
    }
    let count = number(anim, "fCount", f64::from(cells));
    let fps = number(anim, "fps", 0.0).clamp(0.0, f64::from(MAX_SHEET_FPS)) as f32;
    let still = count < f64::from(cells);
    let sheet = Sheet {
        columns,
        rows,
        fps: if still { 0.0 } else { fps },
        once: !still && !flag(anim, "loop", true),
        // `restartAnimsOnVisible` is the layer's: its sheets start again each time it shows.
        restart: !still && flag(layer, "restartAnimsOnVisible", false),
        frame: 0,
    };
    (Some(sheet), still)
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use super::*;

    fn sheet_of(xml: &str, element: &str) -> (Option<Sheet>, bool) {
        let doc = Document::parse(xml).expect("test xml");
        of(doc.root_element(), element)
    }

    #[test]
    fn a_layer_can_start_its_sheets_again_when_it_shows() {
        let xml = r#"<layer restartAnimsOnVisible="1"><TalkSprite path="a.png">
            <anim gridX="2" gridY="1" fps="8" fCount="2"/></TalkSprite></layer>"#;
        assert!(sheet_of(xml, "TalkSprite").0.expect("a sheet").restart);
        let xml = r#"<layer><TalkSprite path="a.png">
            <anim gridX="2" gridY="1" fps="8" fCount="2"/></TalkSprite></layer>"#;
        assert!(!sheet_of(xml, "TalkSprite").0.expect("a sheet").restart);
    }

    #[test]
    fn a_grid_plays_at_its_speed() {
        let xml = r#"<layer><IdleSprite path="a.png">
            <anim gridX="4" gridY="2" fps="12" fCount="8" loop="0"/></IdleSprite></layer>"#;
        let (sheet, simplified) = sheet_of(xml, "IdleSprite");
        let sheet = sheet.expect("a sheet");
        assert_eq!(
            (sheet.columns, sheet.rows, sheet.fps, sheet.once),
            (4, 2, 12.0, true)
        );
        assert!(!simplified);
        assert_eq!(sheet_of(xml, "TalkSprite"), (None, false));
    }

    #[test]
    fn older_files_keep_it_on_the_layer() {
        let xml =
            r#"<layer><talkAnim gridX="3" gridY="1" fps="6"/><TalkSprite path="t.png"/></layer>"#;
        let (sheet, _) = sheet_of(xml, "TalkSprite");
        assert_eq!(
            sheet.map(|s| (s.columns, s.fps, s.once)),
            Some((3, 6.0, false))
        );
    }

    #[test]
    fn a_grid_with_empty_cells_stands_still_and_one_cell_is_no_sheet() {
        let xml = r#"<layer><IdleSprite><anim gridX="3" gridY="3" fps="10" fCount="7"/></IdleSprite></layer>"#;
        let (sheet, simplified) = sheet_of(xml, "IdleSprite");
        assert_eq!(sheet.map(|s| (s.fps, s.frame)), Some((0.0, 0)));
        assert!(simplified);
        let one = r#"<layer><IdleSprite><anim gridX="1" gridY="1" fps="10"/></IdleSprite></layer>"#;
        assert_eq!(sheet_of(one, "IdleSprite"), (None, false));
    }
}
