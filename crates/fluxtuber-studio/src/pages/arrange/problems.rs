//! What the artist may still want to fix: the checks' findings as short lines under the canvas.

use std::collections::HashMap;

use iced::Element;
use iced::widget::column;

use crate::app::{Arrange, Message};
use crate::arrange::checks::{self, Problem};
use crate::i18n::t;
use crate::theme::{Colors, size};
use crate::widgets;

fn problem_text(problem: &Problem) -> String {
    match problem {
        Problem::NoMouth => t!("arrange-check-no-mouth"),
        Problem::NoBlink => t!("arrange-check-no-blink"),
        Problem::Unreadable(name) => t!("arrange-check-unreadable", name = name.clone()),
        Problem::OffCanvas(name) => t!("arrange-check-off-canvas", name = name.clone()),
        Problem::PivotOutside(name) => t!("arrange-check-pivot", name = name.clone()),
        Problem::Huge(name, w, h) => {
            let (w, h): (u32, u32) = (*w, *h);
            t!("arrange-check-huge", name = name.clone(), w = w, h = h)
        }
    }
}

/// What the artist may still want to fix, or that all is well.
pub(super) fn list<'a>(a: &Arrange, c: Colors) -> Element<'a, Message> {
    let sizes: HashMap<String, (f32, f32)> = a
        .pictures
        .iter()
        .map(|(path, p)| (path.clone(), (p.width, p.height)))
        .collect();
    let found = checks::problems(&a.parts, &sizes, a.canvas());
    if found.is_empty() {
        return widgets::status(t!("arrange-check-ok"), widgets::Tone::Good, c);
    }
    let mut list = column![].spacing(size::XS);
    for line in problem_lines(&found) {
        list = list.push(widgets::status(line, widgets::Tone::Wait, c));
    }
    list.into()
}

/// Most parts with their pivot outside the picture that get a line each; more share one line,
/// because an imported avatar can have dozens and the list would push the canvas away.
const PIVOT_LINES: usize = 2;
/// Part names that line lists before it says how many more there are.
const PIVOT_NAMES: usize = 4;

/// The lines for what the checks found, with many parts whose pivot is outside put together.
fn problem_lines(found: &[Problem]) -> Vec<String> {
    let pivots: Vec<&str> = found
        .iter()
        .filter_map(|p| match p {
            Problem::PivotOutside(name) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    let together = pivots.len() > PIVOT_LINES;
    let mut lines: Vec<String> = found
        .iter()
        .filter(|p| !(together && matches!(p, Problem::PivotOutside(_))))
        .map(problem_text)
        .collect();
    if together {
        let mut names = pivots[..PIVOT_NAMES.min(pivots.len())].join(", ");
        if pivots.len() > PIVOT_NAMES {
            names.push_str(&format!(" (+{})", pivots.len() - PIVOT_NAMES));
        }
        lines.push(t!(
            "arrange-check-pivot-many",
            count = pivots.len(),
            names = names
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_pivots_outside_share_one_line() {
        let pivots = |n: usize| -> Vec<Problem> {
            (0..n)
                .map(|i| Problem::PivotOutside(format!("p{i}")))
                .collect()
        };
        assert_eq!(problem_lines(&pivots(2)).len(), 2);
        let mut found = pivots(30);
        found.insert(0, Problem::NoBlink);
        let lines = problem_lines(&found);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[1].contains("p3") && !lines[1].contains("p4,") && lines[1].contains("+26"));
    }
}
