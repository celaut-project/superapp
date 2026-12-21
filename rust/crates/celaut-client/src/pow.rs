//! The proof of work of `GenerateClient` (`nodo:src/gateway/client_pow.py`).
//!
//! The rule: the lowercase hex of `blake2b-512(utf8(challenge) || utf8(solution))`
//! ends with `difficulty` zero characters. The solution is a decimal counter. The
//! node counts from 0 and takes the first one that works (`solve_pow`), and so does
//! this code.
//!
//! The challenge binds to the `client_seed` that the caller sent, and it expires
//! (`PoWRequired.expires_at`). The work stops when the time is over, and the caller asks for
//! a new challenge with the same seed ([`local_deadline`], [`solve_pow_until`]).

use blake2::{Blake2b512, Digest};

use crate::ClientError;

/// The most work that this client does. A difficulty of 6 is about 16 million
/// hashes. The node can ask for 64 (`MAX_DIFFICULTY`), and that never ends.
pub const MAX_DIFFICULTY: u32 = 6;

/// `Blake2b(challenge || solution).hexdigest()` (`pow_digest`).
pub fn pow_digest(challenge: &str, solution: &str) -> String {
    let mut hasher = Blake2b512::new();
    hasher.update(challenge.as_bytes());
    hasher.update(solution.as_bytes());
    hex::encode(hasher.finalize())
}

/// Whether `solution` answers `challenge` at `difficulty` (`verify_solution`).
/// A difficulty of 0 accepts any solution.
pub fn verify_solution(challenge: &str, solution: &str, difficulty: u32) -> bool {
    if difficulty == 0 {
        return true;
    }
    let digest = pow_digest(challenge, solution);
    let zeros = usize::try_from(difficulty).unwrap_or(usize::MAX);
    digest.len() >= zeros && digest.bytes().rev().take(zeros).all(|b| b == b'0')
}

/// The smallest counter that solves `challenge` (`solve_pow`). An empty solution for
/// difficulty 0. Refuses a difficulty above [`MAX_DIFFICULTY`].
///
/// This takes CPU time. Call it from a blocking thread.
pub fn solve_pow(challenge: &str, difficulty: u32) -> Result<String, ClientError> {
    if difficulty == 0 {
        return Ok(String::new());
    }
    if difficulty > MAX_DIFFICULTY {
        return Err(ClientError::PowTooHard(difficulty));
    }
    let mut counter: u64 = 0;
    loop {
        let solution = counter.to_string();
        if verify_solution(challenge, &solution, difficulty) {
            return Ok(solution);
        }
        counter += 1;
    }
}

/// The difficulty in a challenge `client_seed:nonce:difficulty:expires_at:mac`. The node uses
/// this one and not the copy in `PoWRequired.difficulty`. A challenge with another number of
/// fields is not one that this node made: it gives `None`.
pub fn challenge_difficulty(challenge: &str) -> Option<u32> {
    let fields: Vec<&str> = challenge.split(':').collect();
    if fields.len() != 5 {
        return None;
    }
    fields[2].parse().ok()
}

/// The time, by the local clock, when a challenge stops being valid, as unix seconds
/// (`client_pow.local_deadline`). `None` if the node sent no time.
///
/// `expires_at` and `issued_at` are both by the clock of the node, so their difference is how
/// long the challenge lives, and it does not depend on the two clocks. It counts from
/// `received_at`, the local time when the message came. `issued_at` zero means that the node
/// does not send it: then `expires_at` is compared with the local clock as it is. `expires_at`
/// zero means that the node sent no time.
pub fn local_deadline(expires_at: u64, issued_at: u64, received_at: f64) -> Option<f64> {
    if expires_at == 0 {
        return None;
    }
    if issued_at == 0 {
        return Some(expires_at as f64);
    }
    Some(received_at + expires_at.saturating_sub(issued_at) as f64)
}

/// The local clock, as unix seconds.
pub fn now_unix() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// [`solve_pow`] that stops when the local clock passes `deadline` (unix seconds): the node
/// refuses a solution after that. Gives [`ClientError::PowExpired`] then. It looks at the clock
/// before the work, at each 1024 counters, and once more when it has a solution (a late
/// solution is not sent: the node would refuse it, and the caller must ask a new challenge).
///
/// This takes CPU time. Call it from a blocking thread.
pub fn solve_pow_until(
    challenge: &str,
    difficulty: u32,
    deadline: Option<f64>,
) -> Result<String, ClientError> {
    solve_pow_with_clock(challenge, difficulty, deadline, now_unix)
}

/// [`solve_pow_until`] with the clock as an argument, to test the time checks.
pub fn solve_pow_with_clock(
    challenge: &str,
    difficulty: u32,
    deadline: Option<f64>,
    mut now: impl FnMut() -> f64,
) -> Result<String, ClientError> {
    if difficulty == 0 {
        return Ok(String::new());
    }
    if difficulty > MAX_DIFFICULTY {
        return Err(ClientError::PowTooHard(difficulty));
    }
    let mut late = || deadline.is_some_and(|d| now() > d);
    if late() {
        return Err(ClientError::PowExpired);
    }
    let mut counter: u64 = 0;
    loop {
        let solution = counter.to_string();
        if verify_solution(challenge, &solution, difficulty) {
            if late() {
                return Err(ClientError::PowExpired);
            }
            return Ok(solution);
        }
        counter += 1;
        if counter % 1024 == 0 && late() {
            return Err(ClientError::PowExpired);
        }
    }
}
