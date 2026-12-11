//! file-keys.js (CadCraft 0.8 DC.27, as 0.14.0 has it): what a stable object key looks like.
//!
//! In the reference every drawn object can carry `key`: a short token handed out once, never changed by an edit and
//! never given to two objects, so that a file keeps telling "the same object, moved" from "a new object". This tree
//! does not hand keys out when an object is made or a file is opened (the reference's `doc.stableKeys` off): an object
//! has a key only once something needs one, as hiding it in a viewport does ([`crate::vphide`]). Ported here are the
//! two rules that work stands on: which text is a key ([`valid_key`]) and the form of a new one ([`new_key`]).

use std::string::String;

const ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// The longest key.
pub const MAX_KEY: usize = 40;

/// `validKey(k)`: 1 to 40 of `A-Z a-z 0-9 . _ -` (`/^[A-Za-z0-9._-]{1,40}$/`).
pub fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= MAX_KEY && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `newKey()`'s form: "n" and 10 base-36 characters, one for each byte (`ALPHABET[v % 36]`). The reference takes the
/// bytes from the browser's random source; here the caller gives them, so a command stays repeatable from the values
/// its session passes in.
pub fn new_key(bytes: &[u8; 10]) -> String {
    let mut s = String::with_capacity(11);
    s.push('n');
    for v in bytes {
        s.push(char::from(ALPHABET.get(usize::from(*v % 36)).copied().unwrap_or(b'0')));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Expected values: 0.14.0's `file-keys.js` under node (`validKey` on each text; `newKey` with the random source
    /// replaced by these bytes).
    #[test]
    fn what_a_key_looks_like() {
        for (k, want) in [
            ("ok1", true),
            ("n0123456789", true),
            ("A.b_c-9", true),
            ("f0", true),
            ("", false),
            ("bad key!", false),
            ("../x", false),
            ("caf\u{e9}", false),
            ("a\n", false),
        ] {
            assert_eq!(valid_key(k), want, "{k:?}");
        }
        assert!(valid_key(&"a".repeat(40)));
        assert!(!valid_key(&"a".repeat(41)));
        assert_eq!(new_key(&[0, 1, 9, 10, 35, 36, 37, 71, 255, 128]), "n019az01z3k");
        assert!(valid_key(&new_key(&[255; 10])));
    }
}
