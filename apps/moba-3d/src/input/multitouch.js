// True 10-Slot Multi-Touch Controller (PointerEvent.pointerId + Touch.identifier 0..9 + Keyboard/Mouse).
// Strictly isolates:
//   - joyPointerId   (Left floating virtual joystick: 360 deg move, 90px radius, 10% deadzone)
//   - atkPointerId   (Bottom-right Attack button: tap & hold continuous smart-target auto-attack)
//   - skillPointerId (Skill 1/2/3/Flash fan buttons: short-tap auto-cast OR hold-drag 3D directional aiming + upper-right Cancel Cast zone)
//   - viewPointerId  (Upper-right / empty space & minimap camera pan-peek, 0.4s auto-return on release)
import { getSkillSpec } from "../gameplay/skills.js";

export class MultiTouchController {
  constructor(hudCanvas, renderer, world, hud, sfx, onExit) {
    this.canvas = hudCanvas;
    this.renderer = renderer;
    this.world = world;
    this.hud = hud;
    this.sfx = sfx;
    this.onExit = onExit;

    this.uiScale = 1.0;
    this.layout = this._computeLayout(2340, 1080);

    // Active pointer map (tracks up to 10+ simultaneous touch slots without cross-talk)
    this.activePointers = new Map();
    this.maxConcurrentPointers = 0;
    this.hudDirty = true;

    // 1. Left Joystick Slot
    this.joyPointerId = null;
    this.joyActive = false;
    this.joyOriginX = 250;
    this.joyOriginY = 845;
    this.joyCurX = 250;
    this.joyCurY = 845;
    this.joyVecX = 0;
    this.joyVecZ = 0;

    // 2. Basic Attack Slot
    this.atkPointerId = null;
    this.atkHeld = false;

    // 3. Directional Skill Aiming Slot
    this.skillPointerId = null;
    this.aimState = {
      active: false,
      slotKey: "",     // "s1" | "s2" | "s3" | "flash"
      mode: "arrow",   // "arrow" | "dash" | "aoe"
      btnX: 0,
      btnY: 0,
      curX: 0,
      curY: 0,
      startTime: 0,
      maxDragPx: 0,
      dirX: 1,
      dirZ: 0,
      dist: 4,
      maxRange: 9,
      width: 1.2,
      aoeRadius: 3.5,
      canceling: false
    };

    // 4. Camera Pan-Peek Slot
    this.viewPointerId = null;
    this.viewLastX = 0;
    this.viewLastY = 0;
    this.minimapPointerId = null;

    // Desktop Keyboard WASD + J/U/I/O/F/H/B convenience support
    this.keysDown = Object.create(null);

    this.refreshLayout();
    this._bindEvents();
  }

  refreshLayout() {
    const W = this.renderer.width;
    const H = this.renderer.height;
    this.layout = this._computeLayout(W, H);
    if (!this.joyActive) {
      this.joyOriginX = this.layout.joyDefault.x;
      this.joyOriginY = this.layout.joyDefault.y;
      this.joyCurX = this.joyOriginX;
      this.joyCurY = this.joyOriginY;
    }
  }

  _computeLayout(W, H) {
    const s = Math.min(W / 2340, H / 1080);
    this.uiScale = s;

    const atkX = W - 205 * s;
    const atkY = H - 190 * s;

    return {
      W,
      H,
      s,
      joyMaxRadius: 90 * s,
      joyDeadzone: 0.10,
      joyDefault: { x: 255 * s, y: H - 235 * s },
      minimap: { x: 34 * s, y: 36 * s, w: 320 * s, h: 192 * s },
      buttons: {
        atk:    { x: atkX,           y: atkY,           r: 102 * s, label: "普攻" },
        s1:     { x: atkX - 246 * s, y: atkY + 52 * s,  r: 68 * s,  label: "1技能" },
        s2:     { x: atkX - 184 * s, y: atkY - 142 * s, r: 68 * s,  label: "2技能" },
        s3:     { x: atkX + 4 * s,   y: atkY - 246 * s, r: 74 * s,  label: "大招" },
        flash:  { x: atkX - 398 * s, y: H - 102 * s,    r: 48 * s,  label: "闪现" },
        heal:   { x: atkX - 522 * s, y: H - 102 * s,    r: 48 * s,  label: "治疗" },
        recall: { x: atkX - 646 * s, y: H - 102 * s,    r: 48 * s,  label: "回城" }
      },
      cancelZone: {
        x: W - 210 * s,
        y: 250 * s,
        r: 78 * s
      },
      aimPadRadius: 120 * s,
      topPills: [
        { id: "hero",    x: W - 790 * s, y: 40 * s, w: 158 * s, h: 56 * s },
        { id: "mode",    x: W - 618 * s, y: 40 * s, w: 154 * s, h: 56 * s },
        { id: "quality", x: W - 450 * s, y: 40 * s, w: 154 * s, h: 56 * s },
        { id: "mute",    x: W - 282 * s, y: 40 * s, w: 118 * s, h: 56 * s },
        { id: "exit",    x: W - 150 * s, y: 40 * s, w: 114 * s, h: 56 * s }
      ],
      restartBtn: {
        x: W * 0.5 - 160 * s,
        y: H * 0.5 + 110 * s,
        w: 320 * s,
        h: 82 * s
      }
    };
  }

