use serde::{Deserialize, Serialize};
use thiserror::Error;
pub mod iff;
#[cfg(target_arch = "wasm32")]
mod wasm;
/// Maximale Groesse eines einzelnen Blocks (16 MiB).
pub const MAX_BLOCK_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FormatError {
    #[error("Datei ist zu kurz (erwartet mindestens {expected} Bytes, erhalten {actual})")]
    Truncated { expected: usize, actual: usize },
    #[error("Ungueltige Signatur: {0}")]
    InvalidSignature(String),
    #[error("Wert ausserhalb des zulaessigen Bereichs: {0}")]
    LimitExceeded(String),
    #[error("Ungueltiger Verweis/Offset: {0}")]
    InvalidOffset(String),
    #[error("Unbekannte oder beschaedigte Blockstruktur: {0}")]
    MalformedStructure(String),
}

/// Dekodiert eine CP437-Bytefolge (DOS-Deutsch mit Umlauten ae/oe/ue/ss) in UTF-8.
pub fn decode_cp437(bytes: &[u8]) -> String {
    const HIGH_TABLE: [char; 128] = [
        'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ',
        'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú',
        'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡',
        '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟',
        '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘',
        '┌', '█', '▄', '▌', '▐', '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ',
        '∞', 'φ', 'ε', '∩', '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²',
        '■', '\u{a0}',
    ];
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b == 0 {
            break;
        }
        if b < 128 {
            out.push(b as char);
        } else {
            out.push(HIGH_TABLE[(b - 128) as usize]);
        }
    }
    out
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IffLbmInfo {
    pub form_type: String,
    pub width: u16,
    pub height: u16,
    pub planes: u8,
    pub compression: u8,
    pub transparent_color: u16,
    pub palette_colors: usize,
    pub palette_rgb: Vec<[u8; 3]>,
    pub has_body: bool,
    pub body_size: usize,
    pub chunks: Vec<String>,
    pub cycles: Vec<ColorCycle>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorCycle {
    pub rate: u16,
    pub flags: u16,
    pub low: u8,
    pub high: u8,
}

pub fn inspect(data: &[u8], text: bool) -> Result<(String, Vec<u8>), FormatError> {
    if data.len() > MAX_BLOCK_BYTES {
        return Err(FormatError::LimitExceeded("16 MiB".into()));
    }
    if text {
        return Ok((
            serde_json::json!({"text":decode_cp437(data)}).to_string(),
            vec![],
        ));
    }
    let image = iff::decode_iff_lbm(data, Default::default())?;
    Ok((serde_json::json!(image.info).to_string(), image.rgba))
}
