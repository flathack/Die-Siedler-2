// Spatial HD Web-Audio-Engine + optionale lokale `SOUND.LST` 8-Bit-PCM-Wiedergabe (Issue #46).
// - 100% eigene prozedurale SFX, Atmosphaere & sanfte mittelalterliche Hintergrundmusik.
// - Keine urheberrechtlich geschuetzten Originaldateien im Repository.
// - Optional lokal importierte `SOUND.LST` 8-Bit-Unsigned-11kHz-PCM-Samples werden rein im Browser dekodiert & abgespielt.

const PREFS_KEY = "s2_audio_prefs_v2";

export class ProceduralAudioEngine {
  constructor() {
    this.ctx = null;
    this.master = null;
    this.sfxGain = null;
    this.musicGain = null;
    this.musicTimer = null;
    this.ambientTimer = null;
    this.localPcmBuffers = new Map(); // slotIndex -> AudioBuffer

    const saved = this.loadPrefs();
    this.muted = saved.muted;
    this.volume = saved.volume;
    this.musicVolume = saved.musicVolume;
    this.musicEnabled = saved.musicEnabled;
    this.unlocked = false;
    this.musicStep = 0;
  }

  loadPrefs() {
    try {
      const raw = localStorage.getItem(PREFS_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        return {
          muted: Boolean(parsed.muted),
          volume: Number.isFinite(parsed.volume) ? Math.max(0, Math.min(1, parsed.volume)) : 0.48,
          musicVolume: Number.isFinite(parsed.musicVolume) ? Math.max(0, Math.min(1, parsed.musicVolume)) : 0.22,
          musicEnabled: parsed.musicEnabled !== undefined ? Boolean(parsed.musicEnabled) : false,
        };
      }
    } catch {
      // Fallback
    }
    return { muted: false, volume: 0.48, musicVolume: 0.22, musicEnabled: false };
  }

  savePrefs() {
    try {
      localStorage.setItem(
        PREFS_KEY,
        JSON.stringify({
          muted: this.muted,
          volume: this.volume,
          musicVolume: this.musicVolume,
          musicEnabled: this.musicEnabled,
        })
      );
    } catch {
      // Privater Modus
    }
  }

  unlockOnUserGesture() {
    if (this.unlocked) {
      if (this.ctx && this.ctx.state === "suspended") {
        this.ctx.resume().catch(() => {});
      }
      return;
    }
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return;
    try {
      this.ctx = new AudioCtx();
      this.master = this.ctx.createGain();
      this.sfxGain = this.ctx.createGain();
      this.musicGain = this.ctx.createGain();

      this.master.gain.value = this.muted ? 0 : 1.0;
      this.sfxGain.gain.value = this.volume;
      this.musicGain.gain.value = this.musicEnabled ? this.musicVolume : 0;

      this.sfxGain.connect(this.master);
      this.musicGain.connect(this.master);
      this.master.connect(this.ctx.destination);
      if (this.ctx.state === "suspended") {
        this.ctx.resume().catch(() => {});
      }
      this.unlocked = true;
      this.startMusicLoop();
    } catch {
      // Lautloser Betrieb
    }
  }

  setMuted(muted) {
    this.muted = Boolean(muted);
    this.savePrefs();
    if (this.master && this.ctx) {
      this.master.gain.setTargetAtTime(this.muted ? 0 : 1.0, this.ctx.currentTime, 0.03);
    }
  }

  setVolume(vol01) {
    this.volume = Math.max(0, Math.min(1, vol01));
    this.savePrefs();
    if (this.sfxGain && this.ctx) {
      this.sfxGain.gain.setTargetAtTime(this.volume, this.ctx.currentTime, 0.03);
    }
  }

  setMusicVolume(vol01) {
    this.musicVolume = Math.max(0, Math.min(1, vol01));
    this.savePrefs();
    if (this.musicGain && this.ctx) {
      this.musicGain.gain.setTargetAtTime(this.musicEnabled ? this.musicVolume : 0, this.ctx.currentTime, 0.05);
    }
  }

  setMusicEnabled(enabled) {
    this.musicEnabled = Boolean(enabled);
    this.savePrefs();
    if (this.musicGain && this.ctx) {
      this.musicGain.gain.setTargetAtTime(this.musicEnabled ? this.musicVolume : 0, this.ctx.currentTime, 0.08);
    }
  }

  /**
   * Laedt lokal dekodierte 8-Bit-Unsigned-11025Hz-PCM-Samples aus `SOUND.LST` direkt in Web Audio Puffer.
   */
  registerLocalSoundLstEntries(entries) {
    if (!Array.isArray(entries)) return 0;
    this.localRawEntries = entries;
    this.localPcmBuffers.clear();
    return entries.filter((e) => e.format === "pcm8_unsigned_11k").length;
  }