  _bindEvents() {
    const el = this.canvas;
    let usingTouchFallback = false;

    if (typeof window !== "undefined" && "PointerEvent" in window) {
      el.addEventListener("pointerdown", (e) => {
        if (e.preventDefault) e.preventDefault();
        if (el.setPointerCapture) {
          try { el.setPointerCapture(e.pointerId); } catch (_) {}
        }
        const pt = this._clientToCanvas(e.clientX, e.clientY);
        this.handlePointerDown(e.pointerId, pt.x, pt.y);
      }, { passive: false });

      el.addEventListener("pointermove", (e) => {
        if (e.preventDefault) e.preventDefault();
        const pt = this._clientToCanvas(e.clientX, e.clientY);
        this.handlePointerMove(e.pointerId, pt.x, pt.y);
      }, { passive: false });

      const onUp = (e) => {
        if (e.preventDefault) e.preventDefault();
        const pt = this._clientToCanvas(e.clientX, e.clientY);
        this.handlePointerUp(e.pointerId, pt.x, pt.y, e.type === "pointercancel");
      };
      el.addEventListener("pointerup", onUp, { passive: false });
      el.addEventListener("pointercancel", onUp, { passive: false });
    } else {
      // Pure TouchEvent 10-slot identifier fallback + Mouse fallback
      el.addEventListener("touchstart", (e) => {
        usingTouchFallback = true;
        if (e.preventDefault) e.preventDefault();
        for (let i = 0; i < e.changedTouches.length; i++) {
          const t = e.changedTouches[i];
          const pt = this._clientToCanvas(t.clientX, t.clientY);
          this.handlePointerDown(t.identifier, pt.x, pt.y);
        }
      }, { passive: false });

      el.addEventListener("touchmove", (e) => {
        if (e.preventDefault) e.preventDefault();
        for (let i = 0; i < e.changedTouches.length; i++) {
          const t = e.changedTouches[i];
          const pt = this._clientToCanvas(t.clientX, t.clientY);
          this.handlePointerMove(t.identifier, pt.x, pt.y);
        }
      }, { passive: false });

      const onTouchEnd = (e) => {
        if (e.preventDefault) e.preventDefault();
        const canceled = e.type === "touchcancel";
        for (let i = 0; i < e.changedTouches.length; i++) {
          const t = e.changedTouches[i];
          const pt = this._clientToCanvas(t.clientX, t.clientY);
          this.handlePointerUp(t.identifier, pt.x, pt.y, canceled);
        }
      };
      el.addEventListener("touchend", onTouchEnd, { passive: false });
      el.addEventListener("touchcancel", onTouchEnd, { passive: false });

      el.addEventListener("mousedown", (e) => {
        if (usingTouchFallback) return;
        const pt = this._clientToCanvas(e.clientX, e.clientY);
        this.handlePointerDown(99, pt.x, pt.y);
      });
      window.addEventListener("mousemove", (e) => {
        if (usingTouchFallback) return;
        const pt = this._clientToCanvas(e.clientX, e.clientY);
        this.handlePointerMove(99, pt.x, pt.y);
      });
      window.addEventListener("mouseup", (e) => {
        if (usingTouchFallback) return;
        const pt = this._clientToCanvas(e.clientX, e.clientY);
        this.handlePointerUp(99, pt.x, pt.y, false);
      });
    }

    // Desktop keyboard controls for quick keyboard+mouse testing
    if (typeof window !== "undefined") {
      window.addEventListener("keydown", (e) => {
        const k = (e.key || "").toLowerCase();
        this.keysDown[k] = true;
        this.sfx.unlock();
        const p = this.world.player;
        if (!p) return;
        if (k === "j" || k === " ") this.world.performBasicAttack(p, null);
        else if (k === "u" || k === "1") this.world.castSkill(p, "s1", 0, 0, 0);
        else if (k === "i" || k === "2") this.world.castSkill(p, "s2", 0, 0, 0);
        else if (k === "o" || k === "3") this.world.castSkill(p, "s3", 0, 0, 0);
        else if (k === "f") this.world.castFlash(p, this.joyVecX, this.joyVecZ);
        else if (k === "h") this.world.castHeal(p);
        else if (k === "b") this.world.startRecall(p);
      });
      window.addEventListener("keyup", (e) => {
        const k = (e.key || "").toLowerCase();
        this.keysDown[k] = false;
      });
    }
  }

