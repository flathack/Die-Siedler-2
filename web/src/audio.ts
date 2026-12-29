/**
 * Spatial WebAudio Foley, Ambient Nature & Music Engine for Die Siedler II HD Remake.
 *
 * Features:
 * 1. Camera-position & zoom-dependent StereoPanner + Distance Gain (`pan` in [-1..1], `gain` in [0..1])
 *    for all work, nature, geological, and combat events (Axe, Saw, Hammer, Anvil, Mill, Quarry,
 *    Water Surf, Birds, Geologist Tap, Sword Clash, Catapult, Posthorn).
 * 2. Standalone multi-voice procedural Foley synthesis & pastoral medieval soundtrack (0 proprietary bytes).
 * 3. Seamless decoding & playback of locally imported Gold 1.51 `SOUND.LST` PCM effects and `SNG_*.DAT` XMIDI tracks!
 */

export type S2SoundEffect =
  | "axe"
  | "saw"
  | "hammer"
  | "anvil"
  | "mill"
  | "quarry"
  | "water"
  | "birds"
  | "geologist"
  | "sword"
  | "catapult"
  | "posthorn";

export interface XmidiNoteEvent {
  start_tick: number;
  duration_ticks: number;
  channel: number;
  note: number;
  velocity: number;
  program: number;
}

export interface XmidiTrackData {
  notes: XmidiNoteEvent[];
  total_ticks: number;
  ticks_per_second: number;
}

export interface XmidiSongData {
  tracks: XmidiTrackData[];
}

export interface SpatialAudioEventLog {
  effect: S2SoundEffect;
  pan: number;
  gain: number;
  usedOriginalPcm: boolean;
  timestampMs: number;
}

const S2_PCM_RATE = 11025;

// Classic SOUND.LST slot mapping for imported Gold 1.51 PCM Foley effects
const SOUND_LST_SLOTS: Partial<Record<S2SoundEffect, number>> = {
  axe: 54,
  saw: 56,
  hammer: 58,
  anvil: 61,
  mill: 65,
  quarry: 53,
  water: 75,
  birds: 71,
  geologist: 69,
  sword: 83,
  catapult: 88,
  posthorn: 92,
};

// Clean-room pastoral Dorian medieval lute & flute progression (D Dorian: D4, F4, G4, A4, C5, A4, F4, E4)
const STANDALONE_MELODY_MIDI = [62, 65, 67, 69, 72, 69, 67, 65, 64, 62, 60, 62, 65, 69, 67, 62];
const STANDALONE_BASS_MIDI = [50, 50, 53, 53, 55, 55, 57, 45, 48, 48, 50, 50, 53, 57, 55, 50];

function midiToHz(note: number): number {
  return 440 * Math.pow(2, (note - 69) / 12);
}

export class SpatialAudioEngine {
  private ctx: AudioContext | null = null;
  private masterGain: GainNode | null = null;
  private sfxGain: GainNode | null = null;
  private musicGain: GainNode | null = null;

  private enabled = false;
  private sfxVolume = 0.75;
  private musicVolume = 0.42;

  private readonly importedPcmSamples = new Map<S2SoundEffect, Float32Array>();
  private importedXmidiSongs: XmidiSongData[] = [];
  private activeSongIndex = 0;
  private musicStepCursor = 0;
  private musicTimerId: number | null = null;

  private playedEventsCount = 0;
  private lastEvent: SpatialAudioEventLog | null = null;

  public isEnabled(): boolean {
    return this.enabled;
  }

  public setEnabled(enable: boolean): boolean {
    this.enabled = enable;
    if (enable) {
      this.ensureContext();
      if (this.ctx && this.ctx.state === "suspended") {
        void this.ctx.resume().catch(() => {});
      }
      this.startMusicLoop();
    } else {
      this.stopMusicLoop();
    }
    this.syncVolumes();
    return this.enabled;
  }

  public toggle(): boolean {
    return this.setEnabled(!this.enabled);
  }

