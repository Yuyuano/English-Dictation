//! Microsoft Edge read-aloud `Sec-MS-GEC` v2 token generator.
//!
//! This is a **literal port** of the upstream reference implementation shipped in
//! `scripts/gec_v2_reference.py` (itself a port of rany2/edge-tts PR #492), which
//! the Edge read-aloud WebSocket requires as of Edge 130+. The algorithm is not a
//! standard SHA-256: it uses a modified initial state / round constant / message
//! schedule / padding plus a hand-written CS64 checksum, so neither `sha2` nor
//! any other standard crypto crate can be used here.
//!
//! The fixed vectors are pinned in `docs/tts-online-design.md` §5.1; the unit
//! tests below must stay byte-for-byte identical to the reference script.
//! When Edge bumps `Sec-MS-GEC-Version`, the corresponding constants in
//! `tts/edge.rs` (not this module) need to be refreshed, and this file must be
//! re-synced with the upstream reference.

const WIN_EPOCH: f64 = 11_644_473_600.0;
const S_TO_NS: f64 = 1e9;
/// Public token embedded in the Edge read-aloud web extension.
pub const TRUSTED_CLIENT_TOKEN: &str = "6A5AA1D4EAFF4E9FB37E23D68491D6F4";

const SHA256_INITIAL: [u32; 8] = [
    0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A, 0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19,
];
const SHA256_STATE: [u32; 8] = [
    0xFD9FBEA2, 0x91243CE7, 0xBE499094, 0xCD2E1E0A, 0x6C006F49, 0x04BD35AB, 0xFEB0A7E4, 0x03EFFBD2,
];
const SHA256_SCHEDULE: [u32; 14] = [
    0xEB24BF9E, 0x1558691F, 0xA0C09EE2, 0x0CFA32BA, 0xA622EE8C, 0xD1DD9491, 0xC0DD25A0, 0xF9E70AB6,
    0xF0C31573, 0x7058CE4E, 0x7188E606, 0x00E5AB33, 0xD258B060, 0x72766564,
];
const SHA256_ROUND_CONSTANTS: [u32; 64] = [
    0x428A2F98, 0x71374491, 0xB5C0FBCF, 0xE9B5DBA5, 0x3956C25B, 0x59F111F1, 0x923F82A4, 0xAB1C5ED5,
    0xD807AA98, 0x12835B01, 0x243185BE, 0x550C7DC3, 0x72BE5D74, 0x80DEB1FE, 0x9BDC06A7, 0xC19BF174,
    0xE49B69C1, 0xEFBE4786, 0x0FC19DC6, 0x240CA1CC, 0x2DE92C6F, 0x4A7484AA, 0x5CB0A9DC, 0x76F988DA,
    0x983E5152, 0xA831C66D, 0xB00327C8, 0xBF597FC7, 0xC6E00BF3, 0xD5A79147, 0x06CA6351, 0x14292967,
    0x27B70A85, 0x2E1B2138, 0x4D2C6DFC, 0x53380D13, 0x650A7354, 0x766A0ABB, 0x81C2C92E, 0x92722C85,
    0xA2BFE8A1, 0xA81A664B, 0xC24B8B70, 0xC76C51A3, 0xD192E819, 0xD6990624, 0xF40E3585, 0x106AA070,
    0x19A4C116, 0x1E376C08, 0x2748774C, 0x34B0BCB5, 0x391C0CB3, 0x4ED8AA4A, 0x5B9CCA4F, 0x682E6FF3,
    0x748F82EE, 0x78A5636F, 0x84C87814, 0x8CC70208, 0x90BEFFFA, 0xA4506CEB, 0xBEF9A3F7, 0xC67178F2,
];
const SHA256_ADJUSTMENT: u32 = 0xC9DC06A7;
const SHA256_SIGMA0_ADJUSTMENT: u32 = 0x059C0B80;
const SHA256_SIGMA1_ADJUSTMENT: u32 = 0x000B92C0;

