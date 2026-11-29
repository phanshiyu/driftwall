//! The access token and the checks that keep other web pages and other users out.

/// Bytes of randomness in a token: 128 bits.
const TOKEN_BYTES: usize = 16;

/// A fresh token: 128 random bits as lowercase hex.
///
/// # Errors
/// The operating system has no randomness to give.
pub fn generate() -> Result<String, getrandom::Error> {
    let mut bytes = [0_u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes)?;
    Ok(hex(&bytes))
}

/// `bytes` as lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0x0f])
        .map(|nibble| char::from_digit(u32::from(nibble), 16).unwrap_or('0'))
        .collect()
}

/// Whether `given` is `expected`, taking the same time wherever they first differ.
pub fn matches(given: &[u8], expected: &[u8]) -> bool {
    let mut diff = u8::from(given.len() != expected.len());
    for (index, byte) in expected.iter().enumerate() {
        diff |= byte ^ given.get(index).copied().unwrap_or(0);
    }
    diff == 0
}

/// Whether a `Host` header names this server by a loopback name and its own port. A page from
/// another origin that rebinds its DNS name to 127.0.0.1 sends its own name here and is refused.
pub fn host_allowed(host: &str, port: u16) -> bool {
    [format!("127.0.0.1:{port}"), format!("localhost:{port}")]
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
}

/// A 64-bit FNV-1a hash of `parts`, each followed by a separator byte.
pub fn fnv(parts: &[&[u8]]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.iter().chain(&[0xff]) {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_32_hex_digits_and_never_repeats() {
        let (a, b) = (generate().unwrap(), generate().unwrap());
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn matches_needs_every_byte_and_the_length() {
        assert!(matches(b"abc", b"abc"));
        assert!(!matches(b"abd", b"abc"));
        assert!(!matches(b"ab", b"abc"));
        assert!(!matches(b"abcd", b"abc"));
        assert!(!matches(b"", b"abc"));
    }

    #[test]
    fn only_loopback_names_with_the_port_are_hosts() {
        assert!(host_allowed("127.0.0.1:80", 80));
        assert!(host_allowed("LocalHost:80", 80));
        assert!(!host_allowed("127.0.0.1:81", 80));
        assert!(!host_allowed("evil.example:80", 80));
        assert!(!host_allowed("127.0.0.1", 80));
    }

    #[test]
    fn hashes_differ_by_content_and_by_split() {
        assert_ne!(fnv(&[b"a"]), fnv(&[b"b"]));
        assert_ne!(fnv(&[b"ab", b"c"]), fnv(&[b"a", b"bc"]));
        assert_eq!(fnv(&[b"a"]), fnv(&[b"a"]));
    }
}