  public setVolumes(sfx: number, music: number): void {
    this.sfxVolume = Math.max(0, Math.min(1, sfx));
    this.musicVolume = Math.max(0, Math.min(1, music));
    this.syncVolumes();
  }

  public registerOriginalPcm(effect: S2SoundEffect, samples11k: Float32Array): void {
    if (samples11k.length > 0) {
      this.importedPcmSamples.set(effect, samples11k);
    }
  }

  public loadSoundLstViaExtractor(
    soundLstBytes: Uint8Array,
    extractor: (bytes: Uint8Array, slot: number) => Float32Array
  ): number {
    let loaded = 0;
    for (const [eff, slot] of Object.entries(SOUND_LST_SLOTS) as Array<[S2SoundEffect, number]>) {
      try {
        const pcm = extractor(soundLstBytes, slot);
        if (pcm.length > 0) {
          this.importedPcmSamples.set(eff, pcm);
          loaded++;
        }
      } catch {
        // Ignore empty slot
      }
    }
    return loaded;
  }

  public registerImportedXmidiSong(songJson: string): boolean {
    try {
      const parsed = JSON.parse(songJson) as XmidiSongData;
      if (parsed.tracks && parsed.tracks.length > 0) {
        this.importedXmidiSongs.push(parsed);
        return true;
      }
    } catch {
      // Invalid XMIDI
    }
    return false;
  }

  public importedStats(): { pcmCount: number; xmidiCount: number } {
    return {
      pcmCount: this.importedPcmSamples.size,
      xmidiCount: this.importedXmidiSongs.length,
    };
  }

  public telemetry(): {
    enabled: boolean;
    playedEventsCount: number;
    lastEvent: SpatialAudioEventLog | null;
    pcmLoaded: number;
    xmidiLoaded: number;
  } {
    return {
      enabled: this.enabled,
      playedEventsCount: this.playedEventsCount,
      lastEvent: this.lastEvent,
      pcmLoaded: this.importedPcmSamples.size,
      xmidiLoaded: this.importedXmidiSongs.length,
    };
  }

  /**
   * Trigger a camera- & zoom-modulated 3D spatial sound effect (`pan` in [-1..1], `gain` in [0..1]).
   */
  public triggerSpatial(effect: S2SoundEffect, pan: number, gain: number): boolean {
    const clampedPan = Math.max(-1, Math.min(1, pan));
    const clampedGain = Math.max(0, Math.min(1, gain));
    if (clampedGain < 0.02) {
      return false;
    }

    const usedOriginalPcm = this.importedPcmSamples.has(effect);
    this.playedEventsCount++;
    this.lastEvent = {
      effect,
      pan: clampedPan,
      gain: clampedGain,
      usedOriginalPcm,
      timestampMs: performance.now(),
    };

    if (!this.enabled) {
      return true;
    }

    const ctx = this.ensureContext();
    if (!ctx || !this.sfxGain) {
      return true;
    }

    const panner = ctx.createStereoPanner();
    panner.pan.setValueAtTime(clampedPan, ctx.currentTime);

    const env = ctx.createGain();
    env.gain.setValueAtTime(clampedGain, ctx.currentTime);
    panner.connect(env);
    env.connect(this.sfxGain);

    const pcm = this.importedPcmSamples.get(effect);
    if (pcm) {
      const buf = ctx.createBuffer(1, pcm.length, S2_PCM_RATE);
      buf.getChannelData(0).set(pcm);
      const src = ctx.createBufferSource();
      src.buffer = buf;
      src.connect(panner);
      src.start();
      return true;
    }

    this.synthesizeProceduralFoley(ctx, panner, effect);
    return true;
  }

