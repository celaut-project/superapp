//! The funding sum, the funded life, the interruption class and the closed schedule
//! against the known answers of the nodo code (`tests/vectors/generate.py`).

use celaut_balancer::descriptors::{ON_CLOSE, PRICE_BOUND, SCHEDULE};
use celaut_balancer::{
    balance_for_periods, funded_life_seconds, funding_sum_mu, interruption_class, next_open,
    schedule_closed, Interruption, PriceBound,
};
use celaut_proto::celaut::{Amount, Descriptor, EstimatedCost, Policy};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors/funding.json")).expect("funding.json")
}

fn mu(v: &Value) -> Option<u128> {
    v.as_str().map(|s| s.parse().expect("an amount"))
}

/// nodo `terms.make`: a term with the formal of its descriptor (`terms.find` reads only it).
fn term(formal: &str, value: &[u8]) -> Policy {
    Policy {
        descriptor: Some(Descriptor {
            formal: celaut_balancer::formal_stub::from_text(formal.as_bytes()),
            ..Default::default()
        }),
        value: value.to_vec(),
    }
}

/// Python `Fraction(v).limit_denominator(max_den)` for a finite `v >= 0`.
fn limit_denominator(v: f64, max_den: u128) -> (u128, u128) {
    let bits = v.to_bits();
    let (exp, frac) = (((bits >> 52) & 0x7ff) as i32, bits & ((1 << 52) - 1));
    let (mut n, shift) = if exp == 0 {
        (frac as u128, 1074)
    } else {
        ((frac | (1 << 52)) as u128, 1075 - exp)
    };
    assert!(
        (0..=126).contains(&shift),
        "{v} is out of the range of this helper"
    );
    let mut d = 1u128 << shift;
    let g = gcd(n, d);
    (n, d) = (n / g, d / g);
    if d <= max_den {
        return (n, d);
    }
    let (den, (mut p0, mut q0, mut p1, mut q1)) = (d, (0u128, 1u128, 1u128, 0u128));
    loop {
        let a = n / d;
        let q2 = q0 + a * q1;
        if q2 > max_den {
            break;
        }
        (p0, q0, p1, q1) = (p1, q1, p0 + a * p1, q2);
        (n, d) = (d, n - a * d);
    }
    let k = (max_den - q0) / q1;
    if 2 * d * (q0 + k * q1) <= den {
        (p1, q1)
    } else {
        (p0 + k * p1, q0 + k * q1)
    }
}

fn gcd(a: u128, b: u128) -> u128 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// nodo `terms.price_bound`: `num/den` of `v` (`den` at most 1_000_000) and the period.
fn price_bound(v: f64, period: i64) -> Policy {
    let (num, den) = limit_denominator(v.max(0.0), 1_000_000);
    let text = format!("den={den}\nnum={num}\nperiod={}", period.max(0));
    term(PRICE_BOUND, text.as_bytes())
}

/// nodo `terms.schedule`: the condition for `spans`, or `None` with no span.
fn schedule(spans: &[(i64, i64)]) -> Option<Policy> {
    let mut spans = spans.to_vec();
    spans.sort();
    let text: Vec<String> = spans.iter().map(|(a, b)| format!("{a}-{b}")).collect();
    (!text.is_empty()).then(|| term(SCHEDULE, text.join(",").as_bytes()))
}

/// The name of an old `OnClose` number (0 refuse, 1 stop, 2 hibernate); nodo
/// `on_close.to_value` gives the default for any other name.
fn on_close_name(n: i64) -> &'static str {
    match n {
        1 => "stop",
        2 => "hibernate",
        _ => "refuse",
    }
}

/// The quote of a vector in the terms of nodo c2a61f6f (`terms.node_terms`): the promise
/// `price-bound` when `bounded`, the condition `on-close`, and a `schedule` whose
/// `terms.next_close` after `now` is `closes_at` rounded up to its minute. A `closes_at`
/// of 0 is no schedule. A close more than a day away (old vectors) is the latest that a
/// schedule gives: `next_close` of a span open at `now` is less than a day away.
fn quote_at(f: &Value, now: Option<i64>) -> EstimatedCost {
    let amount = |n: &str| Some(Amount { n: n.to_string() });
    let init = f["init"].as_str().unwrap();
    let mut promises = Vec::new();
    if f["bounded"].as_bool().unwrap() {
        promises.push(price_bound(
            f["v"].as_f64().unwrap(),
            f["T"].as_i64().unwrap(),
        ));
    }
    let mut conditions = vec![term(
        ON_CLOSE,
        on_close_name(f["on_close"].as_i64().unwrap()).as_bytes(),
    )];
    let closes_at = f["closes_at"].as_i64().unwrap();
    if let (Some(now), true) = (now, closes_at > 0) {
        let close = closes_at.min(now + 86_400 - 60);
        let minute = |t: i64| (t.rem_euclid(86_400) + 59) / 60 % 1440;
        conditions.extend(schedule(&[(now.rem_euclid(86_400) / 60, minute(close))]));
    }
    EstimatedCost {
        cost: amount(f["cost"].as_str().unwrap()),
        init_maintenance_cost: amount(init),
        max_maintenance_cost: amount(&(init.parse::<u128>().unwrap() * 2).to_string()),
        maintenance_seconds_loop: u32::try_from(f["loop"].as_i64().unwrap()).unwrap(),
        conditions,
        promises,
        ..Default::default()
    }
}