const CS64_COEFFICIENTS: [(u32, u32); 14] = [
    (0xE82E91B1, 0xB32700D0),
    (0x44DE24C6, 0x88DFF51D),
    (0x3BEB65BC, 0x29514038),
    (0xC89C5933, 0xB328CBDF),
    (0x8D1EC211, 0xD405B4D5),
    (0x314EF5D5, 0x26E55F3C),
    (0xE92491B1, 0x607801C6),
    (0xF0A5B9D5, 0x82B2C1FB),
    (0x06064CF3, 0xFA51A3DA),
    (0xDA79FA60, 0x207CC464),
    (0xBED20560, 0x3C3C74F3),
    (0x89F9C9F8, 0xD2D14B61),
    (0x35FA38C6, 0xBB04A2C1),
    (0xCB49E3C6, 0xC5626167),
];
const CS64_FACTOR: u32 = 0x8289_3933;
const CS64_ADJUSTMENT0: u32 = 0xF2F9_0B1A;
const CS64_ADJUSTMENT1: u32 = 0x0B1A_0000;

fn round_constant_block() -> [u32; 64] {
    let mut constants = SHA256_ROUND_CONSTANTS;
    constants[14] = SHA256_ADJUSTMENT;
    constants
}

fn rol16(value: u32) -> u32 {
    value.rotate_left(16)
}

/// Little-endian u32 words of `data` zero-padded to a multiple of 4 bytes, then
/// padded to an even word count (the CS64 loop consumes pairs).
fn words_le4_even(data: &[u8]) -> Vec<u32> {
    let mut padded = data.to_vec();
    while !padded.len().is_multiple_of(4) {
        padded.push(0);
    }
    let mut words: Vec<u32> = padded
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| u32::from_le_bytes(*chunk))
        .collect();
    if words.len() % 2 == 1 {
        words.push(0);
    }
    words
}

/// `((v >> 7) ^ (v << 25) ^ (v >> 18) ^ (v << 14) ^ (v >> 3))` — note this is
/// *not* the standard SHA-256 `σ0`; the two rotate pairs are explicit.
fn sigma0(value: u32) -> u32 {
    value.rotate_right(7) ^ value.rotate_right(18) ^ (value >> 3)
}

/// `((v >> 17) ^ (v << 15) ^ (v >> 19) ^ (v << 13) ^ (v >> 10))`.
fn sigma1(value: u32) -> u32 {
    value.rotate_right(17) ^ value.rotate_right(19) ^ (value >> 10)
}

fn big_sigma0(value: u32) -> u32 {
    value.rotate_right(2) ^ value.rotate_right(13) ^ value.rotate_right(22)
}

fn big_sigma1(value: u32) -> u32 {
    value.rotate_right(6) ^ value.rotate_right(11) ^ value.rotate_right(25)
}

fn choose(x: u32, y: u32, z: u32) -> u32 {
    z ^ (x & (y ^ z))
}

fn majority(x: u32, y: u32, z: u32) -> u32 {
    (x & y) | (z & (x | y))
}

/// One compression round on a mutable state array, keeping the SHA-256 variable
/// rotation separate (the caller rotates roles after each round).
fn compression_round(state: &mut [u32; 8], constant: u32, word: u32) {
    let t1 = state[7]
        .wrapping_add(big_sigma1(state[4]))
        .wrapping_add(choose(state[4], state[5], state[6]))
        .wrapping_add(constant)
        .wrapping_add(word);
    let t2 = big_sigma0(state[0]).wrapping_add(majority(state[0], state[1], state[2]));
    state[3] = state[3].wrapping_add(t1);
    state[7] = t1.wrapping_add(t2);
}

/// Standard SHA-256 role rotation: `(a, b, c, d, e, f, g, h) -> (h, a, b, c, d, e, f, g)`.
fn rotate_roles(state: &mut [u32; 8]) {
    state.rotate_right(1);
}

fn expand_schedule(words: &mut Vec<u32>, first_word: usize) {
    for index in first_word..64 {
        let x = words[index - 2];
        let y = words[index - 15];
        let expanded = sigma1(x)
            .wrapping_add(words[index - 7])
            .wrapping_add(sigma0(y))
            .wrapping_add(words[index - 16]);
        words.push(expanded);
    }
}

