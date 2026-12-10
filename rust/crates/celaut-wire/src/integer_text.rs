//! The reader of an integer that a peer wrote as text: rule 5.2 of `contract/descriptors/REASON.md`,
//! nodo `src/utils/integer_text.py` (`integer_of`, unsigned).
//!
//! The text is the ASCII digits 0 to 9 and nothing else: no sign, no space, no `_`, no digit of
//! another script. It has no leading zero (`0` is an integer, `00` and `007` are not). Two nodes
//! that read the same text must find the same integer, or the same lack of one.

/// Whether `text` is an integer under the rule.
pub fn is_integer_text(text: &str) -> bool {
    text == "0" || (!text.starts_with('0') && !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
}

/// The integer that `text` writes, or `None` if `text` is not one under the rule, or if it does
/// not fit in 128 bits.
pub fn integer_of(text: &str) -> Option<u128> {
    if is_integer_text(text) {
        text.parse().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_integer_has_ascii_digits_and_no_leading_zero() {
        assert_eq!(integer_of("0"), Some(0));
        assert_eq!(integer_of("10"), Some(10));
        assert_eq!(integer_of("340282366920938463463374607431768211455"), Some(u128::MAX));
        // Arabic-Indic one and two (U+0661 U+0662): Python int reads 12; the rule does not.
        for bad in ["", "00", "007", "01", "+5", "-5", "-0", " 5", "5 ", "1_0", "1.0", "0x1", "\u{661}\u{662}"] {
            assert_eq!(integer_of(bad), None, "{bad:?}");
            assert!(!is_integer_text(bad), "{bad:?}");
        }
        // The text is an integer but it does not fit.
        assert!(is_integer_text("340282366920938463463374607431768211456"));
        assert_eq!(integer_of("340282366920938463463374607431768211456"), None);
    }
}
