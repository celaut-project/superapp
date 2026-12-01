//! `celaut.Hash`: a hash with the algorithm in its `type`.
//!
//! The `type` of a hash is the digest of an empty input with that algorithm and output length,
//! and the `value` has the same length (`celaut.proto`, message `Hash`). So a reader finds the
//! algorithm by comparing the `type` with the digest of the empty input of each algorithm that
//! it knows. A `type` that it does not know is a hash that it cannot calculate: it can still
//! compare the bytes, and it never invents a value.
//!
//! The text form of a hash, the one that the contract uses in the `detail` of a movement for
//! an id, is `<type hex>:<value hex>`, both in lowercase hexadecimal ([`id`]).

use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use celaut_proto::celaut::Hash;
use sha3::Sha3_256;

/// The hash algorithms that this crate calculates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    /// Blake2b with a 32-byte output. The algorithm that nodo uses for its own hashes.
    Blake2b256,
    /// SHA3-256. The algorithm of the content hash of a service.
    Sha3_256,
    /// SHA-256.
    Sha256,
}

impl Algorithm {
    /// Every algorithm that this crate knows.
    pub const ALL: [Algorithm; 3] = [Algorithm::Blake2b256, Algorithm::Sha3_256, Algorithm::Sha256];

    /// The digest of `data`.
    pub fn digest(self, data: &[u8]) -> Vec<u8> {
        match self {
            Algorithm::Blake2b256 => {
                let mut hasher = Blake2b::<U32>::new();
                hasher.update(data);
                hasher.finalize().to_vec()
            }
            Algorithm::Sha3_256 => {
                // sha3 0.10 has its own `digest` version: its trait is named in full.
                let mut hasher = <Sha3_256 as sha3::Digest>::new();
                sha3::Digest::update(&mut hasher, data);
                sha3::Digest::finalize(hasher).to_vec()
            }
            Algorithm::Sha256 => ring::digest::digest(&ring::digest::SHA256, data)
                .as_ref()
                .to_vec(),
        }
    }

    /// The `type` of a hash of this algorithm: the digest of an empty input.
    pub fn type_bytes(self) -> Vec<u8> {
        self.digest(&[])
    }

    /// The algorithm whose `type` is `type_bytes`, if this crate knows it.
    pub fn from_type(type_bytes: &[u8]) -> Option<Algorithm> {
        Self::ALL
            .into_iter()
            .find(|a| a.type_bytes().as_slice() == type_bytes)
    }
}

/// The hash of `data` with the algorithm that `type_bytes` names. `None` if this crate does
/// not know that algorithm.
pub fn compute(type_bytes: &[u8], data: &[u8]) -> Option<Hash> {
    let algorithm = Algorithm::from_type(type_bytes)?;
    Some(Hash {
        r#type: type_bytes.to_vec(),
        value: algorithm.digest(data),
    })
}

/// The Blake2b-256 hash of `data`.
pub fn blake2b_256(data: &[u8]) -> Hash {
    Hash {
        r#type: Algorithm::Blake2b256.type_bytes(),
        value: Algorithm::Blake2b256.digest(data),
    }
}

/// The Blake2b-256 digest of `data`, in lowercase hex.
pub fn blake2b_256_hex(data: &[u8]) -> String {
    hex::encode(Algorithm::Blake2b256.digest(data))
}

/// Whether `hash` has a `type` and a `value` of the same length. A hash that is not well
/// formed is not a hash.
pub fn is_well_formed(hash: &Hash) -> bool {
    !hash.r#type.is_empty() && hash.r#type.len() == hash.value.len()
}

/// The text form of a hash: `<type hex>:<value hex>`.
pub fn id(hash: &Hash) -> String {
    format!("{}:{}", hex::encode(&hash.r#type), hex::encode(&hash.value))
}

/// The hash that [`id`] wrote. `None` if the text is not `<hex>:<hex>` in lowercase with
/// equal lengths.
pub fn parse_id(text: &str) -> Option<Hash> {
    let (type_hex, value_hex) = text.split_once(':')?;
    let lower = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !lower(type_hex) || !lower(value_hex) {
        return None;
    }
    let hash = Hash {
        r#type: hex::decode(type_hex).ok()?,
        value: hex::decode(value_hex).ok()?,
    };
    is_well_formed(&hash).then_some(hash)
}

/// The lowercase hex of the value of a hash.
pub fn value_hex(hash: &Hash) -> String {
    hex::encode(&hash.value)
}

/// The hash with the algorithm of `like` (its `type`) of `data`. `None` if `like` is not a
/// type that this crate knows.
pub fn compute_like(like: &Hash, data: &[u8]) -> Option<Hash> {
    compute(&like.r#type, data)
}

/// The number of leading zero bits of `bytes`.
pub fn leading_zero_bits(bytes: &[u8]) -> u32 {
    let mut bits = 0;
    for b in bytes {
        if *b == 0 {
            bits += 8;
        } else {
            return bits + b.leading_zeros();
        }
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_types_are_the_digests_of_the_empty_input() {
        // The ids of the descriptors of nodo have this type (blake2b-256).
        assert_eq!(
            hex::encode(Algorithm::Blake2b256.type_bytes()),
            "0e5751c026e543b2e8ab2eb06099daa1d1e5df47778f7787faab45cdf12fe3a8"
        );
        assert_eq!(
            hex::encode(Algorithm::Sha3_256.type_bytes()),
            "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
        );
        assert_eq!(
            hex::encode(Algorithm::Sha256.type_bytes()),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn an_unknown_type_is_not_computed() {
        assert_eq!(compute(&[1, 2, 3], b"x"), None);
        assert_eq!(Algorithm::from_type(&[0; 32]), None);
    }

    #[test]
    fn the_id_goes_back_to_the_hash() {
        let h = blake2b_256(b"abc");
        assert_eq!(parse_id(&id(&h)), Some(h));
        assert_eq!(parse_id("AB:CD"), None);
        assert_eq!(parse_id("ab:cdef"), None);
        assert_eq!(parse_id("ab"), None);
    }

    #[test]
    fn leading_zero_bits_counts_from_the_first_byte() {
        assert_eq!(leading_zero_bits(&[0, 0, 0x10]), 19);
        assert_eq!(leading_zero_bits(&[0x80]), 0);
        assert_eq!(leading_zero_bits(&[0, 0]), 16);
    }
}
