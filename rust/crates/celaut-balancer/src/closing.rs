//! The activity window of a node (nodo#344): when it closes, what it does with a running
//! instance then, and when it opens again. The port of
//! `nodo:src/balancers/estimated_cost_sorter/interruption.py` and of
//! `schedule_closed_reason` in `nodo:src/utils/cost_functions/architecture_resources.py`.
//!
//! - The quote is the authority for one instance: the conditions `on-close` and `schedule`
//!   of `EstimatedCost.conditions` (nodo `src/utils/terms.py`: `closing_of`).
//! - The condition `schedule` of `Peer.conditions` is a hint: the open spans of one
//!   repeating day, in minutes from 00:00 UTC (start included, end not; an end before the
//!   start passes midnight). No condition: the node gives no schedule (always open).
//!
//! Input from a peer must never make this crate panic.

use celaut_proto::celaut::{EstimatedCost, Policy};

use crate::funding::funded_life_seconds;

/// The interruption class of a quote, best first (`interruption.py`): a class, never a
/// term of the score. The sort key of the balancer is the price bound, then this class,
/// then the score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Interruption {
    /// 0: `ON_CLOSE_REFUSE`, or no close scheduled.
    None = 0,
    /// 1: a hibernation at or after the end of the funded life.
    HibernateOutsideLife = 1,
    /// 2: a stop at or after the end of the funded life.
    StopOutsideLife = 2,
    /// 3: a hibernation before the end of the funded life.
    HibernateInsideLife = 3,
    /// 4: a stop before the end of the funded life.
    StopInsideLife = 4,
}

/// What a node does with a running instance when it closes: the names of the condition
/// `on-close` (nodo `src/utils/activity_window.py`: `ON_CLOSE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnClose {
    Refuse,
    Stop,
    Hibernate,
}

fn on_close_of(name: &str) -> OnClose {
    match name {
        "stop" => OnClose::Stop,
        "hibernate" => OnClose::Hibernate,
        _ => OnClose::Refuse,
    }
}

/// The `on-close` of a quote (`terms.closing_of`). A value that the formal does not give is
/// its default, `refuse`.
pub fn on_close(quote: &EstimatedCost) -> OnClose {
    on_close_of(crate::terms::closing_of(quote, 0).0)
}

/// `interruption_class`: the class of `quote` for a start funded with `initial_mu`
/// (`None`: no `initial_mu`, the default periods of the node), at the unix time `now`.
pub fn interruption_class(quote: &EstimatedCost, initial_mu: Option<u128>, now: i64) -> Interruption {
    let (name, closes_at) = crate::terms::closing_of(quote, now);
    let action = on_close_of(name);
    if !matches!(action, OnClose::Stop | OnClose::Hibernate) || closes_at <= 0 {
        return Interruption::None;
    }
    let end_of_life = now.saturating_add(funded_life_seconds(quote, initial_mu));
    let outside = closes_at >= end_of_life;
    match (action, outside) {
        (OnClose::Hibernate, true) => Interruption::HibernateOutsideLife,
        (OnClose::Hibernate, false) => Interruption::HibernateInsideLife,
        (_, true) => Interruption::StopOutsideLife,
        (_, false) => Interruption::StopInsideLife,
    }
}

/// The minutes of one day.
const DAY_MINUTES: i32 = 1440;

/// The spans of the condition `schedule` of `conditions` (`terms.read_schedule`), or `None`
/// when they say nothing: no spans (always open), or a span that cannot be read (a minute
/// out of 0 to 1439, or two equal edges) (`schedule_closed_reason`). The schedule is a
/// hint, so a doubt is never a reason to call a node closed.
fn readable_spans(conditions: &[Policy]) -> Option<Vec<(i32, i32)>> {
    let read = crate::terms::read_schedule(conditions);
    if read.is_empty() {
        return None;
    }
    let mut spans = Vec::with_capacity(read.len());
    for (start, end) in read {
        if !(0..DAY_MINUTES).contains(&start) || !(0..DAY_MINUTES).contains(&end) || start == end {
            return None;
        }
        spans.push((start, end));
    }
    Some(spans)
}

fn in_span(minute: i32, (start, end): (i32, i32)) -> bool {
    if start < end {
        start <= minute && minute < end
    } else {
        minute >= start || minute < end
    }
}

/// `schedule_closed_reason(...) is not None`: whether the announced schedule says that
/// the node is closed at the unix time `now`. False when the schedule says nothing.
pub fn schedule_closed(conditions: &[Policy], now: i64) -> bool {
    let Some(spans) = readable_spans(conditions) else {
        return false;
    };
    let minute = minute_of_day(now);
    !spans.iter().any(|s| in_span(minute, *s))
}

/// The minute of the UTC day of the unix time `t`.
fn minute_of_day(t: i64) -> i32 {
    (t.div_euclid(60).rem_euclid(i64::from(DAY_MINUTES))) as i32
}

/// The unix time, in seconds, at which the announced schedule opens next after `now`,
/// if it says that the node is closed at `now`. `None` when the schedule says nothing or
/// that the node is open. It is a hint, as the schedule is: the node can change it.
pub fn next_open(conditions: &[Policy], now: i64) -> Option<i64> {
    if !schedule_closed(conditions, now) {
        return None;
    }
    let spans = readable_spans(conditions)?;
    let minute_start = now.div_euclid(60) * 60;
    let day_start = now.div_euclid(86_400) * 86_400;
    let mut best: Option<i64> = None;
    for day in 0..=1_i64 {
        for (start, _) in &spans {
            let t = day_start + day * 86_400 + i64::from(*start) * 60;
            if t > minute_start && best.map_or(true, |b| t < b) {
                best = Some(t);
            }
        }
    }
    best
}