  _clientToCanvas(cx, cy) {
    const rect = this.canvas.getBoundingClientRect();
    const scaleX = rect.width > 0 ? this.renderer.width / rect.width : 1;
    const scaleY = rect.height > 0 ? this.renderer.height / rect.height : 1;
    return {
      x: (cx - rect.left) * scaleX,
      y: (cy - rect.top) * scaleY
    };
  }

  handlePointerDown(pid, x, y) {
    this.hudDirty = true;
    this.sfx.unlock();
    this.activePointers.set(pid, { x, y });
    if (this.activePointers.size > this.maxConcurrentPointers) {
      this.maxConcurrentPointers = this.activePointers.size;
    }

    const L = this.layout;
    const p = this.world.player;

    // 0. Settlement Restart Button when match ended
    if (this.world.matchResult) {
      const rb = L.restartBtn;
      if (x >= rb.x && x <= rb.x + rb.w && y >= rb.y && y <= rb.y + rb.h) {
        this.sfx.play("ui_tap");
        this.world.initMatch(this.world.teamSize);
        return;
      }
    }

    // 1. Top Control Pills
    for (let i = 0; i < L.topPills.length; i++) {
      const pill = L.topPills[i];
      if (x >= pill.x && x <= pill.x + pill.w && y >= pill.y && y <= pill.y + pill.h) {
        this._triggerTopPill(pill.id);
        return;
      }
    }

    // 2. Top-Left Minimap Tap-to-Peek Camera
    const mm = L.minimap;
    if (x >= mm.x && x <= mm.x + mm.w && y >= mm.y && y <= mm.y + mm.h) {
      this.minimapPointerId = pid;
      this.renderer.beginPan();
      this._peekMinimapAt(x, y);
      return;
    }

    // 3. Right-hand Combat Buttons (Attack, Skill 1/2/3, Flash, Heal, Recall)
    const btns = L.buttons;
    if (hitCircle(x, y, btns.atk, 1.08) && this.atkPointerId === null) {
      this.atkPointerId = pid;
      this.atkHeld = true;
      if (p && p.alive) this.world.performBasicAttack(p, null);
      return;
    }

    if (hitCircle(x, y, btns.heal, 1.15)) {
      if (p && p.alive) this.world.castHeal(p);
      return;
    }

    if (hitCircle(x, y, btns.recall, 1.15)) {
      if (p && p.alive) this.world.startRecall(p);
      return;
    }

    if (this.skillPointerId === null && p && p.alive) {
      if (hitCircle(x, y, btns.s1, 1.12) && p.cdS1 <= 0) {
        this._beginSkillAim(pid, "s1", btns.s1, x, y);
        return;
      }
      if (hitCircle(x, y, btns.s2, 1.12) && p.cdS2 <= 0) {
        this._beginSkillAim(pid, "s2", btns.s2, x, y);
        return;
      }
      if (hitCircle(x, y, btns.s3, 1.12) && p.cdS3 <= 0) {
        this._beginSkillAim(pid, "s3", btns.s3, x, y);
        return;
      }
      if (hitCircle(x, y, btns.flash, 1.15) && p.cdFlash <= 0) {
        this._beginSkillAim(pid, "flash", btns.flash, x, y);
        return;
      }
    }

    // 4. Left Half Screen: Floating Virtual Joystick (§3.1: x < 0.45 * W)
    if (x < L.W * 0.45 && this.joyPointerId === null) {
      const margin = 135 * L.s;
      this.joyPointerId = pid;
      this.joyActive = true;
      this.joyOriginX = Math.max(margin, Math.min(L.W * 0.42, x));
      this.joyOriginY = Math.max(mm.y + mm.h + 70 * L.s, Math.min(L.H - margin, y));
      this.joyCurX = x;
      this.joyCurY = y;
      this._updateJoystickVector();
      return;
    }

    // 5. Remaining Upper-Right / Center Area: Temporary Battlefield Camera Pan (§2.2)
    if (this.viewPointerId === null) {
      this.viewPointerId = pid;
      this.viewLastX = x;
      this.viewLastY = y;
      this.renderer.beginPan();
    }
  }

