// Three.js WebGL2 / WebGPU-ready renderer & MOBA oblique 45-50 deg camera controller.
// Enforces Pixel 5 Adreno 620 Iron Law: setPixelRatio(qualityScale) with ZERO devicePixelRatio>=2 inflation.
import * as THREE from "../../vendor/three.module.min.js";

const _rayOrigin = new THREE.Vector3();
const _rayDir = new THREE.Vector3();
const _projVec = new THREE.Vector3();

export class MobaRenderer {
  constructor(glCanvas, options = {}) {
    this.canvas = glCanvas;
    this.qualityScale = options.qualityScale || 1.0; // 1.0 = HD (2340x1080), 0.75 = Smooth (1755x810)
    this.width = 2340;
    this.height = 1080;
    this.backendType = "webgl2";

    // Prefer explicit WebGL2 context (with reserved async WebGPU adapter hook)
    let gl = null;
    try {
      gl = glCanvas.getContext("webgl2", {
        alpha: false,
        antialias: false,
        depth: true,
        stencil: false,
        powerPreference: "high-performance",
        preserveDrawingBuffer: false
      });
    } catch (_) {
      gl = null;
    }

    this.renderer = new THREE.WebGLRenderer({
      canvas: glCanvas,
      context: gl || undefined,
      alpha: false,
      antialias: false,
      powerPreference: "high-performance"
    });
    if (!this.renderer.capabilities.isWebGL2) {
      this.backendType = "webgl1";
    }

    // Custom Honor-of-Kings shaders in shaders.js embed stylized filmic tone mapping directly,
    // avoiding Three.js ACES post-chunk overhead and extra shadowMap render passes (§4 Blob Shadow path).
    this.renderer.outputColorSpace = THREE.SRGBColorSpace;
    this.renderer.toneMapping = THREE.NoToneMapping;
    this.renderer.shadowMap.enabled = false;
    this.renderer.info.autoReset = false;

    this.scene = new THREE.Scene();
    this.scene.background = new THREE.Color(0x0b1624);
    this.scene.matrixWorldAutoUpdate = false;

    // Standard Honor-of-Kings oblique perspective camera (§2.2)
    this.camera = new THREE.PerspectiveCamera(38, 2340 / 1080, 1, 260);
    this.camOffsetX = 0;
    this.camOffsetY = 26;
    this.camOffsetZ = 22;

    this.focusX = -38;
    this.focusZ = 6;
    this.panOffsetX = 0;
    this.panOffsetZ = 0;
    this.panActive = false;
    this.panReleaseTimer = 0;

    this.shakeTime = 0;
    this.shakeDuration = 0.15;
    this.shakeIntensity = 0;
    this._clock = 0;

    this.applyViewportSize();
    this.snapCameraTo(this.focusX, this.focusZ);
  }

  /**
   * Reserved WebGPU upgrade interface per §2.1: probes navigator.gpu availability
   * so Diting WebGPU backend can attach WebGPURenderer when enabled.
   */
  static hasWebGPUSupport() {
    return typeof navigator !== "undefined" && Boolean(navigator.gpu);
  }

  readViewportDimensions() {
    if (typeof window !== "undefined") {
      const iw = window.innerWidth || 0;
      const ih = window.innerHeight || 0;
      if (iw >= 320 && ih >= 240) {
        return { width: iw, height: ih };
      }
      if (window.baize && window.baize.display && window.baize.display.width > 0) {
        return {
          width: window.baize.display.width,
          height: window.baize.display.height
        };
      }
    }
    return { width: 2340, height: 1080 };
  }

  applyViewportSize() {
    const dim = this.readViewportDimensions();
    this.width = Math.max(320, Math.round(dim.width));
    this.height = Math.max(240, Math.round(dim.height));
    // IRON LAW (§1.2): viewport is already physical pixels (2340x1080) with baize-viewport=raw;
    // NEVER multiply by window.devicePixelRatio!
    this.renderer.setPixelRatio(this.qualityScale);
    this.renderer.setSize(this.width, this.height, false);
    this.camera.aspect = this.width / this.height;
    this.camera.updateProjectionMatrix();
  }

  setQualityScale(scale) {
    this.qualityScale = scale <= 0.8 ? 0.75 : 1.0;
    this.applyViewportSize();
    return this.qualityScale;
  }

  toggleQuality() {
    return this.setQualityScale(this.qualityScale > 0.9 ? 0.75 : 1.0);
  }

  snapCameraTo(x, z) {
    this.focusX = x;
    this.focusZ = z;
    this.camera.position.set(x + this.camOffsetX, this.camOffsetY, z + this.camOffsetZ);
    this.camera.lookAt(x, 0, z - 2);
    this.camera.updateMatrixWorld(true);
  }

