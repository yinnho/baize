// Single Transparent 2D Canvas Overlay HUD (#hud) — 100% GPU-Resident Low-FFI Canvas2dGpuOp Fast Path!
// Keeps 100% of draw calls on diting_gpu VRAM (ClearAll + instanced Quads + cached glyph Tiles)
// with zero ensure_cpu_synced fallbacks, zero 10.1MB CPU fills, and zero 10.1MB texture uploads.
import { HERO_CLASSES } from "../engine/character.js";
import { SUMMONER_SPELLS, getSkillSpec } from "../gameplay/skills.js";

const MAX_FLOATING_TEXTS = 32;
const MAX_KILL_FEED = 4;
const TAU = Math.PI * 2;

const _projTmp = { x: 0, y: 0, visible: false };
const _visStructures = [];
const _visHeroes = [];
const _visMinions = [];
const _activeKillRows = [];
const _skillSlots = [
  { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
  { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
  { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
  { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
  { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
  { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false },
  { btn: null, sub: "", glyph: "", cdRem: 0, cdMax: 1, accent: "", pressed: false, gold: false }
];

function gpuFillRect(ctx, x, y, w, h) {
  if (!(w > 0.25 && h > 0.25)) return;
  ctx.fillRect(x, y, w, h);
}

function gpuStrokeRect(ctx, x, y, w, h) {
  if (!(w > 0.25 && h > 0.25)) return;
  ctx.strokeRect(x, y, w, h);
}

function gpuFillCircle(ctx, cx, cy, r, fillStyle) {
  if (!(r > 0.5)) return;
  ctx.fillStyle = fillStyle;
  // Pass extra trailing arg (argc=1 / argc=7) so V8 TurboFan bypasses the CPU-only
  // Fast API overloads (argc=0 / argc=5..6) and routes directly into diting's
  // try_defer_path_op -> Canvas2dGpuOp::FillRounded hardware SDF quad fast path.
  ctx.beginPath(0);
  ctx.arc(cx, cy, r, 0, TAU, false, 0);
  ctx.fill();
}

function gpuRingCircle(ctx, cx, cy, r, rimW, rimColor, innerColor) {
  gpuFillCircle(ctx, cx, cy, r, rimColor);
  gpuFillCircle(ctx, cx, cy, Math.max(1, r - rimW), innerColor);
}

function gpuPanel(ctx, x, y, w, h, fillColor, borderColor, lineW) {
  if (!(w > 0.25 && h > 0.25)) return;
  ctx.fillStyle = fillColor;
  ctx.fillRect(x, y, w, h);
  if (borderColor && lineW > 0) {
    ctx.strokeStyle = borderColor;
    ctx.lineWidth = lineW;
    ctx.strokeRect(x, y, w, h);
  }
}

function gpuLineSegment(ctx, x0, y0, x1, y1, thickness, color) {
  const dx = x1 - x0;
  const dy = y1 - y0;
  const len = Math.hypot(dx, dy);
  if (!(len >= 1 && thickness > 0.25)) return;
  ctx.save();
  ctx.translate(x0, y0);
  ctx.rotate(Math.atan2(dy, dx));
  ctx.fillStyle = color;
  ctx.fillRect(0, -thickness * 0.5, len, thickness);
  ctx.restore();
}

export class HudOverlay {
  constructor(hudCanvas, renderer, options = {}) {
    this.canvas = hudCanvas;
    this.ctx = hudCanvas.getContext("2d");
    this.renderer = renderer;
    this.hudScale = options.hudScale || 0.5;
    this._hudLayout = null;
    this._hudLayoutKey = "";

    this.floats = [];
    for (let i = 0; i < MAX_FLOATING_TEXTS; i++) {
      this.floats.push({
        active: false,
        wx: 0, wy: 0, wz: 0,
        sx: 0, sy: 0, alpha: 1,
        text: "",
        color: "#ffffff",
        big: false,
        age: 0,
        dur: 0.78,
        jitterX: 0
      });
    }
    this._floatCursor = 0;

    this.bannerText = "欢迎来到王者峡谷 · 摧毁敌方水晶获胜！";
    this.bannerColor = "#f5d487";
    this.bannerTimer = 2.8;

    this.killFeed = [];
    for (let i = 0; i < MAX_KILL_FEED; i++) {
      this.killFeed.push({ active: false, killer: "", victim: "", allyKill: true, timer: 0 });
    }

    this._lastTelemetrySeq = -1;
    this._telFpsStr = "60";
    this._telP95Str = "16ms";
    this._telDcStr = "18";
    this._telTrisStr = "28k";
    this._telResStr = "2340x1080";
    this._lastClockSec = -1;
    this._cachedClockStr = "00:00";
    this._cachedFontScale = -1;
    this.fonts = {};
    this._btnFontCache = new Map();

    this.resize();
  }

  resize() {
    this.hudScale = this.renderer.width > 1400 ? 0.5 : 1.0;
    this.canvas.width = Math.max(320, Math.round(this.renderer.width * this.hudScale));
    this.canvas.height = Math.max(180, Math.round(this.renderer.height * this.hudScale));
    this._hudLayout = null;
    this._hudLayoutKey = "";
    this._lastTelemetrySeq = -1;
    this._cachedFontScale = -1;
    this._btnFontCache.clear();
  }

  _getHudLayout(input) {
    const W = this.canvas.width;
    const H = this.canvas.height;
    const key = W + "x" + H;
    if (this._hudLayout && this._hudLayoutKey === key) return this._hudLayout;
    this._hudLayoutKey = key;
    this._hudLayout = this.hudScale === 1.0 ? input.layout : input._computeLayout(W, H);
    return this._hudLayout;
  }

  _ensureFonts(s) {
    if (this._cachedFontScale === s) return;
    this._cachedFontScale = s;
    this._btnFontCache.clear();
    this.fonts = {
      f14b: "bold " + Math.round(14 * s) + "px sans-serif",
      f14m: "bold " + Math.round(14 * s) + "px monospace",
      f15: Math.round(15 * s) + "px sans-serif",
      f15b: "bold " + Math.round(15 * s) + "px sans-serif",
      f16b: "bold " + Math.round(16 * s) + "px sans-serif",
      f18b: "bold " + Math.round(18 * s) + "px sans-serif",
      f20b: "bold " + Math.round(20 * s) + "px sans-serif",
      f20m: "bold " + Math.round(20 * s) + "px monospace",
      f21n: "900 " + Math.round(21 * s) + "px sans-serif",
      f24b: "bold " + Math.round(24 * s) + "px sans-serif",
      f27n: "900 " + Math.round(27 * s) + "px sans-serif",
      f28n: "900 " + Math.round(28 * s) + "px sans-serif",
      f62n: "900 " + Math.round(62 * s) + "px sans-serif"
    };
  }

  _getBtnFonts(r) {
    const key = Math.round(r);
    let entry = this._btnFontCache.get(key);
    if (!entry) {
      entry = {
        glyph: "900 " + Math.max(8, Math.round(r * 0.42)) + "px sans-serif",
        sub: "bold " + Math.max(7, Math.round(r * 0.23)) + "px sans-serif",
        cd: "900 " + Math.max(8, Math.round(r * 0.46)) + "px monospace"
      };
      this._btnFontCache.set(key, entry);
    }
    return entry;
  }

  spawnFloatingText(wx, wy, wz, text, color = "#ffffff", big = false) {
    const slot = this.floats[this._floatCursor];
    this._floatCursor = (this._floatCursor + 1) % MAX_FLOATING_TEXTS;
    slot.active = true;
    slot.wx = wx;
    slot.wy = wy;
    slot.wz = wz;
    slot.text = text;
    slot.color = color;
    slot.big = big;
    slot.age = 0;
    slot.dur = big ? 0.88 : 0.70;
    slot.jitterX = ((this._floatCursor % 5) - 2) * 10;
  }

  pushBanner(text, color = "#f5d487", duration = 2.2) {
    this.bannerText = text;
    this.bannerColor = color;
    this.bannerTimer = duration;
  }

  pushKillFeed(killer, victim, allyKill) {
    for (let i = MAX_KILL_FEED - 1; i > 0; i--) {
      const dst = this.killFeed[i];
      const src = this.killFeed[i - 1];
      dst.active = src.active;
      dst.killer = src.killer;
      dst.victim = src.victim;
      dst.allyKill = src.allyKill;
      dst.timer = src.timer;
    }
    const top = this.killFeed[0];
    top.active = true;
    top.killer = killer;
    top.victim = victim;
    top.allyKill = allyKill;
    top.timer = 4.5;
  }

  render(dt, world, input, stats, sfx) {
    const ctx = this.ctx;
    const W = this.canvas.width;
    const H = this.canvas.height;
    if (!(W > 0 && H > 0)) return;
    const L = this._getHudLayout(input);
    const s = L.s;
    this._ensureFonts(s);

    ctx.clearRect(0, 0, W, H);

    this._drawOverheadBars(ctx, world, s);
    this._drawFloatingTexts(ctx, dt, s);
    this._drawMinimap(ctx, world, L.minimap, s);
    this._drawScoreboard(ctx, world, W, s);
    this._drawTopControlsAndTelemetry(ctx, world, input, L, stats, sfx);
    this._drawKillFeed(ctx, dt, L.minimap, s);
    this._drawJoystick(ctx, input, L);
    this._drawSkillWheel(ctx, world, input, L);
    this._drawCenterBanners(ctx, dt, world, W, H, s);
    this._drawOverlays(ctx, world, L, W, H, s);
  }

  _drawOverheadBars(ctx, world, s) {
    const viewerTeam = world.player ? world.player.team : 0;
    const fx = this.renderer.focusX;
    const fz = this.renderer.focusZ;
    const hs = this.hudScale;

    // 1. Batched Damaged Minion Bars (grouped by fillStyle to coalesce GPU quads)
    _visMinions.length = 0;
    const mbw = 46 * s;
    const mbh = 6 * s;
    for (let i = 0; i < world.minions.length; i++) {
      const m = world.minions[i];
      if (!m.alive || m.hp >= m.maxHp) continue;
      if (Math.abs(m.x - fx) > 25.0 || Math.abs(m.z - fz) > 19.0) continue;
      this.renderer.worldToScreen(m.x, m.groundY + (m.airborneY || 0) + 1.55, m.z, _projTmp);
      if (!_projTmp.visible) continue;
      _visMinions.push({
        bx: _projTmp.x * hs - mbw * 0.5,
        by: _projTmp.y * hs,
        w: mbw * Math.max(0, m.hp / m.maxHp),
        team: m.team
      });
    }
    if (_visMinions.length > 0) {
      ctx.fillStyle = "rgba(8, 15, 26, 0.82)";
      for (let i = 0; i < _visMinions.length; i++) {
        const vm = _visMinions[i];
        gpuFillRect(ctx, vm.bx - 1, vm.by - 1, mbw + 2, mbh + 2);
      }
      ctx.fillStyle = "#38bdf8";
      for (let i = 0; i < _visMinions.length; i++) {
        const vm = _visMinions[i];
        if (vm.team === 0) gpuFillRect(ctx, vm.bx, vm.by, vm.w, mbh);
      }
      ctx.fillStyle = "#f43f5e";
      for (let i = 0; i < _visMinions.length; i++) {
        const vm = _visMinions[i];
        if (vm.team === 1) gpuFillRect(ctx, vm.bx, vm.by, vm.w, mbh);
      }
    }

    // 2. Tower & Crystal armored HP bars
    _visStructures.length = 0;
    for (let i = 0; i < world.structures.length; i++) {
      const st = world.structures[i];
      if (!st.alive) continue;
      if (Math.abs(st.x - fx) > 30.0 || Math.abs(st.z - fz) > 24.0) continue;
      const topY = st.kind === "crystal" ? 4.8 : 5.6;
      this.renderer.worldToScreen(st.x, topY, st.z, _projTmp);
      if (!_projTmp.visible) continue;
      const sx = _projTmp.x * hs;
      const sy = _projTmp.y * hs;
      const bw = (st.kind === "crystal" ? 168 : 138) * s;
      const bh = 13 * s;
      const bx = sx - bw * 0.5;
      const by = sy;

      gpuPanel(ctx, bx - 2 * s, by - 2 * s, bw + 4 * s, bh + 4 * s, "rgba(7, 13, 24, 0.90)", "#e8c26a", 1.6 * s);
      ctx.fillStyle = st.team === 0 ? "#22d3ee" : "#fb7185";
      gpuFillRect(ctx, bx, by, bw * Math.max(0, st.hp / st.maxHp), bh);
      _visStructures.push({ name: st.name, x: sx, y: by - 7 * s });
    }

    // 3. Collect visible heroes first so all hero & structure quads draw BEFORE glyph tiles!
    _visHeroes.length = 0;
    for (let i = 0; i < world.heroes.length; i++) {
      const h = world.heroes[i];
      if (!h.alive || !world.isUnitVisibleToTeam(h, viewerTeam)) continue;
      if (!h.isPlayer && (Math.abs(h.x - fx) > 25.0 || Math.abs(h.z - fz) > 19.0)) continue;
      this.renderer.worldToScreen(h.x, h.groundY + h.airborneY + 2.58, h.z, _projTmp);
      if (!_projTmp.visible) continue;

      const cx = _projTmp.x * hs;
      const by = _projTmp.y * hs;
      const bw = (h.isPlayer ? 136 : 118) * s;
      const bh = (h.isPlayer ? 13 : 11) * s;
      const bx = cx - bw * 0.5;
      const badgeS = 24 * s;
      const badgeX = bx - badgeS - 2 * s;
      const badgeY = by + (bh + 3 * s) * 0.5 - badgeS * 0.5;

      _visHeroes.push({
        hero: h,
        cx,
        bx,
        by,
        bw,
        bh,
        hpRatio: Math.max(0, Math.min(1, h.hp / h.maxHp)),
        badgeX,
        badgeY,
        badgeS
      });
    }

    if (_visHeroes.length > 0) {
      // Pass 1: Bar & level badge dark backplates
      ctx.fillStyle = "rgba(7, 13, 23, 0.90)";
      for (let i = 0; i < _visHeroes.length; i++) {
        const v = _visHeroes[i];
        gpuFillRect(ctx, v.bx - 2, v.by - 2, v.bw + 4, v.bh + 6 * s);
        gpuFillRect(ctx, v.badgeX, v.badgeY, v.badgeS, v.badgeS);
      }

      // Pass 2: Mana strips
      ctx.fillStyle = "#3b82f6";
      for (let i = 0; i < _visHeroes.length; i++) {
        const v = _visHeroes[i];
        const mpRatio = Math.max(0, Math.min(1, v.hero.mp / v.hero.maxMp));
        gpuFillRect(ctx, v.bx, v.by + v.bh + 1, v.bw * mpRatio, 3.2 * s);
      }

      // Pass 3: HP fills + badge borders
      ctx.lineWidth = 1.8 * s;
      for (let i = 0; i < _visHeroes.length; i++) {
        const v = _visHeroes[i];
        const h = v.hero;
        const hpCol = h.isPlayer ? "#22c55e" : (h.team === viewerTeam ? "#38bdf8" : "#ef4444");
        const rimCol = h.isPlayer ? "#f5d487" : hpCol;
        ctx.fillStyle = hpCol;
        gpuFillRect(ctx, v.bx, v.by, v.bw * v.hpRatio, v.bh);
        ctx.strokeStyle = rimCol;
        gpuStrokeRect(ctx, v.badgeX, v.badgeY, v.badgeS, v.badgeS);

        if (h.shield > 0) {
          const shW = Math.min(v.bw, (h.shield / h.maxHp) * v.bw);
          const shX = v.bx + Math.max(0, v.bw * v.hpRatio - shW * 0.5);
          ctx.fillStyle = "rgba(248, 250, 252, 0.90)";
          gpuFillRect(ctx, shX, v.by, Math.min(shW, v.bx + v.bw - shX), v.bh);
        }
      }

      // Pass 4: Batched 1000-HP tick dividers (capped to 4 ticks/hero)
      ctx.fillStyle = "rgba(7, 13, 23, 0.72)";
      for (let i = 0; i < _visHeroes.length; i++) {
        const v = _visHeroes[i];
        const stepHp = v.hero.maxHp > 4200 ? 1500 : 1000;
        const ticks = Math.min(4, Math.floor(v.hero.maxHp / stepHp));
        for (let t = 1; t <= ticks; t++) {
          const tx = v.bx + ((t * stepHp) / v.hero.maxHp) * v.bw;
          if (tx < v.bx + v.bw - 2) gpuFillRect(ctx, tx, v.by, 1.5 * s, v.bh * 0.74);
        }
      }
    }

    // 4. Batched overhead text pass (structures + hero levels + hero names)
    if (_visStructures.length > 0) {
      ctx.font = this.fonts.f16b;
      ctx.textAlign = "center";
      ctx.textBaseline = "alphabetic";
      ctx.fillStyle = "#f8fafc";
      for (let i = 0; i < _visStructures.length; i++) {
        const vs = _visStructures[i];
        ctx.fillText(vs.name, vs.x, vs.y);
      }
    }

    if (_visHeroes.length > 0) {
      ctx.font = this.fonts.f14b;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      for (let i = 0; i < _visHeroes.length; i++) {
        const v = _visHeroes[i];
        ctx.fillStyle = "#f8fafc";
        ctx.fillText(String(v.hero.level), v.badgeX + v.badgeS * 0.5, v.badgeY + v.badgeS * 0.5 + 0.5);
        if (v.hero.inBush >= 0) {
          ctx.fillStyle = "#86efac";
          ctx.fillText("隐身", v.cx, v.by - 22 * s);
        }
      }

      ctx.font = this.fonts.f15b;
      ctx.textBaseline = "alphabetic";
      for (let i = 0; i < _visHeroes.length; i++) {
        const v = _visHeroes[i];
        ctx.fillStyle = v.hero.isPlayer ? "#fde68a" : "#e2e8f0";
        ctx.fillText(v.hero.name, v.cx, v.by - 6 * s);
      }
    }
  }

  _drawFloatingTexts(ctx, dt, s) {
    const hs = this.hudScale;
    let anyNormal = false;
    let anyBig = false;

    for (let i = 0; i < MAX_FLOATING_TEXTS; i++) {
      const f = this.floats[i];
      if (!f.active) continue;
      f.age += dt;
      if (f.age >= f.dur) {
        f.active = false;
        continue;
      }
      const t = f.age / f.dur;
      this.renderer.worldToScreen(f.wx, f.wy + t * 1.45, f.wz, _projTmp);
      if (!_projTmp.visible) {
        f.alpha = 0;
        continue;
      }
      f.sx = _projTmp.x * hs + f.jitterX * s;
      f.sy = _projTmp.y * hs;
      f.alpha = t > 0.65 ? Math.max(0.04, (1 - t) / 0.35) : 1.0;
      if (f.big) anyBig = true;
      else anyNormal = true;
    }

    if (!anyNormal && !anyBig) return;

    ctx.textAlign = "center";
    ctx.textBaseline = "middle";

    if (anyNormal) {
      ctx.font = this.fonts.f21n;
      for (let i = 0; i < MAX_FLOATING_TEXTS; i++) {
        const f = this.floats[i];
        if (!f.active || f.big || f.alpha <= 0) continue;
        ctx.globalAlpha = f.alpha;
        ctx.fillStyle = f.color;
        ctx.fillText(f.text, f.sx, f.sy);
      }
    }

    if (anyBig) {
      ctx.font = this.fonts.f27n;
      for (let i = 0; i < MAX_FLOATING_TEXTS; i++) {
        const f = this.floats[i];
        if (!f.active || !f.big || f.alpha <= 0) continue;
        ctx.globalAlpha = f.alpha;
        ctx.fillStyle = f.color;
        ctx.fillText(f.text, f.sx, f.sy);
      }
    }

    ctx.globalAlpha = 1.0;
    ctx.textBaseline = "alphabetic";
  }

  _drawMinimap(ctx, world, mm, s) {
    gpuPanel(ctx, mm.x, mm.y, mm.w, mm.h, "rgba(8, 18, 30, 0.90)", "rgba(232, 194, 106, 0.78)", 2.2 * s);

    const pad = 8 * s;
    const minX = mm.x + pad;
    const maxX = mm.x + mm.w - pad;
    const minY = mm.y + pad;
    const maxY = mm.y + mm.h - pad;

    const toMapX = (wx) => Math.max(minX, Math.min(maxX, mm.x + ((wx + 60) / 120) * mm.w));
    const toMapY = (wz) => Math.max(minY, Math.min(maxY, mm.y + ((wz + 35) / 70) * mm.h));

    gpuLineSegment(
      ctx,
      toMapX(-32 * 0.28),
      toMapY(-31),
      toMapX(32 * 0.28),
      toMapY(31),
      18 * s,
      "rgba(34, 211, 238, 0.28)"
    );

    gpuLineSegment(
      ctx,
      toMapX(-52),
      toMapY(-52 * -0.15),
      toMapX(52),
      toMapY(52 * -0.15),
      14 * s,
      "rgba(148, 163, 184, 0.36)"
    );

    ctx.fillStyle = "rgba(34, 197, 94, 0.54)";
    for (let i = 0; i < world.arena.bushes.length; i++) {
      const b = world.arena.bushes[i];
      gpuFillRect(ctx, toMapX(b.x) - 6 * s, toMapY(b.z) - 6 * s, 12 * s, 12 * s);
    }

    ctx.fillStyle = "#60a5fa";
    for (let i = 0; i < world.minions.length; i++) {
      const m = world.minions[i];
      if (m.alive && m.team === 0) {
        gpuFillRect(ctx, toMapX(m.x) - 2 * s, toMapY(m.z) - 2 * s, 4 * s, 4 * s);
      }
    }
    ctx.fillStyle = "#f87171";
    for (let i = 0; i < world.minions.length; i++) {
      const m = world.minions[i];
      if (m.alive && m.team === 1) {
        gpuFillRect(ctx, toMapX(m.x) - 2 * s, toMapY(m.z) - 2 * s, 4 * s, 4 * s);
      }
    }

    for (let i = 0; i < world.structures.length; i++) {
      const st = world.structures[i];
      if (!st.alive) continue;
      const mx = toMapX(st.x);
      const my = toMapY(st.z);
      const sz = (st.kind === "crystal" ? 13 : 9.5) * s;
      gpuPanel(ctx, mx - sz * 0.5, my - sz * 0.5, sz, sz, st.team === 0 ? "#38e8ff" : "#fb7185", "#f5d487", 1.4 * s);
    }

    const viewerTeam = world.player ? world.player.team : 0;
    for (let i = 0; i < world.heroes.length; i++) {
      const h = world.heroes[i];
      if (!h.alive || !world.isUnitVisibleToTeam(h, viewerTeam)) continue;
      const mx = toMapX(h.x);
      const my = toMapY(h.z);
      if (h.isPlayer) {
        gpuRingCircle(ctx, mx, my, 8.0 * s, 2.2 * s, "#fde68a", "#22c55e");
      } else {
        gpuFillCircle(ctx, mx, my, 5.4 * s, h.team === 0 ? "#38bdf8" : "#ef4444");
      }
    }

    const camW = 34 * (mm.w / 120);
    const camH = 22 * (mm.h / 70);
    const cx = Math.max(mm.x + 2, Math.min(mm.x + mm.w - camW - 2, toMapX(this.renderer.focusX) - camW * 0.5));
    const cy = Math.max(mm.y + 2, Math.min(mm.y + mm.h - camH - 2, toMapY(this.renderer.focusZ) - camH * 0.5));
    ctx.strokeStyle = "rgba(255, 255, 255, 0.78)";
    ctx.lineWidth = 1.5 * s;
    gpuStrokeRect(ctx, cx, cy, camW, camH);
  }

  _drawScoreboard(ctx, world, W, s) {
    const p = world.player;
    const cx = W * 0.44;
    const y = 36 * s;
    const w = 440 * s;
    const h = 62 * s;

    gpuPanel(ctx, cx - w * 0.5, y, w, h, "rgba(8, 16, 28, 0.88)", "rgba(232, 194, 106, 0.62)", 1.8 * s);

    const wholeSec = Math.floor(world.matchTime);
    if (wholeSec !== this._lastClockSec) {
      this._lastClockSec = wholeSec;
      const mins = Math.floor(wholeSec / 60);
      const secs = wholeSec % 60;
      this._cachedClockStr = (mins < 10 ? "0" + mins : mins) + ":" + (secs < 10 ? "0" + secs : secs);
    }

    ctx.textBaseline = "middle";
    const midY = y + h * 0.5;

    ctx.font = this.fonts.f28n;
    ctx.fillStyle = "#38bdf8";
    ctx.textAlign = "right";
    ctx.fillText(String(world.blueKills), cx - 58 * s, midY);

    ctx.fillStyle = "#f43f5e";
    ctx.textAlign = "left";
    ctx.fillText(String(world.redKills), cx + 58 * s, midY);

    ctx.font = this.fonts.f20m;
    ctx.fillStyle = "#f8fafc";
    ctx.textAlign = "center";
    ctx.fillText(this._cachedClockStr, cx, midY);

    if (p) {
      ctx.font = this.fonts.f16b;
      ctx.fillStyle = "#cbd5e1";
      ctx.textAlign = "left";
      ctx.fillText("战绩 " + p.kills + "/" + p.deaths + "/" + p.assists, cx - w * 0.5 + 18 * s, midY);

      ctx.fillStyle = "#fbbf24";
      ctx.textAlign = "right";
      ctx.fillText(p.gold + "G", cx + w * 0.5 - 18 * s, midY);
    }
    ctx.textBaseline = "alphabetic";
  }

  _drawTopControlsAndTelemetry(ctx, world, input, L, stats, sfx) {
    const s = L.s;
    const p = world.player;
    const cls = p ? HERO_CLASSES[p.classId] : HERO_CLASSES.warrior;

    const labels = {
      hero: "英雄:" + cls.role,
      mode: world.teamSize === 10 ? "10v10压测" : "5v5团战",
      quality: this.renderer.qualityScale > 0.9 ? "高清1.0x" : "流畅0.75x",
      mute: sfx.muted ? "静音:开" : "音效:开",
      exit: "退出 ✕"
    };

    const tx = L.W - 555 * s;
    const ty = 108 * s;
    const tw = 520 * s;
    const th = 38 * s;

    // Pass 1: Coalesce all top pill panels + telemetry backplate into 1 Quads batch
    for (let i = 0; i < L.topPills.length; i++) {
      const pill = L.topPills[i];
      const isExit = pill.id === "exit";
      const isStress = pill.id === "mode" && world.teamSize === 10;
      const bg = isExit
        ? "rgba(153, 27, 27, 0.88)"
        : isStress
        ? "rgba(14, 116, 144, 0.90)"
        : "rgba(12, 22, 38, 0.88)";
      const border = isExit ? "rgba(248, 113, 113, 0.78)" : "rgba(232, 194, 106, 0.62)";
      gpuPanel(ctx, pill.x, pill.y, pill.w, pill.h, bg, border, 1.6 * s);
    }
    gpuPanel(ctx, tx, ty, tw, th, "rgba(7, 13, 23, 0.84)", "rgba(56, 189, 248, 0.35)", 1.2 * s);

    // Pass 2: All top pill & telemetry glyph tiles
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.font = this.fonts.f18b;
    ctx.fillStyle = "#f8fafc";
    for (let i = 0; i < L.topPills.length; i++) {
      const pill = L.topPills[i];
      ctx.fillText(labels[pill.id], pill.x + pill.w * 0.5, pill.y + pill.h * 0.5);
    }

    if (stats.seq !== this._lastTelemetrySeq) {
      this._lastTelemetrySeq = stats.seq;
      const resW = Math.round(this.renderer.width * this.renderer.qualityScale);
      const resH = Math.round(this.renderer.height * this.renderer.qualityScale);
      this._telFpsStr = String(Math.round(stats.fps));
      this._telP95Str = Math.round(stats.p95Ms) + "ms";
      this._telDcStr = String(stats.drawCalls);
      this._telTrisStr = Math.round(stats.triangles / 1000) + "k";
      this._telResStr = resW + "x" + resH;
    }

    const midY = ty + th * 0.5;
    ctx.font = this.fonts.f14m;
    ctx.textAlign = "left";
    ctx.fillStyle = "#94a3b8";
    ctx.fillText("FPS:      P95:       DC:     Tris:", tx + 12 * s, midY);
    ctx.fillText(this._telResStr, tx + 388 * s, midY);

    ctx.fillStyle = stats.fps >= 55 ? "#4ade80" : "#fbbf24";
    ctx.fillText(this._telFpsStr, tx + 52 * s, midY);
    ctx.fillText(this._telP95Str, tx + 136 * s, midY);
    ctx.fillText(this._telDcStr, tx + 234 * s, midY);
    ctx.fillText(this._telTrisStr, tx + 328 * s, midY);
    ctx.textBaseline = "alphabetic";
  }

  _drawKillFeed(ctx, dt, mm, s) {
    _activeKillRows.length = 0;
    for (let i = 0; i < MAX_KILL_FEED; i++) {
      const kf = this.killFeed[i];
      if (!kf.active) continue;
      kf.timer -= dt;
      if (kf.timer <= 0) {
        kf.active = false;
        continue;
      }
      _activeKillRows.push(kf);
    }
    if (_activeKillRows.length === 0) return;

    const x = mm.x;
    for (let row = 0; row < _activeKillRows.length; row++) {
      const kf = _activeKillRows[row];
      const y = mm.y + mm.h + 16 * s + row * 34 * s;
      gpuPanel(
        ctx,
        x,
        y,
        250 * s,
        28 * s,
        "rgba(8, 16, 28, 0.82)",
        kf.allyKill ? "rgba(56, 232, 255, 0.45)" : "rgba(251, 113, 133, 0.45)",
        1.2 * s
      );
    }

    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.font = this.fonts.f16b;
    for (let row = 0; row < _activeKillRows.length; row++) {
      const kf = _activeKillRows[row];
      const y = mm.y + mm.h + 16 * s + row * 34 * s;
      ctx.fillStyle = kf.allyKill ? "#38e8ff" : "#fb7185";
      ctx.fillText(kf.killer + " 击杀 " + kf.victim, x + 12 * s, y + 14 * s);
    }
    ctx.textBaseline = "alphabetic";
  }

  _drawJoystick(ctx, input, L) {
    const s = L.s;
    const hs = this.hudScale;
    const ox = input.joyOriginX * hs;
    const oy = input.joyOriginY * hs;
    const cx = input.joyCurX * hs;
    const cy = input.joyCurY * hs;
    const r = L.joyMaxRadius;

    ctx.globalAlpha = input.joyActive ? 0.92 : 0.52;

    const rimCol = input.joyActive ? "rgba(56, 232, 255, 0.85)" : "rgba(232, 194, 106, 0.68)";
    gpuRingCircle(ctx, ox, oy, r, 3 * s, rimCol, "rgba(10, 20, 36, 0.72)");

    if (input.joyActive && (Math.abs(input.joyVecX) > 0.05 || Math.abs(input.joyVecZ) > 0.05)) {
      gpuLineSegment(ctx, ox, oy, cx, cy, 4 * s, "rgba(56, 232, 255, 0.55)");
    }

    gpuRingCircle(
      ctx,
      cx,
      cy,
      38 * s,
      3 * s,
      "#f5d487",
      input.joyActive ? "#38bdf8" : "#cbd5e1"
    );

    ctx.globalAlpha = 1.0;
  }

  _setSkillSlot(idx, btn, sub, glyph, cdRem, cdMax, accent, pressed, gold) {
    const sl = _skillSlots[idx];
    sl.btn = btn;
    sl.sub = sub;
    sl.glyph = glyph;
    sl.cdRem = cdRem;
    sl.cdMax = cdMax;
    sl.accent = accent;
    sl.pressed = pressed;
    sl.gold = gold;
  }

  _drawSkillWheel(ctx, world, input, L) {
    const s = L.s;
    const btns = L.buttons;
    const p = world.player;
    if (!p) return;

    const s1 = getSkillSpec(p.classId, "s1");
    const s2 = getSkillSpec(p.classId, "s2");
    const s3 = getSkillSpec(p.classId, "s3");

    this._setSkillSlot(0, btns.atk, "普攻", "剑", 0, 1, "#f5d487", input.atkHeld, true);
    this._setSkillSlot(
      1,
      btns.s1,
      s1.name,
      "1",
      p.cdS1,
      s1.cd,
      "#38e8ff",
      input.aimState.active && input.aimState.slotKey === "s1",
      false
    );
    this._setSkillSlot(
      2,
      btns.s2,
      s2.name,
      "2",
      p.cdS2,
      s2.cd,
      "#22d3ee",
      input.aimState.active && input.aimState.slotKey === "s2",
      false
    );
    this._setSkillSlot(
      3,
      btns.s3,
      s3.name,
      "大招",
      p.cdS3,
      s3.cd,
      "#f5d487",
      input.aimState.active && input.aimState.slotKey === "s3",
      true
    );
    this._setSkillSlot(
      4,
      btns.flash,
      "闪现",
      "闪",
      p.cdFlash,
      SUMMONER_SPELLS.flash.cd,
      "#facc15",
      input.aimState.active && input.aimState.slotKey === "flash",
      false
    );
    this._setSkillSlot(5, btns.heal, "治疗", "愈", p.cdHeal, SUMMONER_SPELLS.heal.cd, "#4ade80", false, false);
    this._setSkillSlot(6, btns.recall, "回城", "归", p.cdRecall, SUMMONER_SPELLS.recall.cd, "#60a5fa", p.recallChannel > 0, false);

    // Pass 1: Coalesce all 7 buttons' SDF ring circles into 1 instanced GPU Quads draw call!
    let anyCd = false;
    for (let i = 0; i < 7; i++) {
      const sl = _skillSlots[i];
      const btn = sl.btn;
      const r = btn.r * (sl.pressed ? 0.94 : 1.0);
      const rimW = (sl.gold ? 4.2 : 3.0) * s;
      const rimCol = sl.cdRem > 0 ? "rgba(100, 116, 139, 0.78)" : (sl.gold ? "#f5d487" : sl.accent);
      const bgCol = sl.cdRem > 0 ? "#0f1726" : "#0c1a2e";
      if (sl.cdRem > 0) anyCd = true;
      gpuRingCircle(ctx, btn.x, btn.y, r, rimW, rimCol, bgCol);
    }

    // Pass 2: Draw all 7 buttons' main glyph & sub-label tiles
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    for (let i = 0; i < 7; i++) {
      const sl = _skillSlots[i];
      const btn = sl.btn;
      const r = btn.r * (sl.pressed ? 0.94 : 1.0);
      const bf = this._getBtnFonts(btn.r);

      ctx.font = bf.glyph;
      ctx.fillStyle = sl.cdRem > 0 ? "rgba(148, 163, 184, 0.30)" : sl.accent;
      ctx.fillText(sl.glyph, btn.x, btn.y - r * 0.10);

      ctx.font = bf.sub;
      ctx.fillStyle = sl.cdRem > 0 ? "rgba(148, 163, 184, 0.44)" : "#f8fafc";
      ctx.fillText(sl.sub, btn.x, btn.y + r * 0.44);
    }

    // Pass 3: Coalesced cooldown overlay quads + integer countdown numbers
    if (anyCd) {
      for (let i = 0; i < 7; i++) {
        const sl = _skillSlots[i];
        if (!(sl.cdRem > 0)) continue;
        const btn = sl.btn;
        const r = btn.r * (sl.pressed ? 0.94 : 1.0);
        const rimW = (sl.gold ? 4.2 : 3.0) * s;
        const frac = Math.min(1, sl.cdRem / Math.max(0.1, sl.cdMax));
        gpuFillCircle(ctx, btn.x, btn.y, r - rimW, "rgba(5, 10, 20, 0.70)");

        const barW = r * 1.18;
        const barH = Math.max(3.5 * s, r * 0.09);
        const barX = btn.x - barW * 0.5;
        const barY = btn.y + r * 0.32;
        ctx.fillStyle = "rgba(30, 41, 59, 0.90)";
        gpuFillRect(ctx, barX, barY, barW, barH);
        ctx.fillStyle = "#38e8ff";
        gpuFillRect(ctx, barX, barY, barW * (1 - frac), barH);
      }

      ctx.fillStyle = "#f8fafc";
      for (let i = 0; i < 7; i++) {
        const sl = _skillSlots[i];
        if (!(sl.cdRem > 0)) continue;
        const btn = sl.btn;
        const r = btn.r * (sl.pressed ? 0.94 : 1.0);
        const bf = this._getBtnFonts(btn.r);
        ctx.font = bf.cd;
        ctx.fillText(String(Math.ceil(sl.cdRem)), btn.x, btn.y - r * 0.04);
      }
    }
    ctx.textBaseline = "alphabetic";

    if (input.aimState.active) {
      const aim = input.aimState;
      const hs = this.hudScale;
      const abx = aim.btnX * hs;
      const aby = aim.btnY * hs;
      const acx = aim.curX * hs;
      const acy = aim.curY * hs;
      const accent = aim.canceling ? "#ff3b30" : "#38e8ff";

      gpuRingCircle(
        ctx,
        abx,
        aby,
        L.aimPadRadius,
        2.4 * s,
        aim.canceling ? "rgba(255, 59, 48, 0.78)" : "rgba(56, 232, 255, 0.72)",
        "rgba(14, 30, 52, 0.34)"
      );

      gpuLineSegment(
        ctx,
        abx,
        aby,
        acx,
        acy,
        3.2 * s,
        aim.canceling ? "#ff3b30" : "rgba(56, 232, 255, 0.85)"
      );

      gpuFillCircle(ctx, acx, acy, 24 * s, accent);

      const cz = L.cancelZone;
      const czR = cz.r * (aim.canceling ? 1.12 : 1.0);
      gpuRingCircle(
        ctx,
        cz.x,
        cz.y,
        czR,
        3.4 * s,
        aim.canceling ? "#fecaca" : "#ef4444",
        aim.canceling ? "rgba(220, 38, 38, 0.90)" : "rgba(15, 23, 42, 0.86)"
      );

      ctx.font = this.fonts.f20b;
      ctx.fillStyle = "#ffffff";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(aim.canceling ? "松手取消" : "取消施法", cz.x, cz.y);
      ctx.textBaseline = "alphabetic";
    }
  }

  _drawCenterBanners(ctx, dt, world, W, H, s) {
    if (this.bannerTimer > 0) {
      this.bannerTimer = Math.max(0, this.bannerTimer - dt);
      const alpha = Math.min(1, this.bannerTimer * 2.2);
      ctx.globalAlpha = Math.max(0.02, alpha);
      const bw = 620 * s;
      const bh = 58 * s;
      const bx = W * 0.5 - bw * 0.5;
      const by = 148 * s;

      gpuPanel(ctx, bx, by, bw, bh, "rgba(8, 16, 30, 0.90)", this.bannerColor, 2.4 * s);

      ctx.font = this.fonts.f24b;
      ctx.fillStyle = this.bannerColor;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(this.bannerText, W * 0.5, by + bh * 0.5);
      ctx.globalAlpha = 1.0;
      ctx.textBaseline = "alphabetic";
    }

    const p = world.player;
    if (p && p.alive && p.recallChannel > 0) {
      const dur = SUMMONER_SPELLS.recall.channelDur;
      const pct = Math.max(0, Math.min(1, 1 - p.recallChannel / dur));
      const bw = 300 * s;
      const bh = 22 * s;
      const bx = W * 0.5 - bw * 0.5;
      const by = H - 170 * s;
      gpuPanel(ctx, bx, by, bw, bh, "rgba(8, 15, 28, 0.88)", "#38e8ff", 1.5 * s);
      ctx.fillStyle = "#38e8ff";
      gpuFillRect(ctx, bx + 2, by + 2, (bw - 4) * pct, bh - 4);

      ctx.font = this.fonts.f15b;
      ctx.fillStyle = "#ffffff";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("正在回城 " + Math.ceil(p.recallChannel) + "s", W * 0.5, by - 14 * s);
      ctx.textBaseline = "alphabetic";
    }
  }

  _drawOverlays(ctx, world, L, W, H, s) {
    const p = world.player;

    if (p && !p.alive && !world.matchResult) {
      const pw = 360 * s;
      const ph = 72 * s;
      gpuPanel(ctx, W * 0.5 - pw * 0.5, H * 0.24, pw, ph, "rgba(15, 23, 42, 0.90)", "#ef4444", 2.2 * s);

      ctx.font = this.fonts.f24b;
      ctx.fillStyle = "#fca5a5";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("阵亡复活倒计时 · " + Math.ceil(p.respawnTimer) + " 秒", W * 0.5, H * 0.24 + ph * 0.5);
      ctx.textBaseline = "alphabetic";
    }

    if (world.matchResult) {
      const won = world.matchResult === "victory";
      ctx.fillStyle = "rgba(5, 10, 20, 0.74)";
      gpuFillRect(ctx, 0, 0, W, H);

      const cw = 720 * s;
      const ch = 420 * s;
      const cx = W * 0.5 - cw * 0.5;
      const cy = H * 0.5 - ch * 0.5;
      gpuPanel(ctx, cx, cy, cw, ch, "rgba(10, 20, 36, 0.96)", won ? "#f5d487" : "#ef4444", 3.5 * s);

      const rb = L.restartBtn;
      gpuPanel(ctx, rb.x, rb.y, rb.w, rb.h, won ? "#e8c26a" : "#38bdf8", "#ffffff", 2 * s);

      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.font = this.fonts.f62n;
      ctx.fillStyle = won ? "#f5d487" : "#f87171";
      ctx.fillText(won ? "胜 利 VICTORY" : "失 败 DEFEAT", W * 0.5, cy + 96 * s);

      if (p) {
        ctx.font = this.fonts.f24b;
        ctx.fillStyle = "#e2e8f0";
        ctx.fillText(
          p.name + " (LV." + p.level + ")   战绩 " + p.kills + " / " + p.deaths + " / " + p.assists + "   金币 " + p.gold,
          W * 0.5,
          cy + 190 * s
        );
      }

      ctx.font = this.fonts.f20b;
      ctx.fillStyle = "#94a3b8";
      ctx.fillText("总比分  蓝方 " + world.blueKills + " : " + world.redKills + " 红方", W * 0.5, cy + 245 * s);

      ctx.font = this.fonts.f28n;
      ctx.fillStyle = "#0f172a";
      ctx.fillText("再来一局", rb.x + rb.w * 0.5, rb.y + rb.h * 0.5);
      ctx.textBaseline = "alphabetic";
    }
  }
}