  handlePointerMove(pid, x, y) {
    if (this.activePointers.has(pid)) {
      const entry = this.activePointers.get(pid);
      entry.x = x;
      entry.y = y;
    }

    if (pid === this.joyPointerId) {
      const maxR = this.layout.joyMaxRadius;
      const dx = x - this.joyOriginX;
      const dy = y - this.joyOriginY;
      const dist = Math.hypot(dx, dy);
      if (dist > maxR) {
        this.joyCurX = this.joyOriginX + (dx / dist) * maxR;
        this.joyCurY = this.joyOriginY + (dy / dist) * maxR;
      } else {
        this.joyCurX = x;
        this.joyCurY = y;
      }
      this._updateJoystickVector();
      return;
    }

    if (pid === this.skillPointerId && this.aimState.active) {
      this._updateSkillAim(x, y);
      return;
    }

    if (pid === this.minimapPointerId) {
      this._peekMinimapAt(x, y);
      return;
    }

    if (pid === this.viewPointerId) {
      const dx = x - this.viewLastX;
      const dy = y - this.viewLastY;
      this.viewLastX = x;
      this.viewLastY = y;
      this.renderer.addPanDelta(dx, dy);
    }
  }

  handlePointerUp(pid, x, y, isCancel) {
    this.hudDirty = true;
    this.activePointers.delete(pid);

    if (pid === this.joyPointerId) {
      this.joyPointerId = null;
      this.joyActive = false;
      this.joyVecX = 0;
      this.joyVecZ = 0;
      this.joyOriginX = this.layout.joyDefault.x;
      this.joyOriginY = this.layout.joyDefault.y;
      this.joyCurX = this.joyOriginX;
      this.joyCurY = this.joyOriginY;
      return;
    }

    if (pid === this.atkPointerId) {
      this.atkPointerId = null;
      this.atkHeld = false;
      return;
    }

    if (pid === this.skillPointerId) {
      this.skillPointerId = null;
      if (this.aimState.active) {
        this._updateSkillAim(x, y);
        const shouldCancel = isCancel || this.aimState.canceling;
        const p = this.world.player;
        if (!shouldCancel && p && p.alive) {
          const isShortTap =
            performance.now() - this.aimState.startTime < 195 &&
            this.aimState.maxDragPx < 20 * this.uiScale;

          if (this.aimState.slotKey === "flash") {
            if (isShortTap) {
              this.world.castFlash(p, this.joyVecX, this.joyVecZ);
            } else {
              this.world.castFlash(p, this.aimState.dirX, this.aimState.dirZ);
            }
          } else if (isShortTap) {
            // Short tap: auto-aim toward nearest enemy hero (§3.2)
            this.world.castSkill(p, this.aimState.slotKey, 0, 0, 0);
          } else {
            // Directional release along dragged 3D ground indicator!
            this.world.castSkill(
              p,
              this.aimState.slotKey,
              this.aimState.dirX,
              this.aimState.dirZ,
              this.aimState.dist
            );
          }
        }
        this.aimState.active = false;
        this.aimState.canceling = false;
      }
      return;
    }

    if (pid === this.minimapPointerId) {
      this.minimapPointerId = null;
      this.renderer.endPan();
      return;
    }

    if (pid === this.viewPointerId) {
      this.viewPointerId = null;
      this.renderer.endPan();
    }
  }

  _beginSkillAim(pid, slotKey, btn, x, y) {
    const p = this.world.player;
    this.skillPointerId = pid;
    const aim = this.aimState;
    aim.active = true;
    aim.slotKey = slotKey;
    aim.btnX = btn.x;
    aim.btnY = btn.y;
    aim.curX = x;
    aim.curY = y;
    aim.startTime = performance.now();
    aim.maxDragPx = 0;
    aim.canceling = false;

    if (slotKey === "flash") {
      aim.mode = "dash";
      aim.maxRange = 6.2;
      aim.aoeRadius = 1.4;
      aim.width = 1.0;
    } else {
      const spec = getSkillSpec(p.classId, slotKey);
      aim.mode = spec.aimMode;
      aim.maxRange = spec.maxRange;
      aim.width = spec.width || 1.25;
      aim.aoeRadius = spec.aoeRadius || 3.2;
    }

    // Initialize default aim toward best visible enemy hero so indicator points meaningfully right away
    const autoT = this.world.findBestVisibleEnemyHero(p, aim.maxRange + 2.0);
    if (autoT) {
      const dx = autoT.x - p.x;
      const dz = autoT.z - p.z;
      const dl = Math.hypot(dx, dz) || 1;
      aim.dirX = dx / dl;
      aim.dirZ = dz / dl;
      aim.dist = Math.min(aim.maxRange, dl);
    } else {
      aim.dirX = Math.sin(p.facing);
      aim.dirZ = Math.cos(p.facing);
      aim.dist = aim.maxRange * 0.78;
    }
  }

