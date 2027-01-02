// Dual-stack low-latency audio engine (Web Audio API 48kHz + Baize host webAudioPlayTone fallback).
// Adheres strictly to WEB-AUDIO-CONTRACT.md (48000 Hz, anti-clipping gain 0.10..0.18, zero pop on exit).
// Uses a fixed 8-channel GainNode voice pool so OscillatorNodes auto-reap without leaking GainNodes.

const VOICE_POOL_SIZE = 8;

const CUES = {
  attack_sword: [{ f0: 420, f1: 145, ms: 72, wave: "triangle", gain: 0.15 }],
  attack_blade: [{ f0: 710, f1: 230, ms: 54, wave: "triangle", gain: 0.14 }],
  attack_bow:   [{ f0: 790, f1: 350, ms: 48, wave: "sine",     gain: 0.12 }],
  attack_magic: [{ f0: 510, f1: 880, ms: 66, wave: "sine",     gain: 0.13 }],
  attack_tank:  [{ f0: 215, f1: 92,  ms: 88, wave: "triangle", gain: 0.16 }],
  hit_soft:     [{ f0: 260, f1: 115, ms: 46, wave: "sine",     gain: 0.11 }],
  hit_crit: [
    { f0: 320, f1: 118, ms: 78, wave: "triangle", gain: 0.16, delay: 0 },
    { f0: 980, f1: 610, ms: 62, wave: "sine",     gain: 0.12, delay: 18 }
  ],
  skill1: [
    { f0: 340, f1: 760, ms: 92,  wave: "triangle", gain: 0.15, delay: 0 },
    { f0: 690, f1: 250, ms: 110, wave: "sine",     gain: 0.13, delay: 44 }
  ],
  skill2_dash: [
    { f0: 255, f1: 640, ms: 82, wave: "sine",     gain: 0.14, delay: 0 },
    { f0: 540, f1: 175, ms: 96, wave: "triangle", gain: 0.15, delay: 52 }
  ],
  ult_starfall: [
    { f0: 185, f1: 540, ms: 135, wave: "triangle", gain: 0.16, delay: 0 },
    { f0: 780, f1: 215, ms: 185, wave: "triangle", gain: 0.17, delay: 125 },
    { f0: 138, f1: 66,  ms: 225, wave: "sine",     gain: 0.17, delay: 155 }
  ],
  flash:  [{ f0: 620, f1: 1340, ms: 84, wave: "sine", gain: 0.14 }],
  heal: [
    { f0: 523.25, f1: 659.25, ms: 88,  wave: "sine", gain: 0.13, delay: 0 },
    { f0: 659.25, f1: 783.99, ms: 125, wave: "sine", gain: 0.13, delay: 72 }
  ],
  recall: [{ f0: 440, f1: 660, ms: 140, wave: "sine", gain: 0.11 }],
  tower_warn: [
    { f0: 880, f1: 880, ms: 68, wave: "triangle", gain: 0.16, delay: 0 },
    { f0: 988, f1: 988, ms: 82, wave: "triangle", gain: 0.16, delay: 90 }
  ],
  tower_shot: [{ f0: 310, f1: 128, ms: 92, wave: "triangle", gain: 0.13 }],
  level_up: [
    { f0: 523.25, f1: 523.25, ms: 62,  wave: "triangle", gain: 0.13, delay: 0 },
    { f0: 659.25, f1: 659.25, ms: 62,  wave: "triangle", gain: 0.13, delay: 62 },
    { f0: 783.99, f1: 1046.5, ms: 135, wave: "sine",     gain: 0.14, delay: 124 }
  ],
  kill_fanfare: [
    { f0: 440,    f1: 554.37, ms: 88,  wave: "triangle", gain: 0.15, delay: 0 },
    { f0: 659.25, f1: 880,    ms: 175, wave: "triangle", gain: 0.16, delay: 84 }
  ],
  victory: [
    { f0: 523.25, f1: 523.25, ms: 105, wave: "triangle", gain: 0.15, delay: 0 },
    { f0: 659.25, f1: 659.25, ms: 105, wave: "triangle", gain: 0.15, delay: 105 },
    { f0: 783.99, f1: 1046.5, ms: 260, wave: "triangle", gain: 0.16, delay: 210 }
  ],
  defeat: [
    { f0: 392,    f1: 349.23, ms: 145, wave: "triangle", gain: 0.15, delay: 0 },
    { f0: 329.63, f1: 220,    ms: 255, wave: "sine",     gain: 0.15, delay: 145 }
  ],
  ui_tap: [{ f0: 640, f1: 780, ms: 32, wave: "sine", gain: 0.10 }]
};

