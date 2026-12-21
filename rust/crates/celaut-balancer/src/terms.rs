//! The terms of an offer and of a `Peer` that the balancer reads: the port of the read side
//! of `nodo:src/utils/terms.py` (price-bound, schedule, on-close) and of
//! `nodo:src/utils/on_close.py`. A term is a `Policy`, known only by its formal.

use std::collections::BTreeMap;

use celaut_proto::celaut::{EstimatedCost, Policy};

use crate::descriptors::{ON_CLOSE, PRICE_BOUND, SCHEDULE};

/// `terms.find`: the last entry of `policies` with `formal`.
fn find<'a>(policies: &'a [Policy], formal: &str) -> Option<&'a Policy> {
    policies.iter().rev().find(|p| {
        p.descriptor
            .as_ref()
            .is_some_and(|d| crate::flat::authoring(&d.formal).is_some_and(|f| f == formal.as_bytes()))
    })
}

/// `node_identity.parse_component_formal`: `key=value` lines, split on the first `=`. The
/// text is stripped first; a line with no `=`, an empty key or a repeated key is an error.
fn parse_component_formal(value: &[u8]) -> Option<BTreeMap<String, String>> {
    let text = std::str::from_utf8(value).ok()?.trim();
    let mut pairs = BTreeMap::new();
    if text.is_empty() {
        return Some(pairs);
    }
    for line in text.split('\n') {
        let (key, value) = line.split_once('=')?;
        if key.is_empty() || pairs.insert(key.to_string(), value.to_string()).is_some() {
            return None;
        }
    }
    Some(pairs)
}

/// A number of a promise or condition: the ASCII digits 0 to 9 with no leading zero (rule 5.2,
/// nodo `terms.integer` and `integer_text.integer_of`). Python `int` also takes a sign, spaces,
/// `_` and non-ASCII digits; all of them are refused here, and so is `007`.
fn ascii_int(text: &str) -> Option<i128> {
    crate::integer_text::integer_of(text).and_then(|n| i128::try_from(n).ok())
}

/// `terms.read_price_bound`: `(volatility, period_seconds)` of the promise `price-bound`, or
/// `None` with no promise. A value that is not valid is a bound of 0 in one period.
pub fn read_price_bound(promises: &[Policy]) -> Option<(f64, i64)> {
    let policy = find(promises, PRICE_BOUND)?;
    let pairs = parse_component_formal(&policy.value).unwrap_or_default();
    let read = |k: &str| pairs.get(k).and_then(|v| ascii_int(v));
    let (Some(num), Some(den), Some(period)) = (read("num"), read("den"), read("period")) else {
        return Some((0.0, 0));
    };
    if num < 0 || den < 1 || period < 0 {
        return Some((0.0, 0));
    }
    Some((
        num as f64 / den as f64,
        i64::try_from(period).unwrap_or(i64::MAX),
    ))
}

/// `terms.read_schedule`: the spans of the condition `schedule`, in minutes after 00:00
/// UTC; empty with no condition or a value that is not valid.
pub fn read_schedule(conditions: &[Policy]) -> Vec<(i32, i32)> {
    let Some(policy) = find(conditions, SCHEDULE) else {
        return Vec::new();
    };
    let Ok(text) = std::str::from_utf8(&policy.value) else {
        return Vec::new();
    };
    let mut spans = Vec::new();
    for part in text.split(',') {
        let mut edges = part.split('-');
        let (Some(a), Some(b), None) = (edges.next(), edges.next(), edges.next()) else {
            return Vec::new();
        };
        let (Some(a), Some(b)) = (ascii_int(a), ascii_int(b)) else {
            return Vec::new();
        };
        if !((0..=1439).contains(&a) && (0..=1439).contains(&b)) {
            return Vec::new();
        }
        spans.push((a as i32, b as i32));
    }
    spans
}

