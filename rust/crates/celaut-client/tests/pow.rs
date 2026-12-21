//! Proof of work against the known answers of `client_pow.py`.

mod common;

use celaut_client::pow::{
    challenge_difficulty, local_deadline, pow_digest, solve_pow, solve_pow_until, solve_pow_with_clock,
    verify_solution,
};
use celaut_client::{pow, ClientError};

#[test]
fn digest_and_solution_equal_nodo() {
    let vectors = common::pow_vectors();
    assert_eq!(vectors.len(), 4);
    for v in &vectors {
        assert_eq!(
            pow_digest(&v.challenge, &v.solution),
            v.digest,
            "difficulty {}",
            v.difficulty
        );
        assert_eq!(v.digest.len(), 128); // blake2b-512
        assert!(v.digest.ends_with(&"0".repeat(v.difficulty as usize)));
        assert!(verify_solution(&v.challenge, &v.solution, v.difficulty));
        // The first counter that works: the same one as nodo.
        assert_eq!(solve_pow(&v.challenge, v.difficulty).unwrap(), v.solution);
        assert_eq!(challenge_difficulty(&v.challenge), Some(v.difficulty));
    }
}

#[test]
fn wrong_solution_is_not_verified() {
    let v = &common::pow_vectors()[2];
    let other = (v.solution.parse::<u64>().unwrap() + 1).to_string();
    assert!(!verify_solution(&v.challenge, &other, v.difficulty));
    assert!(!verify_solution(&v.challenge, "", v.difficulty));
    // A harder rule is not met by the solution of an easier one, in general.
    assert!(verify_solution(&v.challenge, "", 0));
}

#[test]
fn difficulty_zero_and_limit() {
    assert_eq!(solve_pow("any", 0).unwrap(), "");
    assert!(matches!(
        solve_pow("any", pow::MAX_DIFFICULTY + 1),
        Err(ClientError::PowTooHard(7))
    ));
    assert!(matches!(
        solve_pow("any", 64),
        Err(ClientError::PowTooHard(64))
    ));
}

#[test]
fn challenge_difficulty_reads_the_third_of_five_fields() {
    assert_eq!(challenge_difficulty("a:b:3:4:c"), Some(3));
    assert_eq!(challenge_difficulty("a:b:x:4:c"), None);
    assert_eq!(challenge_difficulty("a:b:3:4"), None);
    // The challenge of the old form, with four fields, is not one of this node.
    assert_eq!(challenge_difficulty("a:b:3:c"), None);
    assert_eq!(challenge_difficulty("a:b:3:4:c:d"), None);
    assert_eq!(challenge_difficulty("a:b:-3:4:c"), None);
    assert_eq!(challenge_difficulty(""), None);
}

#[test]
fn the_challenge_of_nodo_binds_to_the_seed_and_the_expiry() {
    // `make_challenge` of nodo: `client_seed:nonce:difficulty:expires_at:mac`.
    for v in &common::pow_vectors() {
        let fields: Vec<&str> = v.challenge.split(':').collect();
        assert_eq!(fields.len(), 5);
        assert_eq!(fields[0], v.client_seed);
        assert_eq!(fields[2], v.difficulty.to_string());
        assert_eq!(fields[3], v.expires_at.to_string());
        assert_eq!(fields[4].len(), 64); // HMAC-SHA256
    }
}

#[test]
fn local_deadline_follows_nodo() {
    // No time: no deadline.
    assert_eq!(local_deadline(0, 0, 1000.0), None);
    assert_eq!(local_deadline(0, 50, 1000.0), None);
    // `issued_at` is zero: `expires_at` is compared with the local clock.
    assert_eq!(local_deadline(5000, 0, 1000.0), Some(5000.0));
    // Else the length of the challenge counts from the local receive time.
    assert_eq!(local_deadline(5600, 5000, 1000.0), Some(1600.0));
    // A node clock that is far from ours does not matter.
    assert_eq!(local_deadline(1_000_600, 1_000_000, 1000.0), Some(1600.0));
    // `expires_at` before `issued_at` gives a challenge that is over now.
    assert_eq!(local_deadline(4000, 5000, 1000.0), Some(1000.0));
}

#[test]
fn work_stops_when_the_time_is_over() {
    let v = &common::pow_vectors()[2];
    let past = Some(pow::now_unix() - 10.0);
    assert!(matches!(
        solve_pow_until(&v.challenge, v.difficulty, past),
        Err(ClientError::PowExpired)
    ));
    // A time in the future, or no time, gives the same solution as `solve_pow`.
    let future = Some(pow::now_unix() + 3600.0);
    assert_eq!(solve_pow_until(&v.challenge, v.difficulty, future).unwrap(), v.solution);
    assert_eq!(solve_pow_until(&v.challenge, v.difficulty, None).unwrap(), v.solution);
    // Difficulty 0 needs no work, and the limit of work still holds.
    assert_eq!(solve_pow_until("any", 0, past).unwrap(), "");
    assert!(matches!(
        solve_pow_until("any", pow::MAX_DIFFICULTY + 1, None),
        Err(ClientError::PowTooHard(7))
    ));
}

#[test]
fn a_solution_found_after_the_time_is_not_returned() {
    // The solution of this vector is "9", below 1024, so no check runs inside the loop. The
    // clock passes the deadline after the first check (before the work). Only the check after
    // the solution can then give PowExpired.
    let v = &common::pow_vectors()[0];
    assert!(v.solution.parse::<u64>().unwrap() < 1024);
    let mut calls = 0;
    let clock = || {
        calls += 1;
        if calls == 1 { 100.0 } else { 200.0 }
    };
    let r = solve_pow_with_clock(&v.challenge, v.difficulty, Some(150.0), clock);
    assert!(matches!(r, Err(ClientError::PowExpired)));
    let r = solve_pow_with_clock(&v.challenge, v.difficulty, Some(150.0), || 100.0);
    assert_eq!(r.unwrap(), v.solution);
}