const MIN_INTERVAL_MS = {
  attack_sword: 70,
  attack_blade: 65,
  attack_bow: 65,
  attack_magic: 70,
  attack_tank: 80,
  hit_soft: 55,
  hit_crit: 80,
  tower_shot: 120,
  tower_warn: 450,
  skill1: 90,
  skill2_dash: 90,
  ult_starfall: 160
};

export class SfxEngine {
  constructor() {
    this.muted = false;
    this.blanked = false;
    this.disposed = false;
    this.masterVolume = 0.8;
    this.ctx = null;
    this.masterGain = null;
    this.compressor = null;
    this.voiceGains = [];
    this.voiceCursor = 0;
    this.lastPlayed = Object.create(null);
    this.pendingTimers = [];
    this.playCount = 0;

    this.hasHostTone = Boolean(
      typeof window !== "undefined" &&
      window.baize &&
      typeof window.baize.webAudioPlayTone === "function"
    );

    this._initWebAudio();
  }

  _initWebAudio() {
    if (typeof window === "undefined") return;
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return;
    try {
      this.ctx = new AC({ sampleRate: 48000, latencyHint: "interactive" });
      this.compressor = this.ctx.createDynamicsCompressor();
      this.compressor.threshold.value = -14;
      this.compressor.knee.value = 12;
      this.compressor.ratio.value = 6;
      this.compressor.attack.value = 0.002;
      this.compressor.release.value = 0.09;

      this.masterGain = this.ctx.createGain();
      this.masterGain.gain.value = this.masterVolume;
      this.masterGain.connect(this.compressor);
      this.compressor.connect(this.ctx.destination);

      this.voiceGains = [];
      for (let i = 0; i < VOICE_POOL_SIZE; i++) {
        const g = this.ctx.createGain();
        g.gain.value = 0;
        g.connect(this.masterGain);
        this.voiceGains.push(g);
      }
    } catch (_) {
      this.ctx = null;
      this.masterGain = null;
      this.voiceGains = [];
    }
  }

  getBackendName() {
    if (this.hasHostTone && (!this.ctx || this.ctx.state !== "running")) {
      return "baize-host-tone";
    }
    if (this.ctx) {
      return "webaudio-48k:" + this.ctx.state;
    }
    return this.hasHostTone ? "baize-host-tone" : "silent";
  }

  unlock() {
    if (this.disposed || this.muted || this.blanked) return;
    if (!this.hasHostTone && typeof window !== "undefined" && window.baize && typeof window.baize.webAudioPlayTone === "function") {
      this.hasHostTone = true;
    }
    if (this.ctx && this.ctx.state === "suspended") {
      try {
        const p = this.ctx.resume();
        if (p && typeof p.catch === "function") p.catch(function () {});
      } catch (_) {}
    }
  }

  setMuted(muted) {
    this.muted = Boolean(muted);
    if (this.masterGain && this.ctx) {
      const now = this.ctx.currentTime;
      this.masterGain.gain.cancelScheduledValues(now);
      this.masterGain.gain.setTargetAtTime(this.muted || this.blanked ? 0 : this.masterVolume, now, 0.006);
    }
    if (typeof window !== "undefined" && window.baize && typeof window.baize.webAudioSetMuted === "function") {
      try {
        const p = window.baize.webAudioSetMuted(this.muted || this.blanked);
        if (p && typeof p.catch === "function") p.catch(function () {});
      } catch (_) {}
    }
  }

  toggleMuted() {
    this.setMuted(!this.muted);
    if (!this.muted) this.play("ui_tap");
    return this.muted;
  }

  setBlanked(blanked) {
    this.blanked = Boolean(blanked);
    this.setMuted(this.muted);
    if (this.ctx && !this.disposed) {
      try {
        if (this.blanked && this.ctx.state === "running" && typeof this.ctx.suspend === "function") {
          const p = this.ctx.suspend();
          if (p && typeof p.catch === "function") p.catch(function () {});
        } else if (!this.blanked && !this.muted && this.ctx.state === "suspended" && typeof this.ctx.resume === "function") {
          const p2 = this.ctx.resume();
          if (p2 && typeof p2.catch === "function") p2.catch(function () {});
        }
      } catch (_) {}
    }
  }

