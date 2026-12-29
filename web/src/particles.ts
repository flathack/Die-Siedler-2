/**
 * Instanced WebGL2 Visual Particle System for Die Siedler II HD Remake:
 *  - `0 = woodchips` (`Holzspäne` beim Holzfäller, Sägewerk, Schiffbau & Zimmerer)
 *  - `1 = sparks` (`Schmiedefunken` an Eisenschmelze, Schmiede, Schlosserei, Münzpräge & HQ)
 *  - `2 = stonedust` (`Steinstaub` am Steinbruch, Granitbergwerk, Planierer & Straßenbau)
 *  - `3 = chimneysmoke` (`Kaminrauch` an Bäckerei, Brauerei, Schmelze, Schmiede & HQ)
 *  - `4 = ruinsmoke` (`Ruinenrauch` mit Aschewolken & Funkenflug an abgebrannten Ruinen)
 */

export type S2ParticleCategory =
  | "woodchips"
  | "sparks"
  | "stonedust"
  | "chimneysmoke"
  | "ruinsmoke";

const CATEGORY_TO_ID: Record<S2ParticleCategory, number> = {
  woodchips: 0,
  sparks: 1,
  stonedust: 2,
  chimneysmoke: 3,
  ruinsmoke: 4,
};

/** 9 floats per GPU particle instance: `[worldX, worldY, sizePx, kindId, age01, angleRad, r, g, b]` */
export const PARTICLE_INSTANCE_FLOATS = 9;
const MAX_PARTICLES = 1536;

interface LiveParticle {
  x: number;
  y: number;
  vx: number;
  vy: number;
  gravity: number;
  sizeStart: number;
  sizeEnd: number;
  kindId: number;
  age: number;
  lifetime: number;
  angle: number;
  spin: number;
  r: number;
  g: number;
  b: number;
}

export interface ParticleTelemetry {
  activeParticles: number;
  activeEmitters: number;
  countsByKind: Record<S2ParticleCategory, number>;
}

export class ParticleSystem {
  private particles: LiveParticle[] = [];
  private emitterAccum = new Map<string, number>();
  private lastEmitterCount = 0;
  private rngState = 0x51ed_1510 >>> 0;
  private readonly gpuBuffer = new Float32Array(MAX_PARTICLES * PARTICLE_INSTANCE_FLOATS);

  private nextRand01(): number {
    // Deterministic fast xorshift32 for visual particle jitter (strictly separate from s2-sim!)
    let x = this.rngState;
    x ^= x << 13;
    x ^= x >>> 17;
    x ^= x << 5;
    this.rngState = x >>> 0;
    return (this.rngState & 0xffffff) / 0x1000000;
  }

  private randSigned(): number {
    return this.nextRand01() * 2 - 1;
  }

  public clear(): void {
    this.particles = [];
    this.emitterAccum.clear();
  }

  /** Trigger an immediate visual particle burst at `(worldX, worldY)`. */
  public spawnBurst(
    category: S2ParticleCategory,
    worldX: number,
    worldY: number,
    count = 14
  ): number {
    const kindId = CATEGORY_TO_ID[category];
    let spawned = 0;
    for (let i = 0; i < count; i++) {
      if (this.particles.length >= MAX_PARTICLES) {
        break;
      }
      this.spawnSingle(kindId, worldX, worldY);
      spawned++;
    }
    return spawned;
  }

  private spawnSingle(kindId: number, x: number, y: number): void {
    if (this.particles.length >= MAX_PARTICLES) {
      return;
    }
    if (kindId === 0) {
      // Wood chips: golden-tan splinters arcing up and falling with gravity
      const shade = 0.78 + this.nextRand01() * 0.22;
      this.particles.push({
        x: x + this.randSigned() * 5,
        y: y + this.randSigned() * 3,
        vx: this.randSigned() * 28,
        vy: -24 - this.nextRand01() * 26,
        gravity: 92,
        sizeStart: 3.6 + this.nextRand01() * 2.0,
        sizeEnd: 2.8,
        kindId,
        age: 0,
        lifetime: 0.55 + this.nextRand01() * 0.35,
        angle: this.nextRand01() * Math.PI * 2,
        spin: this.randSigned() * 9.0,
        r: 0.86 * shade,
        g: 0.65 * shade,
        b: 0.34 * shade,
      });
    } else if (kindId === 1) {
      // Forge sparks: bright incandescent yellow-orange embers shooting upward
      const hot = this.nextRand01();
      this.particles.push({
        x: x + this.randSigned() * 4,
        y: y + this.randSigned() * 2,
        vx: this.randSigned() * 24,
        vy: -32 - this.nextRand01() * 34,
        gravity: 55,
        sizeStart: 3.4 + hot * 1.8,
        sizeEnd: 1.2,
        kindId,
        age: 0,
        lifetime: 0.42 + this.nextRand01() * 0.4,
        angle: 0,
        spin: 0,
        r: 1.0,
        g: 0.55 + hot * 0.42,
        b: 0.14 + hot * 0.25,
      });
    } else if (kindId === 2) {
      // Stone dust: billowing chalky grey-beige puffs
      const g = 0.72 + this.nextRand01() * 0.16;
      this.particles.push({
        x: x + this.randSigned() * 7,
        y: y + this.randSigned() * 4,
        vx: this.randSigned() * 14,
        vy: -8 - this.nextRand01() * 10,
        gravity: -3,
        sizeStart: 6.5,
        sizeEnd: 16.5,
        kindId,
        age: 0,
        lifetime: 0.85 + this.nextRand01() * 0.45,
        angle: this.nextRand01() * Math.PI * 2,
        spin: this.randSigned() * 1.4,
        r: g * 1.02,
        g: g * 0.99,
        b: g * 0.92,
      });
    } else if (kindId === 3) {
      // Chimney smoke: warm grey-white rising & drifting smoke curls
      const w = 0.78 + this.nextRand01() * 0.18;
      this.particles.push({
        x: x + this.randSigned() * 2.5,
        y: y + this.randSigned() * 1.5,
        vx: 7 + this.nextRand01() * 6,
        vy: -14 - this.nextRand01() * 7,
        gravity: -2,
        sizeStart: 5.5,
        sizeEnd: 19.0,
        kindId,
        age: 0,
        lifetime: 1.8 + this.nextRand01() * 0.9,
        angle: this.nextRand01() * Math.PI * 2,
        spin: this.randSigned() * 0.9,
        r: w,
        g: w * 0.99,
        b: w * 1.02,
      });
    } else {
      // Ruin smoke: thick dark charcoal plume + occasional glowing ash fleck
      const isEmber = this.nextRand01() < 0.22;
      const dark = 0.22 + this.nextRand01() * 0.12;
      this.particles.push({
        x: x + this.randSigned() * 6,
        y: y + this.randSigned() * 3,
        vx: 5 + this.randSigned() * 5,
        vy: isEmber ? -24 - this.nextRand01() * 14 : -13 - this.nextRand01() * 7,
        gravity: isEmber ? 18 : -1.5,
        sizeStart: isEmber ? 3.2 : 7.5,
        sizeEnd: isEmber ? 1.4 : 22.0,
        kindId: isEmber ? 1 : 4,
        age: 0,
        lifetime: isEmber ? 0.75 : 2.1 + this.nextRand01() * 0.9,
        angle: this.nextRand01() * Math.PI * 2,
        spin: this.randSigned() * 0.8,
        r: isEmber ? 1.0 : dark * 1.08,
        g: isEmber ? 0.42 : dark,
        b: isEmber ? 0.1 : dark * 0.96,
      });
    }
  }