fn sha256_rounds(state: [u32; 8], words: &[u32], first_round: usize) -> [u32; 8] {
    let block_constants = round_constant_block();
    let constants: &[u32; 64] = if first_round == 14 {
        &block_constants
    } else {
        &SHA256_ROUND_CONSTANTS
    };
    let aligned = std::cmp::min(64, first_round.div_ceil(8) * 8);
    let mut working = state;

    for index in first_round..aligned {
        compression_round(&mut working, constants[index], words[index]);
        rotate_roles(&mut working);
    }
    for index in (aligned..64).step_by(8) {
        for offset in 0..8 {
            compression_round(
                &mut working,
                constants[index + offset],
                words[index + offset],
            );
            rotate_roles(&mut working);
        }
    }
    working
}

/// Modified initial state: the first seven bytes of the token message seed the
/// precomputed first block; the remaining bytes are processed by
/// [`sha256_digest`].
fn sha256_init(seed: &[u8]) -> [u32; 8] {
    debug_assert!(seed.len() >= 7);
    let mut words: Vec<u32> = vec![0; 14];
    words.push(u32::from_be_bytes([0, seed[0], seed[1], seed[2]]));
    words.push(u32::from_be_bytes([seed[3], seed[4], seed[5], seed[6]]));
    for index in 16..30 {
        let mut value = SHA256_SCHEDULE[index - 16];
        if index >= 16 {
            let derived = sigma1(words[index - 2]);
            value = value.wrapping_add(if index == 16 {
                derived ^ SHA256_SIGMA1_ADJUSTMENT
            } else {
                derived
            });
        }
        if index >= 21 {
            value = value.wrapping_add(words[index - 7]);
        }
        if index >= 29 {
            let derived = sigma0(words[index - 15]);
            value = value.wrapping_add(if index == 29 {
                derived ^ SHA256_SIGMA0_ADJUSTMENT
            } else {
                derived
            });
        }
        words.push(value);
    }
    words.push(
        sigma1(words[28])
            .wrapping_add(words[23])
            .wrapping_add(sigma0(words[15]))
            .wrapping_add(words[14])
            .wrapping_add(SHA256_ADJUSTMENT)
            .wrapping_sub(SHA256_ROUND_CONSTANTS[14]),
    );
    expand_schedule(&mut words, 31);
    let working = sha256_rounds(SHA256_STATE, &words, 14);
    let mut output = [0u32; 8];
    for index in 0..8 {
        output[index] = SHA256_INITIAL[index].wrapping_add(working[index]);
    }
    output
}

