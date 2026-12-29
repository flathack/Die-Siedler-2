//! Settlers II sound & music decoders (`SOUND.LST` unsigned 8-bit PCM effects & `SNG_*.DAT` IFF XMIDI).

use crate::FormatError;
use serde::{Deserialize, Serialize};

pub const S2_PCM_SAMPLE_RATE: u32 = 11_025;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcmSample8 {
    pub sample_rate: u32,
    /// Raw unsigned 8-bit mono samples (`0x80` = center silence).
    pub samples: Vec<u8>,
}

impl PcmSample8 {
    pub fn to_f32_samples(&self) -> Vec<f32> {
        self.samples
            .iter()
            .map(|&s| ((s as f32) - 128.0) / 128.0)
            .collect()
    }

    pub fn to_wav_bytes(&self) -> Vec<u8> {
        let data_len = self.samples.len() as u32;
        let riff_len = 36 + data_len;
        let mut wav = Vec::with_capacity(44 + self.samples.len());
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&riff_len.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // Mono
        wav.extend_from_slice(&self.sample_rate.to_le_bytes());
        wav.extend_from_slice(&self.sample_rate.to_le_bytes()); // byte rate
        wav.extend_from_slice(&1u16.to_le_bytes()); // block align
        wav.extend_from_slice(&8u16.to_le_bytes()); // 8-bit unsigned PCM
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.extend_from_slice(&self.samples);
        wav
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiNoteEvent {
    pub start_tick: u32,
    pub duration_ticks: u32,
    pub channel: u8,
    pub note: u8,
    pub velocity: u8,
    pub program: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XmidiTrack {
    pub notes: Vec<MidiNoteEvent>,
    pub total_ticks: u32,
    /// XMIDI defaults to 120 Hz fixed tick rate (8.333 ms per tick).
    pub ticks_per_second: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XmidiSong {
    pub tracks: Vec<XmidiTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SoundEntry {
    Pcm(PcmSample8),
    Xmidi(XmidiSong),
}

/// Parse a `BobType = 1` sound record inside `SOUND.LST`.
pub fn parse_bobtype1_sound(bytes: &[u8]) -> Result<(SoundEntry, usize), FormatError> {
    if bytes.len() < 6 {
        return Err(FormatError::UnexpectedEof {
            offset: 0,
            needed: 6,
            available: bytes.len(),
        });
    }
    let bt = u16::from_le_bytes([bytes[0], bytes[1]]);
    if bt != 1 {
        return Err(FormatError::Malformed(format!(
            "expected bobtype 1 sound, got {bt}"
        )));
    }
    let length = u32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
    if bytes.len() < 6 + length {
        return Err(FormatError::UnexpectedEof {
            offset: 6,
            needed: length,
            available: bytes.len() - 6,
        });
    }
    let payload = &bytes[6..6 + length];
    let entry = if payload.len() >= 12 && (&payload[..4] == b"FORM" || &payload[..4] == b"CAT ") {
        SoundEntry::Xmidi(XmidiSong::parse(payload)?)
    } else if payload.len() >= 12 && &payload[..4] == b"RIFF" {
        // Embedded WAV fallback if ever encountered
        let data_off = payload.len().min(44);
        SoundEntry::Pcm(PcmSample8 {
            sample_rate: S2_PCM_SAMPLE_RATE,
            samples: payload[data_off..].to_vec(),
        })
    } else {
        SoundEntry::Pcm(PcmSample8 {
            sample_rate: S2_PCM_SAMPLE_RATE,
            samples: payload.to_vec(),
        })
    };

    Ok((entry, 6 + length))
}

impl XmidiSong {
    /// Parse an IFF `XMID` / `XDIR` container (`SNG_*.DAT` or `SOUND.LST` item 0).
    pub fn parse(bytes: &[u8]) -> Result<Self, FormatError> {
        if bytes.len() < 12 || (&bytes[..4] != b"FORM" && &bytes[..4] != b"CAT ") {
            return Err(FormatError::InvalidMagic {
                expected: "FORM or CAT ",
                actual: String::from_utf8_lossy(&bytes[..bytes.len().min(4)]).into_owned(),
            });
        }
        let mut tracks = Vec::new();
        collect_xmid_evnt_chunks(bytes, &mut tracks);
        if tracks.is_empty() {
            return Err(FormatError::Malformed(
                "XMIDI container contained no EVNT chunks".to_string(),
            ));
        }
        Ok(Self { tracks })
    }
}

fn collect_xmid_evnt_chunks(buf: &[u8], out: &mut Vec<XmidiTrack>) {
    let mut pos = 0usize;
    while pos + 8 <= buf.len() {
        let tag = &buf[pos..pos + 4];
        let clen =
            u32::from_be_bytes([buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]]) as usize;
        let start = pos + 8;
        let end = (start + clen).min(buf.len());
        if (tag == b"FORM" || tag == b"CAT ") && end >= start + 4 {
            collect_xmid_evnt_chunks(&buf[start + 4..end], out);
        } else if tag == b"EVNT" {
            out.push(decode_xmidi_evnt(&buf[start..end]));
        }
        pos = start + clen + (clen & 1);
    }
}

/// Decode an XMIDI `EVNT` stream (120 Hz uncompressed additive delta intervals,
/// and Note-On `0x9n note vel duration_vlq` with inline note duration!).
fn decode_xmidi_evnt(evnt: &[u8]) -> XmidiTrack {
    let mut notes = Vec::new();
    let mut programs = [0u8; 16];
    let mut tick = 0u32;
    let mut p = 0usize;

    while p < evnt.len() {
        let b = evnt[p];
        // In XMIDI, bytes < 0x80 are additive delay counts (summed while < 0x80)
        if b < 0x80 {
            tick = tick.saturating_add(b as u32);
            p += 1;
            continue;
        }

        p += 1;
        let hi = b & 0xF0;
        let ch = b & 0x0F;

        match hi {
            0x80 => {
                p = (p + 2).min(evnt.len());
            }
            0x90 => {
                if p + 2 > evnt.len() {
                    break;
                }
                let note = evnt[p];
                let vel = evnt[p + 1];
                p += 2;
                let (dur, consumed) = read_vlq(&evnt[p..]);
                p += consumed;
                if vel > 0 {
                    notes.push(MidiNoteEvent {
                        start_tick: tick,
                        duration_ticks: dur.max(1),
                        channel: ch,
                        note,
                        velocity: vel,
                        program: programs[ch as usize],
                    });
                }
            }
            0xA0 | 0xB0 | 0xE0 => {
                p = (p + 2).min(evnt.len());
            }
            0xC0 => {
                if p < evnt.len() {
                    programs[ch as usize] = evnt[p];
                    p += 1;
                }
            }
            0xD0 => {
                p = (p + 1).min(evnt.len());
            }
            0xF0 => {
                if b == 0xFF {
                    if p >= evnt.len() {
                        break;
                    }
                    let meta_type = evnt[p];
                    p += 1;
                    let (mlen, c) = read_vlq(&evnt[p..]);
                    p = (p + c + (mlen as usize)).min(evnt.len());
                    if meta_type == 0x2F {
                        break; // End of track
                    }
                } else if b == 0xF0 || b == 0xF7 {
                    let (slen, c) = read_vlq(&evnt[p..]);
                    p = (p + c + (slen as usize)).min(evnt.len());
                } else {
                    break;
                }
            }
            _ => break,
        }
    }

    let max_end = notes
        .iter()
        .map(|n| n.start_tick.saturating_add(n.duration_ticks))
        .max()
        .unwrap_or(tick);

    XmidiTrack {
        notes,
        total_ticks: max_end.max(tick),
        ticks_per_second: 120,
    }
}

fn read_vlq(buf: &[u8]) -> (u32, usize) {
    let mut val = 0u32;
    let mut i = 0usize;
    while i < buf.len() && i < 4 {
        let b = buf[i];
        i += 1;
        val = (val << 7) | ((b & 0x7F) as u32);
        if (b & 0x80) == 0 {
            break;
        }
    }
    (val, i)
}
