//! Timer rules (`Trigger::Timer`): each one plays every so many seconds, give or take its
//! spread, through the same dispatcher as a reward, so cooldowns, targets and the pace limit
//! hold for it too.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fluxtuber_redeems::dispatch::{clock_seed, roll};
use fluxtuber_redeems::{Happened, Redemption, Source};

use crate::http::AppState;

/// How often the timers are looked at.
const TICK: Duration = Duration::from_secs(1);

/// The gap before a timer's next play: `every` seconds, moved by up to `spread` seconds
/// earlier or later.
pub(super) fn next_gap(every: u32, spread: u32, dice: &mut u64) -> Duration {
    let spread = u64::from(spread.min(every.saturating_sub(1)));
    let earliest = u64::from(every) - spread;
    let shift = if spread == 0 {
        0
    } else {
        roll(dice) % (2 * spread + 1)
    };
    Duration::from_secs((earliest + shift).max(1))
}

/// Runs for as long as the server does, sending each timer rule's plays to the dispatcher.
pub(super) async fn run(state: Arc<AppState>) {
    let sender = super::sender(&state);
    let mut dice = clock_seed();
    let mut due: BTreeMap<String, (Instant, (u32, u32))> = BTreeMap::new();
    let mut count: u64 = 0;
    loop {
        tokio::time::sleep(TICK).await;
        let timers: Vec<(String, (u32, u32))> = state
            .redeems
            .lock()
            .settings
            .rules
            .iter()
            .filter(|r| r.enabled)
            .filter_map(|r| r.trigger.timer().map(|t| (r.id.clone(), t)))
            .collect();
        due.retain(|id, (_, was)| timers.iter().any(|(i, t)| i == id && t == was));
        let now = Instant::now();
        for (id, timer) in timers {
            let (at, _) = due
                .entry(id.clone())
                .or_insert_with(|| (now + next_gap(timer.0, timer.1, &mut dice), timer));
            if now < *at {
                continue;
            }
            *at = now + next_gap(timer.0, timer.1, &mut dice);
            count += 1;
            let tick = Redemption {
                source: Source::Timer,
                id: format!("timer-{id}-{count}"),
                reward_id: id,
                reward_title: String::new(),
                viewer: String::new(),
                input: String::new(),
                happened: Happened::Timer,
            };
            // A full queue means effects are piling up already; this play is dropped.
            let _ = sender.try_send(tick);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_stay_within_the_spread() {
        let mut dice = 7;
        for _ in 0..500 {
            let gap = next_gap(30, 10, &mut dice).as_secs();
            assert!((20..=40).contains(&gap), "{gap}");
        }
        assert_eq!(next_gap(45, 0, &mut dice), Duration::from_secs(45));
        assert!(next_gap(10, 50, &mut dice) >= Duration::from_secs(1));
    }
}