fn be_words_to_state(words: [u32; 8]) -> [u8; 32] {
    let mut output = [0u8; 32];
    for (index, word) in words.iter().enumerate() {
        output[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    output
}

/// The modified SHA-256 (`SHA256'`) used by the v2 token.
fn sha256_digest(data: &[u8]) -> Option<[u8; 32]> {
    if data.len() < 7 {
        return None;
    }
    let length = 57 + data.len();
    let mut padded = Vec::with_capacity(data.len() + 64);
    padded.extend_from_slice(&data[7..]);
    padded.push(0x80);
    let zeros = (55usize.wrapping_sub(length)) % 64;
    padded.extend(std::iter::repeat_n(0u8, zeros));
    padded.extend_from_slice(&((length as u64).wrapping_mul(8)).to_be_bytes());
    debug_assert_eq!(padded.len() % 64, 0);

    let mut state = sha256_init(&data[..7]);
    for block in padded.as_chunks::<64>().0 {
        let mut words = Vec::with_capacity(64);
        for chunk in block.as_chunks::<4>().0 {
            words.push(u32::from_be_bytes(*chunk));
        }
        expand_schedule(&mut words, 16);
        let working = sha256_rounds(state, &words, 0);
        for index in 0..8 {
            state[index] = state[index].wrapping_add(working[index]);
        }
    }
    Some(be_words_to_state(state))
}

/// Hand-written CS64 checksum; returns the two packed little-endian words.
fn cs64_digest(data: &[u8], digest: &[u8; 32]) -> (u32, u32) {
    let mut key_a = u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]);
    let mut key_b = u32::from_le_bytes([digest[4], digest[5], digest[6], digest[7]]);
    key_a |= 1;
    key_b |= 1;
    let factors = [
        key_a.wrapping_mul(CS64_FACTOR),
        key_b.wrapping_mul(CS64_FACTOR),
    ];

    let mut terms: Vec<u32> = Vec::with_capacity(14 + data.len() / 4 + 2);
    let mut offsets: Vec<u32> = Vec::with_capacity(14 + data.len() / 4 + 2);
    for (index, (coefficient, offset)) in CS64_COEFFICIENTS.iter().enumerate() {
        terms.push(coefficient.wrapping_mul(factors[index % 2]));
        offsets.push(*offset);
    }

    let mut payload = Vec::with_capacity(data.len() + 1);
    payload.push(0u8);
    payload.extend_from_slice(data);
    for (index, word) in words_le4_even(&payload).into_iter().enumerate() {
        let (key, odd_factor) = if index % 2 == 0 {
            (key_a, 0xEF05_69FB)
        } else {
            (key_b, 0xC317_13DB)
        };
        let mut term = word.wrapping_mul(key);
        let mut offset = rol16(word).wrapping_mul(odd_factor);
        if index == 0 {
            term = term.wrapping_add(CS64_ADJUSTMENT0.wrapping_mul(factors[0]));
            offset = offset.wrapping_add(CS64_ADJUSTMENT1);
        }
        terms.push(term);
        offsets.push(offset);
    }

    let mut swap_acc = 0u32;
    let mut swap_last = 0u32;
    let mut state = 0u32;
    let mut acc = 0u32;
    for pair in 0..(terms.len() / 2) {
        let index = pair * 2;
        let x = terms[index];
        let y = terms[index + 1];

        let mut t = rol16(offsets[index].wrapping_add(x));
        let mut q = t.wrapping_mul(0x76F5_0F34);
        swap_acc = swap_acc.wrapping_add(rol16(q).wrapping_mul(0xC3EF_EA97).wrapping_add(q));
        t = rol16(offsets[index + 1].wrapping_add(y));
        q = t.wrapping_mul(0x1881_CE3C);
        swap_last = rol16(q).wrapping_mul(0x35BD_1EC9).wrapping_add(q);
        swap_acc = swap_acc.wrapping_add(swap_last);

        state = state.wrapping_mul(key_a).wrapping_add(x);
        state = rol16(state).wrapping_mul(0xCF98_B111);
        state = rol16(state).wrapping_mul(0x8708_5B9F);
        state = rol16(state).wrapping_mul(0x12CE_B96D);
        state = rol16(state).wrapping_mul(0x257E_1D83);
        acc = acc.wrapping_add(state);

        t = state.wrapping_mul(key_b).wrapping_add(y);
        t = rol16(t).wrapping_mul(0xA274_16F5);
        t = rol16(t).wrapping_mul(0xD383_96FF);
        state = rol16(rol16(t).wrapping_mul(0x7C93_2B89)).wrapping_mul(0xBFA4_9F69);
        acc = acc.wrapping_add(state);
    }
    (swap_last ^ state, swap_acc ^ acc)
}

fn to_hex_upper(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing into a String cannot fail.
        let _ = write!(output, "{byte:02X}");
    }
    output
}

/// Compute the `Sec-MS-GEC` value for a Unix timestamp (seconds, fractional part
/// allowed) exactly like `scripts/gec_v2_reference.py`.
pub fn generate_sec_ms_gec_v2(unix_timestamp: f64) -> Option<String> {
    if !unix_timestamp.is_finite() {
        return None;
    }
    let mut ticks = unix_timestamp + WIN_EPOCH;
    ticks -= ticks % 300.0;
    ticks *= S_TO_NS / 100.0;
    let message = format!("{ticks:.0}{TRUSTED_CLIENT_TOKEN}");
    token_for_message(message.as_bytes())
}

/// Token for the *current* wall-clock time (the value actually sent to Edge).
pub fn sec_ms_gec_v2_now() -> Option<String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    generate_sec_ms_gec_v2(now.as_secs_f64())
}

