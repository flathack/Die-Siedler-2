// Eigene prozedurale Web-Audio-Klangsynthese (Issue #26).
// - Keine Originalmusik und keine urheberrechtlich geschuetzten Samples.
// - Startet erst nach Benutzerinteraktion.
// - Speichert Lautstaerke und Stummschaltung dauerhaft in localStorage.

const PREFS_KEY = "s2_audio_prefs_v1";

export class ProceduralAudioEngine {
  constructor() {
    this.ctx = null;
    this.master = null;
    this.ambientTimer = null;
    const saved = this.loadPrefs();
    this.muted = saved.muted;
    this.volume = saved.volume;
    this.unlocked = false;
  }

  loadPrefs() {
    try {
      const raw = localStorage.getItem(PREFS_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        return {
          muted: Boolean(parsed.muted),
          volume: Number.isFinite(parsed.volume) ? Math.max(0, Math.min(1, parsed.volume)) : 0.45,
        };
      }
    } catch {
      // Fallback
    }
    return { muted: false, volume: 0.45 };
  }

  savePrefs() {
    try {
      localStorage.setItem(PREFS_KEY, JSON.stringify({ muted: this.muted, volume: this.volume }));
    } catch {
      // Speicher voll / privater Modus
    }
  }

  unlockOnUserGesture() {
    if (this.unlocked) return;
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return;
    try {
      this.ctx = new AudioCtx();
      this.master = this.ctx.createGain();
      this.master.gain.value = this.muted ? 0 : this.volume;
      this.master.connect(this.ctx.destination);
      if (this.ctx.state === "suspended") {
        this.ctx.resume().catch(() => {});
      }
      this.unlocked = true;
    } catch {
      // Lautloser Betrieb bei fehlendem Audio-Geraet
    }
  }

  setMuted(muted) {
    this.muted = Boolean(muted);
    this.savePrefs();
    if (this.master && this.ctx) {
      this.master.gain.setTargetAtTime(this.muted ? 0 : this.volume, this.ctx.currentTime, 0.03);
    }
  }

  setVolume(vol01) {
    this.volume = Math.max(0, Math.min(1, vol01));
    this.savePrefs();
    if (this.master && this.ctx && !this.muted) {
      this.master.gain.setTargetAtTime(this.volume, this.ctx.currentTime, 0.03);
    }
  }

  playEvent(kind, zoomFactor = 1.0) {
    if (!this.unlocked || !this.ctx || !this.master || this.muted) return;
    const now = this.ctx.currentTime;
    const gainScale = Math.max(0.2, Math.min(1.0, zoomFactor));
    const osc = this.ctx.createOscillator();
    const g = this.ctx.createGain();
    osc.connect(g);
    g.connect(this.master);

    if (kind === "build") {
      // Warmes Holz-Klopfen
      osc.type = "triangle";
      osc.frequency.setValueAtTime(190, now);
      osc.frequency.exponentialRampToValueAtTime(85, now + 0.09);
      g.gain.setValueAtTime(0.25 * gainScale, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.11);
      osc.start(now);
      osc.stop(now + 0.12);
    } else if (kind === "chop") {
      osc.type = "square";
      osc.frequency.setValueAtTime(140, now);
      osc.frequency.exponentialRampToValueAtTime(60, now + 0.07);
      g.gain.setValueAtTime(0.14 * gainScale, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.08);
      osc.start(now);
      osc.stop(now + 0.09);
    } else if (kind === "message") {
      // Freundliches Signal-Klingeln
      osc.type = "sine";
      osc.frequency.setValueAtTime(523.25, now);
      osc.frequency.setValueAtTime(659.25, now + 0.08);
      g.gain.setValueAtTime(0.18, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.24);
      osc.start(now);
      osc.stop(now + 0.25);
    } else if (kind === "combat") {
      osc.type = "sawtooth";
      osc.frequency.setValueAtTime(220, now);
      osc.frequency.linearRampToValueAtTime(150, now + 0.18);
      g.gain.setValueAtTime(0.18, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.2);
      osc.start(now);
      osc.stop(now + 0.22);
    } else {
      // Sanfter Klick
      osc.type = "sine";
      osc.frequency.setValueAtTime(380, now);
      g.gain.setValueAtTime(0.08, now);
      g.gain.exponentialRampToValueAtTime(0.001, now + 0.05);
      osc.start(now);
      osc.stop(now + 0.06);
    }
  }
}