  /**
   * Step particle physics by `dtSec` and emit from world emitter array
   * (`[worldX, worldY, kindId, intensity]` stride 4 from `WasmGameEngine::particle_emitters()`).
   */
  public stepAndBuildBuffer(emitters: Float32Array, dtSec: number): Float32Array {
    const dt = Math.max(0, Math.min(dtSec, 0.15));
    this.lastEmitterCount = Math.floor(emitters.length / 4);

    // Base emission rates (particles/sec) per kindId
    const baseRates = [9.0, 12.0, 6.5, 5.5, 7.5];

    for (let i = 0; i + 3 < emitters.length; i += 4) {
      const ex = emitters[i];
      const ey = emitters[i + 1];
      const kindId = Math.max(0, Math.min(4, Math.round(emitters[i + 2])));
      const intensity = Math.max(0, emitters[i + 3]);
      const key = `${Math.round(ex)}_${Math.round(ey)}_${kindId}`;
      const prev = this.emitterAccum.get(key) ?? this.nextRand01() * 0.85;
      let acc = prev + dt * baseRates[kindId] * intensity;
      let guard = 0;
      while (acc >= 1.0 && guard < 8) {
        this.spawnSingle(kindId, ex, ey);
        acc -= 1.0;
        guard++;
      }
      this.emitterAccum.set(key, acc);
    }

    // Advance & compact alive particles
    let writeIdx = 0;
    for (let i = 0; i < this.particles.length; i++) {
      const p = this.particles[i];
      p.age += dt;
      if (p.age >= p.lifetime) {
        continue;
      }
      p.vy += p.gravity * dt;
      p.x += p.vx * dt;
      p.y += p.vy * dt;
      if (p.kindId >= 3) {
        // Gentle sinusoidal wind curl on rising smoke
        p.x += Math.sin(p.age * 3.4 + p.angle) * 4.5 * dt;
      }
      p.angle += p.spin * dt;
      this.particles[writeIdx++] = p;
    }
    this.particles.length = writeIdx;

    // Pack into GPU Float32Array slice
    const count = Math.min(this.particles.length, MAX_PARTICLES);
    for (let i = 0; i < count; i++) {
      const p = this.particles[i];
      const age01 = Math.max(0, Math.min(1, p.age / p.lifetime));
      const sizePx = p.sizeStart + (p.sizeEnd - p.sizeStart) * age01;
      const o = i * PARTICLE_INSTANCE_FLOATS;
      this.gpuBuffer[o] = p.x;
      this.gpuBuffer[o + 1] = p.y;
      this.gpuBuffer[o + 2] = sizePx;
      this.gpuBuffer[o + 3] = p.kindId;
      this.gpuBuffer[o + 4] = age01;
      this.gpuBuffer[o + 5] = p.angle;
      this.gpuBuffer[o + 6] = p.r;
      this.gpuBuffer[o + 7] = p.g;
      this.gpuBuffer[o + 8] = p.b;
    }

    return this.gpuBuffer.subarray(0, count * PARTICLE_INSTANCE_FLOATS);
  }

  public telemetry(): ParticleTelemetry {
    const countsByKind: Record<S2ParticleCategory, number> = {
      woodchips: 0,
      sparks: 0,
      stonedust: 0,
      chimneysmoke: 0,
      ruinsmoke: 0,
    };
    for (const p of this.particles) {
      if (p.kindId === 0) countsByKind.woodchips++;
      else if (p.kindId === 1) countsByKind.sparks++;
      else if (p.kindId === 2) countsByKind.stonedust++;
      else if (p.kindId === 3) countsByKind.chimneysmoke++;
      else countsByKind.ruinsmoke++;
    }
    return {
      activeParticles: this.particles.length,
      activeEmitters: this.lastEmitterCount,
      countsByKind,
    };
  }
}