fn token_for_message(message: &[u8]) -> Option<String> {
    let digest = sha256_digest(message)?;
    let (word_a, word_b) = cs64_digest(message, &digest);
    let mut cs64_bytes = [0u8; 8];
    cs64_bytes[0..4].copy_from_slice(&word_a.to_le_bytes());
    cs64_bytes[4..8].copy_from_slice(&word_b.to_le_bytes());
    Some(format!(
        "{}-{}",
        to_hex_upper(&cs64_bytes),
        to_hex_upper(&digest)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed vectors pinned in `docs/tts-online-design.md` §5.1. These MUST stay
    /// character-for-character identical to `scripts/gec_v2_reference.py`.
    #[test]
    fn matches_reference_vectors() {
        let cases: [(f64, &str); 5] = [
            (
                1_735_689_600.0,
                "54404AFE67C9B44A-E72E51D8B4F5F75E9A96B7E20D7877227455BC310433BD30C817CD54A1D9313E",
            ),
            (
                1_767_225_600.123,
                "723A6EBC411B23BB-214991EA6B1E401F3D777A699DDDEE75E29740EA7A5DCD1007366FA1090DD267",
            ),
            (
                1_765_450_800.999,
                "A6A6721CAC55AB6C-28CDA47CF5A5C6EC3589C739665E1AADDDFE36EBE6669CFAE74CAD9C9D1A6093",
            ),
            (
                1_700_000_000.5,
                "2CD23A2CA0B2595A-F3C846C370E05F9CC83ACC5F995C5F5D87A4D0F14CE8936A0F902E64099E38A2",
            ),
            (
                1_750_000_000.0,
                "B029A7426816F097-4579D112DC47FC3BF432B499C0A282F427C659474AF9BF5FA33CE2C003F9E9C2",
            ),
        ];
        for (unix, expected) in cases {
            let token = generate_sec_ms_gec_v2(unix).expect("token");
            assert_eq!(token, expected, "unix={unix}");
            assert_eq!(token.len(), 16 + 1 + 64, "cs64-sha256 layout");
        }
    }

    #[test]
    fn now_token_has_expected_shape() {
        let token = sec_ms_gec_v2_now().expect("token");
        let (cs64, digest) = token.split_once('-').expect("separator");
        assert_eq!(cs64.len(), 16);
        assert_eq!(digest.len(), 64);
        assert!(cs64
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));
        assert!(digest
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));
        // Within a 5-minute window the token is stable (the timestamp is bucketed).
        let again = sec_ms_gec_v2_now().expect("token");
        assert_eq!(token, again, "tokens are bucketed to 300 s");
    }

    #[test]
    fn invalid_timestamps_are_rejected() {
        assert!(generate_sec_ms_gec_v2(f64::NAN).is_none());
        assert!(generate_sec_ms_gec_v2(f64::INFINITY).is_none());
    }

    #[test]
    fn rol16_and_word_padding_match_reference_semantics() {
        assert_eq!(rol16(0x1234_5678), 0x5678_1234);
        assert_eq!(words_le4_even(&[]), Vec::<u32>::new());
        assert_eq!(words_le4_even(&[1, 2, 3]), vec![0x0003_0201, 0]);
        assert_eq!(words_le4_even(&[1, 2, 3, 4]), vec![0x0403_0201, 0]);
        assert_eq!(
            words_le4_even(&[0x11, 0x22, 0x33, 0x44, 0x55]),
            vec![0x4433_2211, 0x55]
        );
        assert_eq!(
            words_le4_even(&[0, 0, 0, 0, 0, 0, 0, 0]),
            vec![0, 0],
            "even word counts are already balanced"
        );
    }

    #[test]
    fn message_format_uses_integer_ticks() {
        // The formatted message is `ticks` (10^7 units, no fraction) followed by
        // the trusted client token, i.e. 18 digits + 32 chars for modern dates.
        let mut ticks = 1_735_689_600.0 + WIN_EPOCH;
        ticks -= ticks % 300.0;
        ticks *= S_TO_NS / 100.0;
        let message = format!("{ticks:.0}{TRUSTED_CLIENT_TOKEN}");
        assert_eq!(message.len(), 18 + 32);
        assert!(message.starts_with("133801632000000000"));
    }
}