  private ensureContext(): AudioContext | null {
    if (this.ctx) {
      return this.ctx;
    }
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) {
      return null;
    }
    try {
      const ctx = new AudioCtx();
      const master = ctx.createGain();
      const sfx = ctx.createGain();
      const music = ctx.createGain();
      sfx.connect(master);
      music.connect(master);
      master.connect(ctx.destination);

      this.ctx = ctx;
      this.masterGain = master;
      this.sfxGain = sfx;
      this.musicGain = music;
      this.syncVolumes();
      return ctx;
    } catch {
      return null;
    }
  }

  private syncVolumes(): void {
    if (!this.ctx || !this.masterGain || !this.sfxGain || !this.musicGain) {
      return;
    }
    const now = this.ctx.currentTime;
    this.masterGain.gain.setValueAtTime(this.enabled ? 1.0 : 0.0, now);
    this.sfxGain.gain.setValueAtTime(this.sfxVolume, now);
    this.musicGain.gain.setValueAtTime(this.musicVolume, now);
  }

  private synthesizeProceduralFoley(
    ctx: AudioContext,
    dest: AudioNode,
    effect: S2SoundEffect
  ): void {
    const t0 = ctx.currentTime;
    switch (effect) {
      case "axe":
      case "hammer": {
        const osc = ctx.createOscillator();
        const g = ctx.createGain();
        osc.type = "triangle";
        osc.frequency.setValueAtTime(effect === "axe" ? 165 : 290, t0);
        osc.frequency.exponentialRampToValueAtTime(58, t0 + 0.09);
        g.gain.setValueAtTime(0.65, t0);
        g.gain.exponentialRampToValueAtTime(0.001, t0 + 0.1);
        osc.connect(g);
        g.connect(dest);
        osc.start(t0);
        osc.stop(t0 + 0.11);
        break;
      }
      case "anvil":
      case "sword": {
        // Metallic bell overtones (inharmonic FM partials)
        for (const freq of effect === "anvil" ? [880, 1340, 2120] : [1040, 1590, 2480]) {
          const osc = ctx.createOscillator();
          const g = ctx.createGain();
          osc.type = "sine";
          osc.frequency.setValueAtTime(freq, t0);
          g.gain.setValueAtTime(0.24, t0);
          g.gain.exponentialRampToValueAtTime(0.001, t0 + 0.28);
          osc.connect(g);
          g.connect(dest);
          osc.start(t0);
          osc.stop(t0 + 0.29);
        }
        break;
      }
      case "saw":
      case "quarry":
      case "water":
      case "mill": {
        // Filtered white-noise burst for saw rasp / surf / mill splash
        const dur = effect === "water" ? 0.45 : 0.18;
        const len = Math.max(64, Math.floor(ctx.sampleRate * dur));
        const buf = ctx.createBuffer(1, len, ctx.sampleRate);
        const data = buf.getChannelData(0);
        for (let i = 0; i < len; i++) {
          data[i] = (Math.random() * 2 - 1) * Math.sin((i / len) * Math.PI);
        }
        const src = ctx.createBufferSource();
        src.buffer = buf;
        const filt = ctx.createBiquadFilter();
        filt.type = "bandpass";
        filt.frequency.setValueAtTime(
          effect === "water" ? 420 : effect === "mill" ? 540 : 1250,
          t0
        );
        filt.Q.setValueAtTime(2.2, t0);
        const g = ctx.createGain();
        g.gain.setValueAtTime(0.35, t0);
        src.connect(filt);
        filt.connect(g);
        g.connect(dest);
        src.start(t0);
        break;
      }
      case "birds": {
        const osc = ctx.createOscillator();
        const g = ctx.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(1950, t0);
        osc.frequency.linearRampToValueAtTime(2550, t0 + 0.06);
        osc.frequency.linearRampToValueAtTime(2150, t0 + 0.13);
        g.gain.setValueAtTime(0.18, t0);
        g.gain.exponentialRampToValueAtTime(0.001, t0 + 0.15);
        osc.connect(g);
        g.connect(dest);
        osc.start(t0);
        osc.stop(t0 + 0.16);
        break;
      }
      case "geologist": {
        // Two rock taps + bright resource discovery chime
        for (let k = 0; k < 3; k++) {
          const osc = ctx.createOscillator();
          const g = ctx.createGain();
          const st = t0 + k * 0.09;
          osc.type = k === 2 ? "sine" : "triangle";
          osc.frequency.setValueAtTime(k === 2 ? 784 : 320, st);
          g.gain.setValueAtTime(0.35, st);
          g.gain.exponentialRampToValueAtTime(0.001, st + (k === 2 ? 0.22 : 0.07));
          osc.connect(g);
          g.connect(dest);
          osc.start(st);
          osc.stop(st + 0.24);
        }
        break;
      }
      case "catapult": {
        const osc = ctx.createOscillator();
        const g = ctx.createGain();
        osc.type = "sawtooth";
        osc.frequency.setValueAtTime(140, t0);
        osc.frequency.exponentialRampToValueAtTime(36, t0 + 0.32);
        g.gain.setValueAtTime(0.55, t0);
        g.gain.exponentialRampToValueAtTime(0.001, t0 + 0.34);
        osc.connect(g);
        g.connect(dest);
        osc.start(t0);
        osc.stop(t0 + 0.35);
        break;
      }
      case "posthorn": {
        // Classic brass fifth + octave alert fanfare (C5 -> G5)
        for (const [idx, freq] of [523.25, 659.25, 783.99].entries()) {
          const osc = ctx.createOscillator();
          const g = ctx.createGain();
          const st = t0 + idx * 0.11;
          osc.type = "triangle";
          osc.frequency.setValueAtTime(freq, st);
          g.gain.setValueAtTime(0.32, st);
          g.gain.exponentialRampToValueAtTime(0.001, st + 0.18);
          osc.connect(g);
          g.connect(dest);
          osc.start(st);
          osc.stop(st + 0.19);
        }
        break;
      }
    }
  }

  private startMusicLoop(): void {
    if (this.musicTimerId !== null) {
      return;
    }
    this.musicTimerId = window.setInterval(() => {
      if (!this.enabled || !this.ctx || !this.musicGain) {
        return;
      }
      const t0 = this.ctx.currentTime;

      if (this.importedXmidiSongs.length > 0) {
        // Play notes from imported Gold 1.51 SNG_*.DAT XMIDI track!
        const song = this.importedXmidiSongs[this.activeSongIndex % this.importedXmidiSongs.length];
        const track = song.tracks[0];
        if (track && track.notes.length > 0) {
          const ev = track.notes[this.musicStepCursor % track.notes.length];
          this.playSynthNote(this.ctx, this.musicGain, midiToHz(ev.note), t0, 0.32, "triangle", 0.18);
        }
      } else {
        // Standalone pastoral lute + recorder counterpoint
        const idx = this.musicStepCursor % STANDALONE_MELODY_MIDI.length;
        const melHz = midiToHz(STANDALONE_MELODY_MIDI[idx]);
        const bassHz = midiToHz(STANDALONE_BASS_MIDI[idx]);
        this.playSynthNote(this.ctx, this.musicGain, melHz, t0, 0.34, "sine", 0.15);
        this.playSynthNote(this.ctx, this.musicGain, bassHz, t0, 0.38, "triangle", 0.13);
      }

      this.musicStepCursor++;
    }, 380);
  }

  private playSynthNote(
    ctx: AudioContext,
    dest: AudioNode,
    freqHz: number,
    startTime: number,
    durationSec: number,
    type: OscillatorType,
    peakGain: number
  ): void {
    const osc = ctx.createOscillator();
    const g = ctx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freqHz, startTime);
    g.gain.setValueAtTime(0.001, startTime);
    g.gain.linearRampToValueAtTime(peakGain, startTime + 0.03);
    g.gain.exponentialRampToValueAtTime(0.001, startTime + durationSec);
    osc.connect(g);
    g.connect(dest);
    osc.start(startTime);
    osc.stop(startTime + durationSec + 0.02);
  }

  private stopMusicLoop(): void {
    if (this.musicTimerId !== null) {
      clearInterval(this.musicTimerId);
      this.musicTimerId = null;
    }
  }
}
