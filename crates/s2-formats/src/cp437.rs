//! IBM Code Page 437 (DOS German/English) decoder and encoder.

const CP437_HIGH: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ',
    'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ',
    'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕',
    '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦',
    '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐',
    '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', '≡', '±',
    '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{00A0}',
];

/// Decode a CP437 byte slice (stopping at the first NUL byte if `stop_at_nul` is true).
pub fn decode_cp437(bytes: &[u8], stop_at_nul: bool) -> String {
    let slice = if stop_at_nul {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        &bytes[..end]
    } else {
        bytes
    };
    let mut out = String::with_capacity(slice.len());
    for &b in slice {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(CP437_HIGH[(b - 0x80) as usize]);
        }
    }
    out
}

/// Encode a UTF-8 string into fixed-length CP437 bytes padded with NULs.
pub fn encode_cp437_fixed(text: &str, fixed_len: usize) -> Vec<u8> {
    let mut out = vec![0u8; fixed_len];
    let max_chars = fixed_len.saturating_sub(1);
    for (idx, ch) in text.chars().take(max_chars).enumerate() {
        out[idx] = encode_cp437_char(ch);
    }
    out
}

pub fn encode_cp437_char(ch: char) -> u8 {
    if (ch as u32) < 0x80 {
        return ch as u8;
    }
    for (i, &table_ch) in CP437_HIGH.iter().enumerate() {
        if table_ch == ch {
            return (0x80 + i) as u8;
        }
    }
    b'?'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_german_umlauts_in_cp437() {
        let raw = [
            b'H', 0x81, b'g', b'e', b'l', b' ', 0x8E, 0x99, 0x9A, 0xE1, 0x00, b'X',
        ];
        let decoded = decode_cp437(&raw, true);
        assert_eq!(decoded, "Hügel ÄÖÜß");
        let encoded = encode_cp437_fixed(&decoded, 12);
        assert_eq!(&encoded[..11], &raw[..11]);
    }
}