/// `descriptor_file.formal_value`: the value of the one line `key=` of a formal.
fn formal_value(formal: &'static str, key: &str) -> Option<&'static str> {
    let prefix = format!("{key}=");
    let mut values = formal
        .split('\n')
        .filter_map(|l| l.strip_prefix(prefix.as_str()));
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

/// `on_close.to_name`: the name of a value of the condition `on-close`; a value that the
/// formal does not give is the default.
fn on_close_name(value: &[u8]) -> &'static str {
    let default = formal_value(ON_CLOSE, "default").unwrap_or("refuse");
    let names = formal_value(ON_CLOSE, "values").unwrap_or("");
    std::str::from_utf8(value)
        .ok()
        .and_then(|text| names.split(',').find(|n| *n == text))
        .unwrap_or(default)
}

/// `terms.read_on_close`: the name of the condition `on-close`, or `None` with no condition.
pub fn read_on_close(conditions: &[Policy]) -> Option<&'static str> {
    find(conditions, ON_CLOSE).map(|p| on_close_name(&p.value))
}

fn in_span(minute: i64, (start, end): (i32, i32)) -> bool {
    let (start, end) = (i64::from(start), i64::from(end));
    if start <= end {
        start <= minute && minute < end
    } else {
        minute >= start || minute < end
    }
}

/// `terms.is_open_at`: whether a node with `spans` takes new work at `unix_time`.
pub fn is_open_at(spans: &[(i32, i32)], unix_time: i64) -> bool {
    if spans.is_empty() {
        return true;
    }
    let minute = unix_time.div_euclid(60).rem_euclid(1440);
    spans.iter().any(|s| in_span(minute, *s))
}

/// `terms.next_close`: the unix time of the next close of `spans` after `now`, or 0.
pub fn next_close(spans: &[(i32, i32)], now: i64) -> i64 {
    if spans.is_empty() {
        return 0;
    }
    let day = now.div_euclid(86_400) * 86_400;
    let edges: std::collections::BTreeSet<i64> = (0..3)
        .flat_map(|offset| {
            spans
                .iter()
                .map(move |(_, end)| day + offset * 86_400 + i64::from(*end) * 60)
        })
        .collect();
    edges
        .into_iter()
        .find(|edge| *edge > now && !is_open_at(spans, *edge))
        .unwrap_or(0)
}

/// `terms.closing_of`: `(on_close, closes_at)` of an offer: the name of `on-close` (its
/// default with no condition), and the next close of its `schedule` (0: none soon).
pub fn closing_of(quote: &EstimatedCost, now: i64) -> (&'static str, i64) {
    let name = read_on_close(&quote.conditions)
        .unwrap_or_else(|| formal_value(ON_CLOSE, "default").unwrap_or("refuse"));
    (name, next_close(&read_schedule(&quote.conditions), now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use celaut_proto::celaut::Descriptor;

    fn term(formal: &str, value: &str) -> Policy {
        Policy {
            descriptor: Some(Descriptor {
                formal: crate::flat::from_authoring(formal.as_bytes()),
                ..Default::default()
            }),
            value: value.as_bytes().to_vec(),
        }
    }

    #[test]
    fn a_number_of_a_term_is_ascii_digits_only() {
        assert_eq!(read_price_bound(&[term(PRICE_BOUND, "num=1\nden=4\nperiod=60")]), Some((0.25, 60)));
        assert_eq!(read_schedule(&[term(SCHEDULE, "60-120")]), vec![(60, 120)]);
        // Arabic-Indic one and two (U+0661 U+0662): Python int reads 12; the rule does not.
        for bad in ["\u{661}\u{662}", "1_2", "+12", "-12", " 12", "12 ", "", "012", "00", "007"] {
            assert_eq!(ascii_int(bad), None, "{bad:?}");
            let bound = format!("num={bad}\nden=4\nperiod=60");
            assert_eq!(read_price_bound(&[term(PRICE_BOUND, &bound)]), Some((0.0, 0)), "{bad:?}");
            assert_eq!(read_schedule(&[term(SCHEDULE, &format!("{bad}-120"))]), vec![], "{bad:?}");
        }
    }
}
