//! Vollstaendiger `SOUND.LST`- und Audio-Payload-Decoder mit strikter Trennung
//! von PCM-Samples und XMIDI-Sequenzen sowie harten Speichergrenzen (Issue #29).

use crate::{FormatError, MAX_ARCHIVE_ENTRIES};
use serde::{Deserialize, Serialize};

/// Maximale Anzahl Eintraege in einem Audio-Archiv.
pub const MAX_SOUND_ENTRIES: usize = 2048;
/// Maximale Groesse eines einzelnen Audio-Eintrags (4 MiB).
pub const MAX_SINGLE_SOUND_BYTES: usize = 4 * 1024 * 1024;
/// Maximale Gesamtgroesse aller dekodierten Audio-Eintraege eines Archivs (32 MiB).
pub const MAX_TOTAL_AUDIO_BYTES: usize = 32 * 1024 * 1024;

fn read_u16_le(data: &[u8], off: usize) -> Result<u16, FormatError> {
    let slice = data.get(off..off + 2).ok_or(FormatError::Truncated {
        expected: off + 2,
        actual: data.len(),
    })?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(data: &[u8], off: usize) -> Result<u32, FormatError> {
    let slice = data.get(off..off + 4).ok_or(FormatError::Truncated {
        expected: off + 4,
        actual: data.len(),
    })?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u16_be(data: &[u8], off: usize) -> Result<u16, FormatError> {
    let slice = data.get(off..off + 2).ok_or(FormatError::Truncated {
        expected: off + 2,
        actual: data.len(),
    })?;
    Ok(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_u32_be(data: &[u8], off: usize) -> Result<u32, FormatError> {
    let slice = data.get(off..off + 4).ok_or(FormatError::Truncated {
        expected: off + 4,
        actual: data.len(),
    })?;
    Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Erkanntes Audio-Unterformat innerhalb von `SOUND.LST` oder `bob_type == 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioFormatKind {
    /// Roh-PCM (Siedler-2-Standard: 8-Bit unsigned Mono @ 11.025 Hz).
    PcmRaw8Bit11025,
    /// RIFF/WAVE PCM-Datei.
    WavPcm,
    /// Creative Labs VOC-Audio.
    CreativeVoc,
    /// Extended MIDI (IFF `FORM` `XDIR` / `CAT ` `XMID`).
    Xmidi,
    /// Standard MIDI File (`MThd`).
    StandardMidi,
}

impl AudioFormatKind {
    pub fn is_pcm_sample(self) -> bool {
        matches!(
            self,
            Self::PcmRaw8Bit11025 | Self::WavPcm | Self::CreativeVoc
        )
    }

    pub fn is_midi_sequence(self) -> bool {
        matches!(self, Self::Xmidi | Self::StandardMidi)
    }
}

/// Metadaten und Vorschau-Daten fuer eine einzelne dekodierte Audiospur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedAudioTrack {
    pub index: usize,
    pub format: AudioFormatKind,
    pub size_bytes: usize,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u16>,
    pub bits_per_sample: Option<u16>,
    pub duration_ms: Option<u32>,
    pub midi_track_count: Option<u16>,
    pub midi_timbre_count: Option<usize>,
    /// Kompakte 64-Stufen-Wellenform (0..=100) fuer PCM-Samples zur lokalen Browser-Vorschau.
    pub waveform_preview: Vec<u8>,
    /// Vollstaendige Nutzdaten (bei PCM fuer lokales WAV-Wrapping, bei XMIDI Roh-Sequenz).
    #[serde(skip_serializing)]
    pub raw_bytes: Vec<u8>,
}

impl DecodedAudioTrack {
    /// Verpackt PCM-Samples in einen gueltigen 44-Byte-RIFF/WAVE-Container fuer lokale WebAudio-Wiedergabe.
    /// Liefert `None` fuer MIDI/XMIDI-Sequenzen.
    pub fn to_wav_bytes(&self) -> Option<Vec<u8>> {
        match self.format {
            AudioFormatKind::WavPcm => Some(self.raw_bytes.clone()),
            AudioFormatKind::PcmRaw8Bit11025 => {
                Some(wrap_pcm_u8_as_wav(&self.raw_bytes, 11_025, 1))
            }
            AudioFormatKind::CreativeVoc => {
                let (pcm, rate) = extract_voc_pcm(&self.raw_bytes)?;
                Some(wrap_pcm_u8_as_wav(&pcm, rate, 1))
            }
            AudioFormatKind::Xmidi | AudioFormatKind::StandardMidi => None,
        }
    }
}

/// Ergebnis des `SOUND.LST`-Decoders mit klar getrennten PCM-Samples und XMIDI-Sequenzen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodedSoundArchive {
    pub declared_count: usize,
    pub empty_slots: usize,
    pub total_audio_bytes: usize,
    pub pcm_samples: Vec<DecodedAudioTrack>,
    pub xmidi_sequences: Vec<DecodedAudioTrack>,
    pub warnings: Vec<String>,
}

/// Erzeugt einen standardkonformen 44-Byte-RIFF/WAVE-Header fuer 8-Bit-Unsigned-PCM.
pub fn wrap_pcm_u8_as_wav(pcm: &[u8], sample_rate_hz: u32, channels: u16) -> Vec<u8> {
    let data_size = pcm.len() as u32;
    let byte_rate = sample_rate_hz.saturating_mul(channels as u32);
    let block_align = channels;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&36u32.saturating_add(data_size).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate_hz.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&8u16.to_le_bytes()); // 8-bit
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_size.to_le_bytes());
    wav.extend_from_slice(pcm);
    wav
}

fn compute_u8_waveform_preview(pcm: &[u8], bins: usize) -> Vec<u8> {
    if pcm.is_empty() || bins == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(bins);
    for b in 0..bins {
        let start = b * pcm.len() / bins;
        let end = ((b + 1) * pcm.len() / bins).max(start + 1).min(pcm.len());
        let peak = pcm[start..end]
            .iter()
            .map(|&s| s.abs_diff(128))
            .max()
            .unwrap_or(0);
        // 0..128 auf 0..100 skalieren
        out.push(((peak as u32 * 100) / 128).min(100) as u8);
    }
    out
}

fn extract_voc_pcm(data: &[u8]) -> Option<(Vec<u8>, u32)> {
    if data.len() < 26 || !data.starts_with(b"Creative Voice File\x1A") {
        return None;
    }
    let data_offset = u16::from_le_bytes([data[20], data[21]]) as usize;
    let mut pos = data_offset;
    let mut pcm = Vec::new();
    let mut sample_rate = 11_025u32;
    let mut guard = 0usize;

    while pos < data.len() && guard < 1024 {
        guard += 1;
        let block_type = data[pos];
        pos += 1;
        if block_type == 0 {
            break; // Terminator
        }
        if pos + 3 > data.len() {
            break;
        }
        let block_len = (data[pos] as usize)
            | ((data[pos + 1] as usize) << 8)
            | ((data[pos + 2] as usize) << 16);
        pos += 3;
        if block_len > MAX_SINGLE_SOUND_BYTES || pos.saturating_add(block_len) > data.len() {
            break;
        }
        let block = &data[pos..pos + block_len];
        pos += block_len;

        if block_type == 1 && block.len() >= 2 {
            let freq_div = block[0] as u32;
            if freq_div < 256 {
                sample_rate = 1_000_000 / (256 - freq_div);
            }
            pcm.extend_from_slice(&block[2..]);
        } else if block_type == 2 {
            pcm.extend_from_slice(block);
        }
    }
    Some((pcm, sample_rate))
}

fn parse_xmidi_metadata(data: &[u8]) -> (u16, usize) {
    // Suche nach IFF-Chunks INFO (Sequenzanzahl), TIMB (Timbre-Eintraege) und EVNT (Track-Ereignisse)
    let mut sequences: Option<u16> = None;
    let mut evnt_tracks = 0u16;
    let mut timbres = 0usize;

    // Scanne verschachtelte FORM/CAT-Container linear mit harter Iterationsgrenze
    let mut stack: Vec<(usize, usize)> = vec![(0, data.len())];
    let mut steps = 0usize;
    while let Some((mut pos, end)) = stack.pop() {
        while pos + 8 <= end && steps < 512 {
            steps += 1;
            let tag = &data[pos..pos + 4];
            let Ok(clen_u32) = read_u32_be(data, pos + 4) else {
                break;
            };
            let clen = clen_u32 as usize;
            let body_start = pos + 8;
            let body_end = body_start.saturating_add(clen).min(end);
            if tag == b"FORM" || tag == b"CAT " {
                if body_start + 4 <= body_end {
                    stack.push((body_start + 4, body_end));
                }
            } else if tag == b"INFO" && body_start + 2 <= body_end {
                sequences = Some(u16::from_le_bytes([data[body_start], data[body_start + 1]]));
            } else if tag == b"TIMB" && body_start + 2 <= body_end {
                timbres += u16::from_le_bytes([data[body_start], data[body_start + 1]]) as usize;
            } else if tag == b"EVNT" {
                evnt_tracks = evnt_tracks.saturating_add(1);
            }
            let next = body_start.saturating_add(clen).saturating_add(clen & 1);
            if next <= pos {
                break;
            }
            pos = next;
        }
    }

    (sequences.unwrap_or(evnt_tracks.max(1)), timbres)
}

/// Klassifiziert und dekodiert eine einzelne Audio-Nutzlast (PCM, WAV, VOC, XMIDI oder SMF).
pub fn decode_audio_payload(index: usize, data: &[u8]) -> Result<DecodedAudioTrack, FormatError> {
    if data.len() > MAX_SINGLE_SOUND_BYTES {
        return Err(FormatError::LimitExceeded(format!(
            "Audio-Eintrag {index} ({} Bytes) ueberschreitet Einzel-Limit {MAX_SINGLE_SOUND_BYTES}",
            data.len()
        )));
    }

    // 1. XMIDI: IFF FORM..XDIR / FORM..XMID / CAT ..XMID
    if data.len() >= 12
        && ((&data[0..4] == b"FORM" && (&data[8..12] == b"XDIR" || &data[8..12] == b"XMID"))
            || (&data[0..4] == b"CAT " && &data[8..12] == b"XMID"))
    {
        let (tracks, timbres) = parse_xmidi_metadata(data);
        return Ok(DecodedAudioTrack {
            index,
            format: AudioFormatKind::Xmidi,
            size_bytes: data.len(),
            sample_rate_hz: None,
            channels: None,
            bits_per_sample: None,
            duration_ms: None,
            midi_track_count: Some(tracks),
            midi_timbre_count: Some(timbres),
            waveform_preview: Vec::new(),
            raw_bytes: data.to_vec(),
        });
    }

    // 2. Standard MIDI (MThd)
    if data.len() >= 14 && &data[0..4] == b"MThd" {
        let tracks = read_u16_be(data, 10)?;
        return Ok(DecodedAudioTrack {
            index,
            format: AudioFormatKind::StandardMidi,
            size_bytes: data.len(),
            sample_rate_hz: None,
            channels: None,
            bits_per_sample: None,
            duration_ms: None,
            midi_track_count: Some(tracks),
            midi_timbre_count: None,
            waveform_preview: Vec::new(),
            raw_bytes: data.to_vec(),
        });
    }

    // 3. RIFF / WAVE PCM
    if data.len() >= 44 && &data[0..4] == b"RIFF" && &data[8..12] == b"WAVE" {
        let mut pos = 12usize;
        let mut channels = 1u16;
        let mut sample_rate = 11_025u32;
        let mut bits_per_sample = 8u16;
        let mut pcm_slice: &[u8] = &[];

        let mut steps = 0usize;
        while pos + 8 <= data.len() && steps < 128 {
            steps += 1;
            let tag = &data[pos..pos + 4];
            let clen = read_u32_le(data, pos + 4)? as usize;
            let start = pos + 8;
            let end = start.saturating_add(clen).min(data.len());
            if tag == b"fmt " && start + 16 <= end {
                channels = read_u16_le(data, start + 2)?;
                sample_rate = read_u32_le(data, start + 4)?;
                bits_per_sample = read_u16_le(data, start + 14)?;
            } else if tag == b"data" {
                pcm_slice = &data[start..end];
            }
            pos = start.saturating_add(clen).saturating_add(clen & 1);
        }

        let bytes_per_sec = sample_rate
            .saturating_mul(channels.max(1) as u32)
            .saturating_mul((bits_per_sample.max(8) / 8) as u32)
            .max(1);
        let duration_ms = ((pcm_slice.len() as u64 * 1000) / bytes_per_sec as u64) as u32;
        let waveform_preview = if bits_per_sample == 8 {
            compute_u8_waveform_preview(pcm_slice, 64)
        } else {
            // 16-bit LE PCM -> grobe Peak-Vorschau
            let samples: Vec<u8> = pcm_slice
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| {
                    let v = i16::from_le_bytes([c[0], c[1]]);
                    ((v as i32 + 32768) >> 8) as u8
                })
                .collect();
            compute_u8_waveform_preview(&samples, 64)
        };

        return Ok(DecodedAudioTrack {
            index,
            format: AudioFormatKind::WavPcm,
            size_bytes: data.len(),
            sample_rate_hz: Some(sample_rate),
            channels: Some(channels),
            bits_per_sample: Some(bits_per_sample),
            duration_ms: Some(duration_ms),
            midi_track_count: None,
            midi_timbre_count: None,
            waveform_preview,
            raw_bytes: data.to_vec(),
        });
    }

    // 4. Creative Labs VOC
    if data.len() >= 26 && data.starts_with(b"Creative Voice File\x1A") {
        let (pcm, rate) = extract_voc_pcm(data).unwrap_or((Vec::new(), 11_025));
        let duration_ms = ((pcm.len() as u64 * 1000) / rate.max(1) as u64) as u32;
        return Ok(DecodedAudioTrack {
            index,
            format: AudioFormatKind::CreativeVoc,
            size_bytes: data.len(),
            sample_rate_hz: Some(rate),
            channels: Some(1),
            bits_per_sample: Some(8),
            duration_ms: Some(duration_ms),
            waveform_preview: compute_u8_waveform_preview(&pcm, 64),
            midi_track_count: None,
            midi_timbre_count: None,
            raw_bytes: data.to_vec(),
        });
    }

    // 5. Siedler-2-Standard: Roh-PCM 8-Bit Unsigned Mono @ 11.025 Hz
    let duration_ms = ((data.len() as u64 * 1000) / 11_025u64) as u32;
    Ok(DecodedAudioTrack {
        index,
        format: AudioFormatKind::PcmRaw8Bit11025,
        size_bytes: data.len(),
        sample_rate_hz: Some(11_025),
        channels: Some(1),
        bits_per_sample: Some(8),
        duration_ms: Some(duration_ms),
        midi_track_count: None,
        midi_timbre_count: None,
        waveform_preview: compute_u8_waveform_preview(data, 64),
        raw_bytes: data.to_vec(),
    })
}

/// Dekodiert `SOUND.LST` sicher mit harten Speichergrenzen und trennt PCM-Samples und XMIDI-Sequenzen.
pub fn decode_sound_lst(data: &[u8]) -> Result<DecodedSoundArchive, FormatError> {
    if data.len() < 6 {
        return Err(FormatError::Truncated {
            expected: 6,
            actual: data.len(),
        });
    }
    let magic = read_u16_le(data, 0)?;
    if magic != 0x4E20 {
        return Err(FormatError::InvalidSignature(format!(
            "Erwartet SOUND.LST-Signatur 0x4E20, gefunden 0x{magic:04x}"
        )));
    }
    let declared_count = read_u32_le(data, 2)? as usize;
    if declared_count > MAX_ARCHIVE_ENTRIES || declared_count > MAX_SOUND_ENTRIES {
        return Err(FormatError::LimitExceeded(format!(
            "SOUND.LST-Eintragszahl {declared_count} ueberschreitet Limit {MAX_SOUND_ENTRIES}"
        )));
    }

    let mut pos = 6usize;
    let mut empty_slots = 0usize;
    let mut total_audio_bytes = 0usize;
    let mut pcm_samples = Vec::new();
    let mut xmidi_sequences = Vec::new();
    let mut warnings = Vec::new();

    for idx in 0..declared_count {
        if pos + 2 > data.len() {
            warnings.push(format!(
                "SOUND.LST endet vorzeitig bei Eintrag {idx} (Offset {pos})"
            ));
            break;
        }
        let used = read_u16_le(data, pos)?;
        pos += 2;
        if used == 0 {
            empty_slots += 1;
            continue;
        }
        if used != 1 {
            warnings.push(format!("Unerwartetes used-Flag {used} bei Eintrag {idx}"));
            break;
        }
        if pos + 2 > data.len() {
            warnings.push(format!("Abgeschnittener BobType bei Eintrag {idx}"));
            break;
        }
        let bob_type = read_u16_le(data, pos)?;
        pos += 2;
        if bob_type != 1 {
            warnings.push(format!(
                "Unerwarteter BobType {bob_type} in SOUND.LST bei Eintrag {idx} (erwartet 1)"
            ));
            break;
        }
        if pos + 4 > data.len() {
            warnings.push(format!(
                "Abgeschnittener Audio-Laengenkopf bei Eintrag {idx}"
            ));
            break;
        }
        let len = read_u32_le(data, pos)? as usize;
        pos += 4;
        if len > MAX_SINGLE_SOUND_BYTES {
            return Err(FormatError::LimitExceeded(format!(
                "Audio-Eintrag {idx} ({len} Bytes) ueberschreitet Einzel-Limit {MAX_SINGLE_SOUND_BYTES}"
            )));
        }
        let new_total = total_audio_bytes.saturating_add(len);
        if new_total > MAX_TOTAL_AUDIO_BYTES {
            return Err(FormatError::LimitExceeded(format!(
                "Gesamtgroesse von SOUND.LST ({new_total} Bytes) ueberschreitet Limit {MAX_TOTAL_AUDIO_BYTES}"
            )));
        }
        if pos.saturating_add(len) > data.len() {
            warnings.push(format!(
                "Abgeschnittene Audio-Nutzdaten bei Eintrag {idx} ({len} Bytes benoetigt)"
            ));
            break;
        }
        let payload = &data[pos..pos + len];
        pos += len;
        total_audio_bytes = new_total;

        let track = decode_audio_payload(idx, payload)?;
        if track.format.is_midi_sequence() {
            xmidi_sequences.push(track);
        } else {
            pcm_samples.push(track);
        }
    }

    Ok(DecodedSoundArchive {
        declared_count,
        empty_slots,
        total_audio_bytes,
        pcm_samples,
        xmidi_sequences,
        warnings,
    })
}
