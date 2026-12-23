//! Rainbow parts (`rainbow_ms`): a picture multiplied by a pure colour that goes round the hues.

/// Fastest and slowest round of the rainbow, in milliseconds.
pub const RAINBOW_MS: std::ops::RangeInclusive<u32> = 500..=120_000;

/// The colour a rainbow part is multiplied by `ms` after it appeared: a pure colour whose hue
/// starts at red and goes round once every `period_ms`. The overlay's `tint.js` counts the same.
pub fn rainbow_at(period_ms: u32, ms: f64) -> [u8; 3] {
    let turn = (ms / f64::from(period_ms.max(1))).rem_euclid(1.0) * 6.0;
    let sector = turn.floor();
    let f = turn - sector;
    let (up, down) = ((f * 255.0).round() as u8, ((1.0 - f) * 255.0).round() as u8);
    match sector as u8 {
        0 => [255, up, 0],
        1 => [down, 255, 0],
        2 => [0, 255, up],
        3 => [0, down, 255],
        4 => [up, 0, 255],
        _ => [255, 0, down],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same table as tools/overlay/rainbow_check.js, so the window and OBS agree.
    #[test]
    fn rainbow_goes_round_the_colours() {
        let round = 6000;
        let expected = [
            (0.0, [255, 0, 0]),
            (250.0, [255, 64, 0]),
            (1000.0, [255, 255, 0]),
            (3000.0, [0, 255, 255]),
            (5750.0, [255, 0, 64]),
            (6000.0, [255, 0, 0]),
            (-1000.0, [255, 0, 255]),
        ];
        for (ms, colour) in expected {
            assert_eq!(rainbow_at(round, ms), colour, "at {ms} ms");
        }
    }
}