  play(cueName, distanceAtten) {
    if (this.disposed || this.muted || this.blanked) return;
    const notes = CUES[cueName];
    if (!notes) return;

    const nowMs = performance.now();
    const minGap = MIN_INTERVAL_MS[cueName] || 35;
    const prev = this.lastPlayed[cueName] || 0;
    if (nowMs - prev < minGap) return;
    this.lastPlayed[cueName] = nowMs;

    const atten = distanceAtten === undefined ? 1 : Math.max(0.22, Math.min(1, distanceAtten));
    if (atten <= 0.23) return;

    this.playCount++;

    // Refresh host check in case preload attached asynchronously
    if (!this.hasHostTone && typeof window !== "undefined" && window.baize && typeof window.baize.webAudioPlayTone === "function") {
      this.hasHostTone = true;
    }

    const useWebAudio = Boolean(
      this.ctx &&
      this.masterGain &&
      this.voiceGains.length === VOICE_POOL_SIZE &&
      this.ctx.state === "running"
    );

    if (useWebAudio) {
      const baseT = this.ctx.currentTime;
      for (let i = 0; i < notes.length; i++) {
        this._scheduleWebAudioNote(notes[i], baseT, atten);
      }
      return;
    }

    // Fallback to Baize low-latency polyphonic host synthesizer (or kick WebAudio resume)
    if (this.ctx && this.ctx.state === "suspended") {
      this.unlock();
    }
    if (this.hasHostTone) {
      for (let i = 0; i < notes.length; i++) {
        const n = notes[i];
        const g = Math.max(0.03, Math.min(0.18, n.gain * atten));
        if (n.delay && n.delay > 0) {
          const tid = setTimeout(() => {
            if (!this.disposed && !this.muted && !this.blanked) {
              this._playHostTone(n.f0, n.f1, n.ms, n.wave, g);
            }
          }, n.delay);
          this.pendingTimers.push(tid);
        } else {
          this._playHostTone(n.f0, n.f1, n.ms, n.wave, g);
        }
      }
    }
  }

  _scheduleWebAudioNote(n, baseT, atten) {
    const ctx = this.ctx;
    if (!ctx || !this.masterGain || this.voiceGains.length === 0) return;
    const t0 = baseT + ((n.delay || 0) * 0.001);
    const dur = Math.max(0.02, n.ms * 0.001);
    const peak = Math.max(0.01, Math.min(0.24, n.gain * 1.25 * atten));

    const env = this.voiceGains[this.voiceCursor & (VOICE_POOL_SIZE - 1)];
    this.voiceCursor = (this.voiceCursor + 1) & 0x3fffffff;

    env.gain.cancelScheduledValues(t0);
    env.gain.setValueAtTime(0.0001, t0);
    env.gain.linearRampToValueAtTime(peak, t0 + Math.min(0.008, dur * 0.25));
    env.gain.exponentialRampToValueAtTime(0.0001, t0 + dur);
    env.gain.setValueAtTime(0, t0 + dur + 0.012);

    const osc = ctx.createOscillator();
    osc.type = n.wave === "triangle" ? "triangle" : "sine";
    osc.frequency.setValueAtTime(Math.max(30, n.f0), t0);
    if (Math.abs(n.f1 - n.f0) > 1) {
      osc.frequency.exponentialRampToValueAtTime(Math.max(30, n.f1), t0 + dur);
    }

    osc.connect(env);
    osc.start(t0);
    osc.stop(t0 + dur + 0.012);
  }

  _playHostTone(f0, f1, durMs, wave, gain) {
    try {
      const p = window.baize.webAudioPlayTone(f0, f1, durMs, wave === "triangle" ? "triangle" : "sine", gain);
      if (p && typeof p.catch === "function") p.catch(function () {});
    } catch (_) {}
  }

  shutdown() {
    this.disposed = true;
    for (let i = 0; i < this.pendingTimers.length; i++) {
      clearTimeout(this.pendingTimers[i]);
    }
    this.pendingTimers.length = 0;
    if (typeof window !== "undefined" && window.baize) {
      try {
        if (typeof window.baize.webAudioSetMuted === "function") {
          const p = window.baize.webAudioSetMuted(true);
          if (p && typeof p.catch === "function") p.catch(function () {});
        }
        if (typeof window.baize.webAudioSetGain === "function") {
          const p2 = window.baize.webAudioSetGain(0);
          if (p2 && typeof p2.catch === "function") p2.catch(function () {});
        }
      } catch (_) {}
    }
    if (this.ctx) {
      try {
        if (this.masterGain) {
          this.masterGain.gain.setValueAtTime(0, this.ctx.currentTime);
        }
        const p = this.ctx.close();
        if (p && typeof p.catch === "function") p.catch(function () {});
      } catch (_) {}
      this.ctx = null;
      this.masterGain = null;
      this.voiceGains = [];
    }
  }
}