  playLocalPcmSample(slotIndex, sampleRate = 11025, pan = 0) {
    this.unlockOnUserGesture();
    if (!this.ctx || !this.sfxGain || this.muted || !this.localRawEntries) return false;
    const entry = this.localRawEntries.find((e) => e.index === slotIndex && e.format === "pcm8_unsigned_11k");
    if (!entry || !entry.pcm_u8 || entry.pcm_u8.length === 0) return false;

    let buf = this.localPcmBuffers.get(slotIndex);
    if (!buf) {
      buf = this.ctx.createBuffer(1, entry.pcm_u8.length, sampleRate);
      const ch = buf.getChannelData(0);
      for (let i = 0; i < entry.pcm_u8.length; i++) {
        ch[i] = (entry.pcm_u8[i] - 128) / 128.0;
      }
      this.localPcmBuffers.set(slotIndex, buf);
    }

    const src = this.ctx.createBufferSource();
    src.buffer = buf;
    const g = this.ctx.createGain();
    g.gain.value = 0.65;
    if (this.ctx.createStereoPanner) {
      const panner = this.ctx.createStereoPanner();
      panner.pan.value = Math.max(-1, Math.min(1, pan));
      src.connect(panner);
      panner.connect(g);
    } else {
      src.connect(g);
    }
    g.connect(this.sfxGain);
    src.start();
    return true;
  }

  startMusicLoop() {
    if (this.musicTimer) return;
    // Ruhige dorische Mittelalter-Harfen-/Lauten-Arpeggien (100% eigene Komposition)
    const scaleHz = [293.66, 329.63, 349.23, 392.0, 440.0, 493.88, 523.25, 587.33];
    const pattern = [0, 2, 4, 2, 3, 4, 7, 4, 5, 4, 2, 1, 0, 4, 2, 0];
    this.musicTimer = window.setInterval(() => {
      if (!this.unlocked || !this.ctx || !this.musicGain || this.muted || !this.musicEnabled) return;
      const now = this.ctx.currentTime;
      const note = scaleHz[pattern[this.musicStep % pattern.length]];
      this.musicStep++;

      const osc = this.ctx.createOscillator();
      const g = this.ctx.createGain();
      osc.type = "triangle";
      osc.frequency.setValueAtTime(note, now);
      g.gain.setValueAtTime(0.0001, now);
      g.gain.linearRampToValueAtTime(0.16, now + 0.03);
      g.gain.exponentialRampToValueAtTime(0.0008, now + 0.85);
      osc.connect(g);
      g.connect(this.musicGain);
      osc.start(now);
      osc.stop(now + 0.9);
    }, 620);
  }

  playEvent(kind, zoomFactor = 1.0, pan = 0) {
    if (!this.unlocked || !this.ctx || !this.sfxGain || this.muted) return;
    const now = this.ctx.currentTime;
    const gainScale = Math.max(0.2, Math.min(1.0, zoomFactor));

    const out = this.ctx.createStereoPanner ? this.ctx.createStereoPanner() : null;
    if (out) {
      out.pan.value = Math.max(-1, Math.min(1, pan));
      out.connect(this.sfxGain);
    }
    const dest = out || this.sfxGain;

    const osc = this.ctx.createOscillator();
    const g = this.ctx.createGain();
    osc.connect(g);
    g.connect(dest);

    if (kind === "build") {
      // Warmes Holz-Haemmern
      osc.type = "triangle";
      osc.frequency.setValueAtTime(210, now);
      osc.frequency.exponentialRampToValueAtTime(82, now + 0.09);
      g.gain.setValueAtTime(0.28 * gainScale, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.12);
      osc.start(now);
      osc.stop(now + 0.13);
    } else if (kind === "chop" || kind === "saw") {
      osc.type = "square";
      osc.frequency.setValueAtTime(kind === "saw" ? 260 : 145, now);
      osc.frequency.exponentialRampToValueAtTime(62, now + 0.08);
      g.gain.setValueAtTime(0.14 * gainScale, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.09);
      osc.start(now);
      osc.stop(now + 0.1);
    } else if (kind === "message" || kind === "posthorn") {
      // Klassisches Posthorn-Signal (Quinte + Oktave)
      osc.type = "triangle";
      osc.frequency.setValueAtTime(392.0, now);
      osc.frequency.setValueAtTime(587.33, now + 0.09);
      osc.frequency.setValueAtTime(783.99, now + 0.18);
      g.gain.setValueAtTime(0.22, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.36);
      osc.start(now);
      osc.stop(now + 0.38);
    } else if (kind === "combat" || kind === "duel") {
      // Metallisches Schwertklirren
      osc.type = "sawtooth";
      osc.frequency.setValueAtTime(840, now);
      osc.frequency.exponentialRampToValueAtTime(210, now + 0.16);
      g.gain.setValueAtTime(0.2 * gainScale, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.18);
      osc.start(now);
      osc.stop(now + 0.2);
    } else if (kind === "geologist") {
      // Geologen-Fundsignal ("Yippee!"-Dreiklang)
      osc.type = "sine";
      osc.frequency.setValueAtTime(523.25, now);
      osc.frequency.setValueAtTime(659.25, now + 0.07);
      osc.frequency.setValueAtTime(783.99, now + 0.14);
      g.gain.setValueAtTime(0.2, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.28);
      osc.start(now);
      osc.stop(now + 0.3);
    } else {
      osc.type = "sine";
      osc.frequency.setValueAtTime(420, now);
      g.gain.setValueAtTime(0.08, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.045);
      osc.start(now);
      osc.stop(now + 0.05);
    }
  }
}