  _updateSkillAim(x, y) {
    const aim = this.aimState;
    aim.curX = x;
    aim.curY = y;

    const dx = x - aim.btnX;
    const dy = y - aim.btnY;
    const dragPx = Math.hypot(dx, dy);
    if (dragPx > aim.maxDragPx) aim.maxDragPx = dragPx;

    // Check Cancel Cast Zone in upper-right (§3.2)
    const cz = this.layout.cancelZone;
    aim.canceling = Math.hypot(x - cz.x, y - cz.y) <= cz.r * 1.12;

    if (dragPx > 14 * this.uiScale) {
      aim.dirX = dx / dragPx;
      aim.dirZ = dy / dragPx;
      const norm = Math.min(1, dragPx / this.layout.aimPadRadius);
      aim.dist = Math.max(1.2, norm * aim.maxRange);
    }
  }

  _updateJoystickVector() {
    const maxR = this.layout.joyMaxRadius;
    const dx = (this.joyCurX - this.joyOriginX) / maxR;
    const dy = (this.joyCurY - this.joyOriginY) / maxR;
    const mag = Math.min(1, Math.hypot(dx, dy));
    if (mag <= this.layout.joyDeadzone) {
      this.joyVecX = 0;
      this.joyVecZ = 0;
    } else {
      const eff = (mag - this.layout.joyDeadzone) / (1 - this.layout.joyDeadzone);
      const inv = 1 / (Math.hypot(dx, dy) || 1);
      this.joyVecX = dx * inv * eff;
      this.joyVecZ = dy * inv * eff;
    }
  }

  _peekMinimapAt(sx, sy) {
    const mm = this.layout.minimap;
    const u = Math.max(0, Math.min(1, (sx - mm.x) / mm.w));
    const v = Math.max(0, Math.min(1, (sy - mm.y) / mm.h));
    const wx = (u - 0.5) * 118;
    const wz = (v - 0.5) * 66;
    const p = this.world.player;
    if (p) {
      this.renderer.panOffsetX = wx - p.x;
      this.renderer.panOffsetZ = wz - p.z;
    }
  }

  _triggerTopPill(id) {
    this.hudDirty = true;
    this.sfx.play("ui_tap");
    if (id === "hero") {
      this.world.cyclePlayerClass();
    } else if (id === "mode") {
      this.world.toggleStressMode();
    } else if (id === "quality") {
      const q = this.renderer.toggleQuality();
      this.hud.pushBanner(q > 0.9 ? "画质：高清 1.0x (原生物理分辨率)" : "画质：流畅 0.75x (团战满帧优先)", "#38e8ff", 1.5);
    } else if (id === "mute") {
      this.sfx.toggleMuted();
    } else if (id === "exit") {
      if (this.onExit) this.onExit();
    }
  }

  /**
   * Called once per simulation tick to feed joystick/keyboard movement & held basic-attack to player hero.
   */
  applyToPlayer() {
    const p = this.world.player;
    if (!p || !p.alive) return;

    let mx = this.joyVecX;
    let mz = this.joyVecZ;

    // Merge optional desktop WASD / Arrow keys if joystick is idle
    if (!this.joyActive) {
      let kx = 0;
      let kz = 0;
      if (this.keysDown["a"] || this.keysDown["arrowleft"]) kx -= 1;
      if (this.keysDown["d"] || this.keysDown["arrowright"]) kx += 1;
      if (this.keysDown["w"] || this.keysDown["arrowup"]) kz -= 1;
      if (this.keysDown["s"] || this.keysDown["arrowdown"]) kz += 1;
      const kl = Math.hypot(kx, kz);
      if (kl > 0) {
        mx = kx / kl;
        mz = kz / kl;
      }
    }

    p.moveInputX = mx;
    p.moveInputZ = mz;

    if (this.atkHeld || this.keysDown["j"] || this.keysDown[" "]) {
      this.world.performBasicAttack(p, null);
    }
  }
}

function hitCircle(x, y, c, pad = 1.0) {
  const dx = x - c.x;
  const dy = y - c.y;
  const r = c.r * pad;
  return dx * dx + dy * dy <= r * r;
}