fn quote(f: &Value) -> EstimatedCost {
    quote_at(f, None)
}

/// Exact below 2^53 MU; above, within a relative 1e-12 (the port sums in floating point).
fn same_mu(ours: u128, nodo: u128) -> bool {
    if nodo < (1 << 53) {
        return ours == nodo;
    }
    (ours as f64 - nodo as f64).abs() <= nodo as f64 * 1e-12
}

#[test]
fn the_funding_sum_equals_nodo() {
    let v = vectors();
    let cases = v["funding"].as_array().unwrap();
    assert!(cases.len() >= 10);
    for c in cases {
        let (init, vol) = (u128::from(c["init"].as_u64().unwrap()), c["v"].as_f64().unwrap());
        let (t, lp, n) = (c["T"].as_i64().unwrap(), c["loop"].as_i64().unwrap(), c["n"].as_u64().unwrap());
        let ours = balance_for_periods(init, f64::from(vol as f32), t, lp, n);
        match mu(&c["sum"]) {
            None => assert_eq!(ours, None, "{c}"),
            Some(nodo) => assert!(same_mu(ours.unwrap(), nodo), "{c}: {ours:?}"),
        }
        let unbounded = funding_sum_mu(init, lp, None, n).unwrap();
        assert_eq!(Some(unbounded), mu(&c["unbounded"]), "{c}");
    }
}

#[test]
fn a_value_that_is_not_finite_or_below_zero_counts_as_zero() {
    for bad in [f64::NAN, f64::INFINITY, -0.5] {
        assert_eq!(balance_for_periods(1000, bad, 3600, 60, 10), Some(10_000));
    }
    // A negative period is one period for the whole life: k = 1 for every tick.
    assert_eq!(balance_for_periods(1000, 0.1, -5, 60, 10), Some(11_000));
    assert_eq!(PriceBound::strict(0.1, -5).period_seconds, 0);
}

#[test]
fn the_funded_life_equals_nodo() {
    let v = vectors();
    for c in v["life"].as_array().unwrap() {
        let q = quote(&c["quote"]);
        let ours = funded_life_seconds(&q, mu(&c["initial_mu"]));
        assert_eq!(ours, c["life"].as_i64().unwrap(), "{c}");
    }
}

#[test]
fn the_interruption_class_equals_nodo() {
    let v = vectors();
    let cases = v["class"].as_array().unwrap();
    for c in cases {
        let now = c["now"].as_i64().unwrap();
        let q = quote_at(&c["quote"], Some(now));
        let ours = interruption_class(&q, mu(&c["initial_mu"]), now);
        assert_eq!(ours as i64, c["class"].as_i64().unwrap(), "{c}");
    }
    // Every class is in the vectors.
    for class in 0..=4 {
        assert!(cases.iter().any(|c| c["class"].as_i64() == Some(class)));
    }
    assert!(Interruption::StopOutsideLife < Interruption::HibernateInsideLife);
}

/// The conditions of a vector window: no schedule for no window or no span (always open).
fn window(spans: &Value) -> Vec<Policy> {
    let spans: Vec<(i64, i64)> = spans
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| (s[0].as_i64().unwrap(), s[1].as_i64().unwrap()))
                .collect()
        })
        .unwrap_or_default();
    schedule(&spans).into_iter().collect()
}

/// 2026-11-10 00:00:30 UTC: the vectors use 30 s after each minute of that day.
const DAY: i64 = 1_794_268_830;

#[test]
fn the_closed_schedule_equals_nodo() {
    let v = vectors();
    let cases = v["closed"].as_array().unwrap();
    for c in cases {
        let w = window(&c["spans"]);
        let now = DAY + c["minute"].as_i64().unwrap() * 60;
        assert_eq!(
            schedule_closed(&w, now),
            c["closed"].as_bool().unwrap(),
            "{c}"
        );
    }
    assert!(cases.iter().any(|c| c["closed"].as_bool() == Some(true)));
}

#[test]
fn next_open_is_the_next_start_after_a_closed_minute() {
    let w = window(&serde_json::json!([[600, 720], [1320, 60]]));
    // 08:00:30 UTC: closed; opens at 10:00 the same day.
    assert_eq!(next_open(&w, DAY + 8 * 3600), Some(DAY - 30 + 600 * 60));
    // 13:00:30: closed; the span over midnight opens at 22:00.
    assert_eq!(next_open(&w, DAY + 13 * 3600), Some(DAY - 30 + 1320 * 60));
    // 23:00:30 and 10:30:30: open, so no opening to give.
    assert_eq!(next_open(&w, DAY + 23 * 3600), None);
    assert_eq!(next_open(&w, DAY + 10 * 3600 + 1800), None);
    // One span: at 13:00:30 the next opening is 10:00 the next day.
    let w2 = window(&serde_json::json!([[600, 720]]));
    assert_eq!(
        next_open(&w2, DAY + 13 * 3600),
        Some(DAY - 30 + 86_400 + 600 * 60)
    );
    // No schedule, always open, or a span that cannot be read: nothing to say.
    assert_eq!(next_open(&[], DAY), None);
    assert_eq!(next_open(&[term(SCHEDULE, b"")], DAY), None);
    let bad = window(&serde_json::json!([[600, 1440]]));
    assert_eq!(next_open(&bad, DAY), None);
}