  triggerShake(intensity = 0.55, duration = 0.15) {
    this.shakeIntensity = Math.max(this.shakeIntensity, intensity);
    this.shakeDuration = Math.max(0.05, duration);
    this.shakeTime = this.shakeDuration;
  }

  beginPan() {
    this.panActive = true;
  }

  addPanDelta(screenDx, screenDz) {
    const worldPerPx = 0.045;
    this.panOffsetX = Math.max(-36, Math.min(36, this.panOffsetX - screenDx * worldPerPx));
    this.panOffsetZ = Math.max(-22, Math.min(22, this.panOffsetZ - screenDz * worldPerPx));
  }

  endPan() {
    this.panActive = false;
    this.panReleaseTimer = 0.4;
  }

  updateCamera(targetX, targetZ, dt) {
    this._clock += dt;

    // Return panned camera smoothly to protagonist within 0.4s (§2.2)
    if (!this.panActive && (Math.abs(this.panOffsetX) > 0.001 || Math.abs(this.panOffsetZ) > 0.001)) {
      const returnAlpha = 1 - Math.exp(-10.5 * dt);
      this.panOffsetX += (0 - this.panOffsetX) * returnAlpha;
      this.panOffsetZ += (0 - this.panOffsetZ) * returnAlpha;
      if (Math.abs(this.panOffsetX) < 0.01) this.panOffsetX = 0;
      if (Math.abs(this.panOffsetZ) < 0.01) this.panOffsetZ = 0;
    }

    const goalX = Math.max(-54, Math.min(54, targetX + this.panOffsetX));
    const goalZ = Math.max(-26, Math.min(26, targetZ + this.panOffsetZ));

    // Exponential damping follow: 1 - exp(-8 * dt) (§2.2)
    const followAlpha = 1 - Math.exp(-8 * dt);
    this.focusX += (goalX - this.focusX) * followAlpha;
    this.focusZ += (goalZ - this.focusZ) * followAlpha;

    let shakeX = 0;
    let shakeY = 0;
    let shakeZ = 0;
    if (this.shakeTime > 0) {
      this.shakeTime = Math.max(0, this.shakeTime - dt);
      const decay = this.shakeTime / this.shakeDuration;
      const amp = this.shakeIntensity * decay * decay;
      shakeX = Math.sin(this._clock * 78) * amp;
      shakeY = Math.cos(this._clock * 94) * amp * 0.55;
      shakeZ = Math.sin(this._clock * 65 + 1.3) * amp * 0.75;
      if (this.shakeTime === 0) this.shakeIntensity = 0;
    }

    this.camera.position.set(
      this.focusX + this.camOffsetX + shakeX,
      this.camOffsetY + shakeY,
      this.focusZ + this.camOffsetZ + shakeZ
    );
    this.camera.lookAt(this.focusX + shakeX * 0.35, 0, this.focusZ - 2 + shakeZ * 0.35);
    this.camera.updateMatrixWorld(true);
  }

  /**
   * Project 3D world position (x, y, z) to 2D HUD canvas pixel coordinates without heap allocation.
   * Writes into `out = { x, y, visible }`.
   */
  worldToScreen(wx, wy, wz, out) {
    _projVec.set(wx, wy, wz).project(this.camera);
    out.visible = _projVec.z >= -1 && _projVec.z <= 1;
    out.x = (_projVec.x * 0.5 + 0.5) * this.width;
    out.y = (-_projVec.y * 0.5 + 0.5) * this.height;
    return out;
  }

  /**
   * Intersect screen pixel (sx, sy) with horizontal plane y = planeY into `out = { x, z }`.
   */
  screenToGround(sx, sy, planeY, out) {
    const ndcX = (sx / this.width) * 2 - 1;
    const ndcY = -(sy / this.height) * 2 + 1;
    _rayOrigin.setFromMatrixPosition(this.camera.matrixWorld);
    _rayDir.set(ndcX, ndcY, 0.5).unproject(this.camera).sub(_rayOrigin).normalize();
    if (Math.abs(_rayDir.y) < 1e-4) {
      out.x = this.focusX;
      out.z = this.focusZ;
      return out;
    }
    const t = (planeY - _rayOrigin.y) / _rayDir.y;
    out.x = _rayOrigin.x + _rayDir.x * t;
    out.z = _rayOrigin.z + _rayDir.z * t;
    return out;
  }

  renderFrame() {
    this.renderer.info.reset();
    this.renderer.render(this.scene, this.camera);
    return this.renderer.info.render;
  }
}
