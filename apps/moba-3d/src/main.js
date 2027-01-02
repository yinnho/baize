// 王者峡谷 3D (moba-3d) Main Entry — Baize + Diting 3D Micro-App
// Decoupled 60Hz Fixed-Timestep Simulation + Zero-GC Render Loop + Baize Lifecycle & Telemetry Hooks.
import * as THREE from "../vendor/three.module.min.js";
import { SfxEngine } from "./audio/sfx.js";
import { CanyonArena } from "./engine/arena.js";
import { MobaRenderer } from "./engine/renderer.js";
import { createArenaTextures } from "./engine/textures.js";
import { VfxSystem } from "./engine/vfx.js";
import { CombatWorld } from "./gameplay/combat.js";
import { MultiTouchController } from "./input/multitouch.js";
import { HudOverlay } from "./ui/hud.js";

(function bootstrapMoba3D() {
  const glCanvas = document.getElementById("gl");
  const hudCanvas = document.getElementById("hud");
  if (!glCanvas || !hudCanvas) return;

  const jsErrors = [];
  window.addEventListener("error", (ev) => {
    jsErrors.push(String(ev.message || ev));
  });

  // 1. Initialize Subsystems
  const sfx = new SfxEngine();
  const renderer = new MobaRenderer(glCanvas, { qualityScale: 1.0 });
  const textures = createArenaTextures();
  const arena = new CanyonArena(renderer.scene, textures);
  const vfx = new VfxSystem(renderer.scene, textures);
  const hud = new HudOverlay(hudCanvas, renderer);
  const world = new CombatWorld(renderer.scene, arena, vfx, sfx, hud);

  if (world.player) {
    renderer.snapCameraTo(world.player.x, world.player.z);
  }

  // Pre-warm all GLSL/WGSL/SPIR-V/Vulkan graphics pipelines up front so zero pipeline compiles happen mid-combat!
  (function warmupGpuPipelines() {
    try {
      const fx = renderer.focusX;
      const fz = renderer.focusZ;
      const tinyMat = new THREE.Matrix4().makeScale(0.0001, 0.0001, 0.0001);
      tinyMat.setPosition(fx, 0.2, fz);
      const warmCol = new THREE.Color(0x38e8ff);

      const instMeshes = [
        ...arena.getStructureInstancedMeshes(),
        world.blobShadows.mesh,
        vfx.slashMesh,
        vfx.circleMesh,
        vfx.pillarMesh,
        vfx.ghostMesh,
        vfx.particleMesh,
        vfx.projMesh,
        ...world.minionRenderer.getInstancedMeshes()
      ];
      for (let i = 0; i < instMeshes.length; i++) {
        const im = instMeshes[i];
        if (!im) continue;
        im.setMatrixAt(0, tinyMat);
        im.instanceMatrix.needsUpdate = true;
        if (im.instanceColor) {
          im.setColorAt(0, warmCol);
          im.instanceColor.needsUpdate = true;
        }
        im.count = 1;
      }

      world.heroRenderer.syncRoster(world.heroes);
      vfx.aimGroup.visible = true;
      vfx.aimArrowGroup.visible = true;
      vfx.aimDashGroup.visible = true;
      vfx.aimAoeGroup.visible = true;
      vfx.aimGroup.position.set(fx, 0, fz);
      renderer.scene.updateMatrixWorld(true);

      arena.update(0.001, world.structures, 0, fx, fz);
      renderer.renderer.compile(renderer.scene, renderer.camera);
      renderer.renderFrame();

      // Restore clean match start state
      vfx.aimGroup.position.set(0, 0, 0);
      vfx.aimGroup.visible = false;
      vfx.targetLockRing.visible = false;
      vfx.aimGroup.updateMatrixWorld(true);
      for (let i = 0; i < instMeshes.length; i++) {
        if (instMeshes[i]) instMeshes[i].count = 0;
      }
      arena._bodyStateKey = "";
      world.updateVisuals(0.001, fx, fz, null);
      arena.update(0.001, world.structures, 0, fx, fz);
      renderer.renderFrame();
    } catch (err) {
      jsErrors.push("warmup:" + String((err && err.message) || err));
    }
  })();

  let exiting = false;
  function exitToBaizeDesktop() {
    if (exiting) return;
    exiting = true;
    sfx.shutdown();
    if (typeof window !== "undefined" && window.baize && typeof window.baize.close === "function") {
      try {
        window.baize.close();
      } catch (_) {}
    } else if (typeof window !== "undefined" && window.__ditingHost && typeof window.__ditingHost.close === "function") {
      try {
        window.__ditingHost.close();
      } catch (_) {}
    }
  }

  const input = new MultiTouchController(hudCanvas, renderer, world, hud, sfx, exitToBaizeDesktop);

  // 2. Zero-GC Frame Time Ring Buffer (300 samples = 5 seconds @ 60fps)
  const SAMPLE_CAP = 300;
  const frameSamples = new Float64Array(SAMPLE_CAP);
  const jsSamples = new Float64Array(SAMPLE_CAP);
  const scratchSort = new Float64Array(SAMPLE_CAP);
  let sampleWriteIdx = 0;
  let sampleCount = 0;
  let totalFrames = 0;
  let metricRefreshTimer = 0;
  let hudAccum = 0.06;
  let accumulator = 0;
  let lastWallNow = performance.now();

  const liveStats = {
    seq: 0,
    fps: 60,
    p50Ms: 16.6,
    p95Ms: 16.7,
    jsMs: 2.0,
    dropPct: 0,
    drawCalls: 0,
    triangles: 0
  };

  function resetTelemetryWindow() {
    lastWallNow = performance.now();
    accumulator = 0;
    sampleWriteIdx = 0;
    sampleCount = 0;
    metricRefreshTimer = 0;
  }

  function handleScreenBlankTransition(blanked) {
    const isBlank = Boolean(blanked);
    sfx.setBlanked(isBlank);
    if (!isBlank) {
      resetTelemetryWindow();
      input.hudDirty = true;
    }
  }

  // 3. Baize Host Lifecycle & Screen-Blanking Hooks (guarded for offline diting ui-check)
  window.addEventListener("resize", () => {
    renderer.applyViewportSize();
    hud.resize();
    input.refreshLayout();
    input.hudDirty = true;
  });

  window.addEventListener("baize_screen_power", (ev) => {
    handleScreenBlankTransition(ev && ev.detail && ev.detail.blanked);
  });

  if (window.baize && typeof window.baize.onEvent === "function") {
    window.baize.onEvent((type, payload) => {
      if (type === "screen_power") {
        handleScreenBlankTransition(payload && payload.blanked);
      } else if (type === "collect_stats" && typeof window.__benchStats === "function") {
        if (window.__ditingHost && typeof window.__ditingHost.call === "function") {
          try {
            window.__ditingHost.call("bench_report", window.__benchStats());
          } catch (_) {}
        }
      }
    });
  }

  document.addEventListener("visibilitychange", () => {
    handleScreenBlankTransition(document.hidden);
  });
  window.addEventListener("pagehide", () => sfx.shutdown());
  window.addEventListener("beforeunload", () => sfx.shutdown());

  function recomputeTelemetry() {
    if (sampleCount === 0) return;
    let sum = 0;
    let jsSum = 0;
    let drops = 0;
    for (let i = 0; i < sampleCount; i++) {
      const v = frameSamples[i];
      scratchSort[i] = v;
      sum += v;
      jsSum += jsSamples[i];
      if (v > 20.0) drops++;
    }
    const sub = scratchSort.subarray(0, sampleCount);
    sub.sort();
    liveStats.fps = sum > 0 ? (sampleCount * 1000) / sum : 60;
    liveStats.p50Ms = sub[Math.floor(sampleCount * 0.50)];
    liveStats.p95Ms = sub[Math.floor(sampleCount * 0.95)];
    liveStats.jsMs = jsSum / sampleCount;
    liveStats.dropPct = (drops * 100) / sampleCount;
    liveStats.seq = (liveStats.seq + 1) & 0x3fffffff;
  }

  // 4. Fixed 60Hz Simulation Accumulator + Variable Render Loop (§3.3: dt = 1/60, max 3 steps)
  const FIXED_DT = 1 / 60;

  function frameLoop() {
    if (exiting) return;

    const wallNow = performance.now();
    if (window.__baizeScreenBlanked) {
      lastWallNow = wallNow;
      setTimeout(frameLoop, 250);
      return;
    }

    const rawDtMs = wallNow - lastWallNow;
    lastWallNow = wallNow;
    totalFrames++;

    // Discard initial 8 cold swapchain/compositor warmup frames from steady-state telemetry
    if (totalFrames === 8) {
      sampleWriteIdx = 0;
      sampleCount = 0;
    }

    const frameSec = Math.min(0.1, Math.max(0.001, rawDtMs * 0.001));
    accumulator += frameSec;

    let steps = 0;
    while (accumulator >= FIXED_DT && steps < 3) {
      input.applyToPlayer();
      world.step(FIXED_DT, renderer);
      accumulator -= FIXED_DT;
      steps++;
    }
    if (steps === 3 && accumulator > FIXED_DT) {
      accumulator = 0; // Drop excess lag to prevent spiral of death (§3.3)
    }

    const p = world.player;
    if (p) {
      renderer.updateCamera(p.x, p.z, frameSec);
    }

    const fx = renderer.focusX;
    const fz = renderer.focusZ;
    const lockT = p && p.alive ? world.findPlayerSmartTarget(p.attackRange + 2.8) : null;
    world.updateVisuals(frameSec, fx, fz, lockT);
    arena.update(frameSec, world.structures, p ? p.team : 0, fx, fz);

    if (p) {
      vfx.updateAimIndicator(p, input.aimState, world.matchTime);
    }

    vfx.update(frameSec, world.projectiles);
    const renderInfo = renderer.renderFrame();
    liveStats.drawCalls = renderInfo.calls;
    liveStats.triangles = renderInfo.triangles;

    metricRefreshTimer += frameSec;
    if (metricRefreshTimer >= 0.50) {
      metricRefreshTimer = 0;
      recomputeTelemetry();
    }

    // Immediate HUD flush on discrete touch down/up, 20Hz during continuous drag, 8.3Hz hands-off
    hudAccum += frameSec;
    const touchDragging = Boolean(input.joyActive || input.aimState.active || renderer.panActive || input.atkHeld);
    const hudInterval = touchDragging ? 0.05 : 0.12;
    if (input.hudDirty || hudAccum >= hudInterval) {
      input.hudDirty = false;
      hud.render(hudAccum, world, input, liveStats, sfx);
      hudAccum = 0;
    }

    const jsElapsed = performance.now() - wallNow;
    if (totalFrames > 8 && rawDtMs > 0 && rawDtMs < 500) {
      frameSamples[sampleWriteIdx] = rawDtMs;
      jsSamples[sampleWriteIdx] = jsElapsed;
      sampleWriteIdx = (sampleWriteIdx + 1) % SAMPLE_CAP;
      if (sampleCount < SAMPLE_CAP) sampleCount++;
    }

    // Pace next frame with adaptive delay (~10ms after JS) so diting's SurfaceSession
    // publishes 1:1 with each JS frame on its 16.67ms clock without double-pumping.
    const nextDelay = Math.max(4, Math.min(12, Math.round(12.5 - jsElapsed)));
    setTimeout(frameLoop, nextDelay);
  }

  setTimeout(frameLoop, 1);

  // 5. Public Benchmark & Automated Inspection Hooks
  window.__mobaGame = {
    renderer,
    arena,
    vfx,
    hud,
    world,
    input,
    sfx,
    resetTelemetryWindow,
    exitToBaizeDesktop
  };

  window.__benchStats = function () {
    recomputeTelemetry();
    let aliveHeroes = 0;
    let aliveMinions = 0;
    for (let i = 0; i < world.heroes.length; i++) if (world.heroes[i].alive) aliveHeroes++;
    for (let i = 0; i < world.minions.length; i++) if (world.minions[i].alive) aliveMinions++;
    const mem = renderer.renderer.info.memory;
    return {
      scene: "moba-3d",
      backend: renderer.backendType,
      webgpu_available: MobaRenderer.hasWebGPUSupport(),
      viewport: renderer.width + "x" + renderer.height,
      quality_scale: renderer.qualityScale,
      team_size: world.teamSize,
      frames: totalFrames,
      fps: +liveStats.fps.toFixed(2),
      p50_ms: +liveStats.p50Ms.toFixed(2),
      p95_ms: +liveStats.p95Ms.toFixed(2),
      js_ms: +liveStats.jsMs.toFixed(2),
      drop_rate_pct: +liveStats.dropPct.toFixed(2),
      draw_calls: liveStats.drawCalls,
      triangles: liveStats.triangles,
      geometries: mem.geometries,
      textures: mem.textures,
      heroes_alive: aliveHeroes,
      minions_alive: aliveMinions,
      blue_kills: world.blueKills,
      red_kills: world.redKills,
      max_concurrent_pointers: input.maxConcurrentPointers,
      audio_backend: sfx.getBackendName(),
      audio_plays: sfx.playCount,
      audio_voice_pool: sfx.voiceGains.length,
      js_errors: jsErrors
    };
  };
})();
