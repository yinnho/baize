// Zero-GC Object-Pooled 3D VFX & Directional Skill Aiming Indicators (InstancedMesh batched).
// Covers: 3D crescent blade slashes, flying sword waves/orbs/arrows/tower shots, rotating Bagua magic arrays,
// celestial starfall light pillars, 3D translucent dash afterimages, impact particle sparks,
// and Honor-of-Kings 3D ground skill indicators (directional arrow / dash ring + dashed line / AoE target circle).
import * as THREE from "../../vendor/three.module.min.js";
import { mergeGeometries, tagColoredPart } from "./geom_utils.js";
import { createVfxPackedInstancedMaterial } from "./shaders.js";

// Right-sized pools keep WebGL2 TypedArray bufferSubData FFI transfers < 2 KB per active pool!
const MAX_SLASHES = 18;
const MAX_CIRCLES = 10;
const MAX_PILLARS = 18;
const MAX_GHOSTS = 12;
const MAX_PARTICLES = 68;
const MAX_PROJ_VIS = 36;

const _mat = new THREE.Matrix4();
const _pos = new THREE.Vector3();
const _quat = new THREE.Quaternion();
const _scale = new THREE.Vector3();
const _euler = new THREE.Euler();
const _col = new THREE.Color();

function syncInstancedPool(mesh, activeCount) {
  if (activeCount <= 0) {
    if (mesh.count !== 0) mesh.count = 0;
    return;
  }
  mesh.count = activeCount;
  const matAttr = mesh.instanceMatrix;
  if (typeof matAttr.clearUpdateRanges === "function") {
    matAttr.clearUpdateRanges();
    matAttr.addUpdateRange(0, activeCount * 16);
  }
  matAttr.needsUpdate = true;
}

function packColorIntoMat(mat, col) {
  mat.elements[3] = col.r;
  mat.elements[7] = col.g;
  mat.elements[11] = col.b;
}

export class VfxSystem {
  constructor(scene, textures) {
    this.scene = scene;
    this.textures = textures;
    this.root = new THREE.Group();
    this.scene.add(this.root);

    this._initSlashPool();
    this._initBaguaCirclePool();
    this._initLightPillarPool();
    this._initDashGhostPool();
    this._initParticlePool();
    this._initProjectileVisuals();
    this._initAimIndicators();
  }

  _initSlashPool() {
    const geom = new THREE.RingGeometry(0.85, 1.55, 20, 1, -Math.PI * 0.62, Math.PI * 1.24);
    geom.rotateX(-Math.PI / 2);
    const mat = createVfxPackedInstancedMaterial({
      opacity: 0.88,
      side: THREE.DoubleSide
    });
    this.slashMesh = new THREE.InstancedMesh(geom, mat, MAX_SLASHES);
    this.slashMesh.count = 0;
    this.slashMesh.frustumCulled = false;
    this.slashMesh.renderOrder = 5;
    this.slashMesh.matrixAutoUpdate = false;
    this.slashMesh.updateMatrix();
    this.root.add(this.slashMesh);

    this.slashes = [];
    for (let i = 0; i < MAX_SLASHES; i++) {
      this.slashes.push({
        active: false,
        x: 0, y: 0, z: 0,
        yaw: 0, tilt: 0, spin: 0,
        r0: 1, r1: 2,
        age: 0, dur: 0.25,
        color: 0x38e8ff
      });
    }
  }

  _initBaguaCirclePool() {
    const geom = new THREE.PlaneGeometry(2, 2);
    geom.rotateX(-Math.PI / 2);
    const mat = createVfxPackedInstancedMaterial({
      map: this.textures.baguaTex,
      opacity: 0.54
    });
    this.circleMesh = new THREE.InstancedMesh(geom, mat, MAX_CIRCLES);
    this.circleMesh.count = 0;
    this.circleMesh.frustumCulled = false;
    this.circleMesh.renderOrder = 5;
    this.circleMesh.matrixAutoUpdate = false;
    this.circleMesh.updateMatrix();
    this.root.add(this.circleMesh);

    this.circles = [];
    for (let i = 0; i < MAX_CIRCLES; i++) {
      this.circles.push({
        active: false,
        x: 0, y: 0.25, z: 0,
        radius: 3.0,
        rot: 0,
        rotSpeed: 2.2,
        age: 0,
        dur: 1.0,
        color: 0x38e8ff
      });
    }
  }

  _initLightPillarPool() {
    const geom = new THREE.CylinderGeometry(0.45, 0.72, 1.0, 9, 1, true);
    geom.translate(0, 0.5, 0);
    const mat = createVfxPackedInstancedMaterial({
      opacity: 0.36,
      side: THREE.DoubleSide
    });
    this.pillarMesh = new THREE.InstancedMesh(geom, mat, MAX_PILLARS);
    this.pillarMesh.count = 0;
    this.pillarMesh.frustumCulled = false;
    this.pillarMesh.renderOrder = 5;
    this.pillarMesh.matrixAutoUpdate = false;
    this.pillarMesh.updateMatrix();
    this.root.add(this.pillarMesh);

    this.pillars = [];
    for (let i = 0; i < MAX_PILLARS; i++) {
      this.pillars.push({
        active: false,
        x: 0, y: 0, z: 0,
        radius: 0.8,
        height: 11,
        delay: 0,
        age: 0,
        dur: 0.45,
        color: 0xf5d487
      });
    }
  }

  _initDashGhostPool() {
    const torso = tagColoredPart(new THREE.CylinderGeometry(0.30, 0.22, 0.75, 7), 0xffffff);
    torso.translate(0, 1.25, 0);
    const head = tagColoredPart(new THREE.OctahedronGeometry(0.22, 0), 0xffffff);
    head.translate(0, 1.85, 0);
    const cape = tagColoredPart(new THREE.BoxGeometry(0.56, 0.78, 0.06), 0xffffff);
    cape.rotateX(0.35);
    cape.translate(0, 1.15, -0.25);
    const legs = tagColoredPart(new THREE.CylinderGeometry(0.22, 0.14, 0.85, 6), 0xffffff);
    legs.translate(0, 0.48, 0);
    const ghostGeom = mergeGeometries([torso, head, cape, legs]);

    const mat = createVfxPackedInstancedMaterial({
      opacity: 0.42
    });
    this.ghostMesh = new THREE.InstancedMesh(ghostGeom, mat, MAX_GHOSTS);
    this.ghostMesh.count = 0;
    this.ghostMesh.frustumCulled = false;
    this.ghostMesh.renderOrder = 5;
    this.ghostMesh.matrixAutoUpdate = false;
    this.ghostMesh.updateMatrix();
    this.root.add(this.ghostMesh);

    this.ghosts = [];
    for (let i = 0; i < MAX_GHOSTS; i++) {
      this.ghosts.push({
        active: false,
        x: 0, y: 0, z: 0,
        yaw: 0,
        scale: 1,
        age: 0,
        dur: 0.34,
        color: 0x38e8ff
      });
    }
  }

  _initParticlePool() {
    const geom = new THREE.OctahedronGeometry(0.16, 0);
    const mat = createVfxPackedInstancedMaterial({
      opacity: 0.54
    });
    this.particleMesh = new THREE.InstancedMesh(geom, mat, MAX_PARTICLES);
    this.particleMesh.count = 0;
    this.particleMesh.frustumCulled = false;
    this.particleMesh.renderOrder = 5;
    this.particleMesh.matrixAutoUpdate = false;
    this.particleMesh.updateMatrix();
    this.root.add(this.particleMesh);

    this.particles = [];
    for (let i = 0; i < MAX_PARTICLES; i++) {
      this.particles.push({
        active: false,
        x: 0, y: 0, z: 0,
        vx: 0, vy: 0, vz: 0,
        gravity: 9.8,
        size: 1,
        age: 0,
        dur: 0.45,
        color: 0x38e8ff
      });
    }
    this._particleCursor = 0;
  }

  _initProjectileVisuals() {
    const core = new THREE.OctahedronGeometry(0.28, 0);
    core.scale(0.85, 0.72, 2.25);
    const mat = createVfxPackedInstancedMaterial({
      opacity: 0.95
    });
    this.projMesh = new THREE.InstancedMesh(core, mat, MAX_PROJ_VIS);
    this.projMesh.count = 0;
    this.projMesh.frustumCulled = false;
    this.projMesh.renderOrder = 5;
    this.projMesh.matrixAutoUpdate = false;
    this.projMesh.updateMatrix();
    this.root.add(this.projMesh);
  }

  _initAimIndicators() {
    this.aimGroup = new THREE.Group();
    this.aimGroup.visible = false;
    this.aimGroup.renderOrder = 5;
    this.root.add(this.aimGroup);

    const rangeGeom = new THREE.RingGeometry(0.965, 1.0, 56);
    rangeGeom.rotateX(-Math.PI / 2);
    this.aimRangeMat = new THREE.MeshBasicMaterial({
      color: 0x38e8ff,
      transparent: true,
      opacity: 0.36,
      side: THREE.DoubleSide,
      depthWrite: false
    });
    this.aimRangeRing = new THREE.Mesh(rangeGeom, this.aimRangeMat);
    this.aimRangeRing.position.y = 0.25;
    this.aimRangeRing.renderOrder = 5;
    this.aimGroup.add(this.aimRangeRing);

    this.aimArrowGroup = new THREE.Group();
    const shaftG = new THREE.PlaneGeometry(0.92, 1.0);
    shaftG.rotateX(-Math.PI / 2);
    shaftG.translate(0, 0, 0.5);

    this.aimFillMat = new THREE.MeshBasicMaterial({
      color: 0x38e8ff,
      transparent: true,
      opacity: 0.58,
      blending: THREE.AdditiveBlending,
      side: THREE.DoubleSide,
      depthWrite: false
    });
    this.aimShaft = new THREE.Mesh(shaftG, this.aimFillMat);
    this.aimShaft.position.y = 0.26;
    this.aimShaft.renderOrder = 5;
    this.aimArrowGroup.add(this.aimShaft);

    const headShape = new THREE.BufferGeometry();
    headShape.setAttribute(
      "position",
      new THREE.Float32BufferAttribute(
        [
          0, 0, 1.35,
          -0.88, 0, 0.0,
          0.88, 0, 0.0
        ],
        3
      )
    );
    headShape.computeVertexNormals();
    this.aimArrowHead = new THREE.Mesh(headShape, this.aimFillMat);
    this.aimArrowHead.position.y = 0.27;
    this.aimArrowHead.renderOrder = 5;
    this.aimArrowGroup.add(this.aimArrowHead);
    this.aimGroup.add(this.aimArrowGroup);

    this.aimDashGroup = new THREE.Group();
    this.aimDashDots = [];
    const dotG = new THREE.PlaneGeometry(0.42, 0.55);
    dotG.rotateX(-Math.PI / 2);
    for (let i = 0; i < 6; i++) {
      const d = new THREE.Mesh(dotG, this.aimFillMat);
      d.position.y = 0.26;
      d.renderOrder = 5;
      this.aimDashGroup.add(d);
      this.aimDashDots.push(d);
    }
    const destRingG = new THREE.RingGeometry(0.76, 1.0, 32);
    destRingG.rotateX(-Math.PI / 2);
    this.aimDestRing = new THREE.Mesh(destRingG, this.aimFillMat);
    this.aimDestRing.position.y = 0.27;
    this.aimDestRing.renderOrder = 5;
    this.aimDashGroup.add(this.aimDestRing);
    this.aimGroup.add(this.aimDashGroup);

    this.aimAoeGroup = new THREE.Group();
    const aoePlaneG = new THREE.PlaneGeometry(2, 2);
    aoePlaneG.rotateX(-Math.PI / 2);
    this.aimAoeMat = new THREE.MeshBasicMaterial({
      map: this.textures.baguaTex,
      color: 0x38e8ff,
      transparent: true,
      opacity: 0.36,
      blending: THREE.AdditiveBlending,
      side: THREE.DoubleSide,
      depthWrite: false
    });
    this.aimAoeDisc = new THREE.Mesh(aoePlaneG, this.aimAoeMat);
    this.aimAoeDisc.position.y = 0.27;
    this.aimAoeDisc.renderOrder = 5;
    this.aimAoeGroup.add(this.aimAoeDisc);
    this.aimGroup.add(this.aimAoeGroup);

    const lockG = new THREE.RingGeometry(1.05, 1.24, 28);
    lockG.rotateX(-Math.PI / 2);
    const lockM = new THREE.MeshBasicMaterial({
      color: 0xff4d4f,
      transparent: true,
      opacity: 0.75,
      side: THREE.DoubleSide,
      depthWrite: false
    });
    this.targetLockRing = new THREE.Mesh(lockG, lockM);
    this.targetLockRing.visible = false;
    this.targetLockRing.renderOrder = 5;
    this.root.add(this.targetLockRing);
  }

  spawnSlash(x, y, z, yaw, radius = 1.8, color = 0x38e8ff, dur = 0.24, spin = 0, tilt = 0) {
    for (let i = 0; i < MAX_SLASHES; i++) {
      const s = this.slashes[i];
      if (!s.active) {
        s.active = true;
        s.x = x; s.y = y; s.z = z;
        s.yaw = yaw; s.tilt = tilt; s.spin = spin;
        s.r0 = radius * 0.72;
        s.r1 = radius * 1.18;
        s.age = 0;
        s.dur = dur;
        s.color = color;
        return;
      }
    }
  }

  spawnBaguaCircle(x, z, radius = 3.8, color = 0x38e8ff, dur = 1.1, rotSpeed = 2.4) {
    for (let i = 0; i < MAX_CIRCLES; i++) {
      const c = this.circles[i];
      if (!c.active) {
        c.active = true;
        c.x = x; c.y = 0.25; c.z = z;
        c.radius = radius;
        c.rot = 0;
        c.rotSpeed = rotSpeed;
        c.age = 0;
        c.dur = dur;
        c.color = color;
        return;
      }
    }
  }

  spawnLightPillar(x, z, radius = 0.85, height = 13, color = 0xf5d487, dur = 0.5, delay = 0) {
    for (let i = 0; i < MAX_PILLARS; i++) {
      const p = this.pillars[i];
      if (!p.active) {
        p.active = true;
        p.x = x; p.y = 0; p.z = z;
        p.radius = radius;
        p.height = height;
        p.delay = delay;
        p.age = 0;
        p.dur = dur;
        p.color = color;
        return;
      }
    }
  }

  spawnDashGhost(x, y, z, yaw, scale = 1.05, color = 0x38e8ff) {
    for (let i = 0; i < MAX_GHOSTS; i++) {
      const g = this.ghosts[i];
      if (!g.active) {
        g.active = true;
        g.x = x; g.y = y; g.z = z;
        g.yaw = yaw;
        g.scale = scale;
        g.age = 0;
        g.dur = 0.34;
        g.color = color;
        return;
      }
    }
  }

  spawnBurst(x, y, z, count = 8, color = 0x38e8ff, speed = 5.5, size = 1.0) {
    const capped = Math.min(count, 8);
    for (let n = 0; n < capped; n++) {
      const idx = this._particleCursor;
      this._particleCursor = (this._particleCursor + 1) % MAX_PARTICLES;
      const p = this.particles[idx];
      const ang = (n / capped) * Math.PI * 2 + (idx % 7) * 0.31;
      const elev = 0.35 + ((idx * 13) % 10) * 0.08;
      const spd = speed * (0.55 + ((idx * 17) % 10) * 0.065);
      p.active = true;
      p.x = x;
      p.y = y;
      p.z = z;
      p.vx = Math.cos(ang) * spd;
      p.vy = elev * spd;
      p.vz = Math.sin(ang) * spd;
      p.gravity = 11.5;
      p.size = size;
      p.age = 0;
      p.dur = 0.36 + ((idx * 7) % 5) * 0.05;
      p.color = color;
    }
  }

  updateAimIndicator(player, aimState, timeSec) {
    if (!player || !player.alive || !aimState || !aimState.active) {
      this.aimGroup.visible = false;
      return;
    }

    this.aimGroup.visible = true;
    const colHex = aimState.canceling ? 0xff3b30 : 0x38e8ff;
    this.aimRangeMat.color.setHex(colHex);
    this.aimFillMat.color.setHex(colHex);
    this.aimAoeMat.color.setHex(aimState.canceling ? 0xff3b30 : 0xf5d487);

    this.aimRangeRing.position.set(player.x, 0.25, player.z);
    this.aimRangeRing.scale.setScalar(aimState.maxRange);

    const yaw = Math.atan2(aimState.dirX, aimState.dirZ);

    this.aimArrowGroup.visible = aimState.mode === "arrow";
    this.aimDashGroup.visible = aimState.mode === "dash";
    this.aimAoeGroup.visible = aimState.mode === "aoe";

    if (aimState.mode === "arrow") {
      const shaftLen = Math.max(1.2, aimState.maxRange - 1.35);
      this.aimArrowGroup.position.set(player.x, 0, player.z);
      this.aimArrowGroup.rotation.y = yaw;
      this.aimShaft.scale.set(aimState.width || 1.15, 1, shaftLen);
      this.aimArrowHead.position.set(0, 0.27, shaftLen);
      this.aimArrowHead.scale.set((aimState.width || 1.15) * 0.95, 1, 1);
    } else if (aimState.mode === "dash") {
      const dist = Math.max(0.8, aimState.dist);
      const endX = player.x + aimState.dirX * dist;
      const endZ = player.z + aimState.dirZ * dist;
      for (let i = 0; i < this.aimDashDots.length; i++) {
        const t = (i + 0.6) / (this.aimDashDots.length + 0.8);
        const d = this.aimDashDots[i];
        d.position.set(player.x + aimState.dirX * dist * t, 0.26, player.z + aimState.dirZ * dist * t);
        d.rotation.y = yaw;
      }
      this.aimDestRing.position.set(endX, 0.27, endZ);
      this.aimDestRing.scale.setScalar(aimState.aoeRadius || 2.5);
    } else if (aimState.mode === "aoe") {
      const endX = player.x + aimState.dirX * aimState.dist;
      const endZ = player.z + aimState.dirZ * aimState.dist;
      this.aimAoeDisc.position.set(endX, 0.27, endZ);
      this.aimAoeDisc.scale.setScalar(aimState.aoeRadius || 4.3);
      this.aimAoeDisc.rotation.z = timeSec * 1.6;
    }
    this.aimGroup.updateMatrixWorld(true);
  }

  updateTargetLock(_target, _timeSec) {
    // Target lock ring is now batched into BatchedBlobShadowRenderer (0 extra Draw Calls!)
    if (this.targetLockRing) this.targetLockRing.visible = false;
  }

  update(dt, projectiles) {
    let sCount = 0;
    for (let i = 0; i < MAX_SLASHES; i++) {
      const s = this.slashes[i];
      if (!s.active) continue;
      s.age += dt;
      if (s.age >= s.dur) {
        s.active = false;
        continue;
      }
      const t = s.age / s.dur;
      const rad = s.r0 + (s.r1 - s.r0) * (1 - (1 - t) * (1 - t));
      const fade = 1 - t;
      _pos.set(s.x, s.y, s.z);
      _euler.set(s.tilt, s.yaw + s.spin * s.age, 0, "YXZ");
      _quat.setFromEuler(_euler);
      _scale.set(rad, 1, rad * (0.85 + 0.3 * fade));
      _mat.compose(_pos, _quat, _scale);
      _col.setHex(s.color).multiplyScalar(0.5 + 0.7 * fade);
      packColorIntoMat(_mat, _col);
      this.slashMesh.setMatrixAt(sCount, _mat);
      sCount++;
    }
    syncInstancedPool(this.slashMesh, sCount);

    let cCount = 0;
    for (let i = 0; i < MAX_CIRCLES; i++) {
      const c = this.circles[i];
      if (!c.active) continue;
      c.age += dt;
      if (c.age >= c.dur) {
        c.active = false;
        continue;
      }
      c.rot += c.rotSpeed * dt;
      const t = c.age / c.dur;
      const grow = t < 0.14 ? t / 0.14 : 1.0;
      const fade = t > 0.75 ? (1 - t) / 0.25 : 1.0;
      _pos.set(c.x, c.y, c.z);
      _euler.set(0, c.rot, 0);
      _quat.setFromEuler(_euler);
      _scale.set(c.radius * grow, 1, c.radius * grow);
      _mat.compose(_pos, _quat, _scale);
      _col.setHex(c.color).multiplyScalar(fade * 0.78);
      packColorIntoMat(_mat, _col);
      this.circleMesh.setMatrixAt(cCount, _mat);
      cCount++;
    }
    syncInstancedPool(this.circleMesh, cCount);

    let pCount = 0;
    for (let i = 0; i < MAX_PILLARS; i++) {
      const p = this.pillars[i];
      if (!p.active) continue;
      if (p.delay > 0) {
        p.delay -= dt;
        continue;
      }
      p.age += dt;
      if (p.age >= p.dur) {
        p.active = false;
        continue;
      }
      const t = p.age / p.dur;
      const w = p.radius * (t < 0.2 ? t / 0.2 : Math.max(0.08, 1 - (t - 0.2) / 0.8));
      _pos.set(p.x, p.y, p.z);
      _quat.identity();
      _scale.set(w, p.height * (0.65 + 0.35 * (1 - t)), w);
      _mat.compose(_pos, _quat, _scale);
      _col.setHex(p.color).multiplyScalar(0.68 * (1 - t * 0.65));
      packColorIntoMat(_mat, _col);
      this.pillarMesh.setMatrixAt(pCount, _mat);
      pCount++;
    }
    syncInstancedPool(this.pillarMesh, pCount);

    let gCount = 0;
    for (let i = 0; i < MAX_GHOSTS; i++) {
      const g = this.ghosts[i];
      if (!g.active) continue;
      g.age += dt;
      if (g.age >= g.dur) {
        g.active = false;
        continue;
      }
      const fade = 1 - g.age / g.dur;
      _pos.set(g.x, g.y, g.z);
      _euler.set(0, g.yaw, 0);
      _quat.setFromEuler(_euler);
      _scale.setScalar(g.scale * (0.94 + 0.08 * fade));
      _mat.compose(_pos, _quat, _scale);
      _col.setHex(g.color).multiplyScalar(fade * 0.85);
      packColorIntoMat(_mat, _col);
      this.ghostMesh.setMatrixAt(gCount, _mat);
      gCount++;
    }
    syncInstancedPool(this.ghostMesh, gCount);

    let spCount = 0;
    for (let i = 0; i < MAX_PARTICLES; i++) {
      const pt = this.particles[i];
      if (!pt.active) continue;
      pt.age += dt;
      if (pt.age >= pt.dur) {
        pt.active = false;
        continue;
      }
      pt.vy -= pt.gravity * dt;
      pt.x += pt.vx * dt;
      pt.y = Math.max(0.05, pt.y + pt.vy * dt);
      pt.z += pt.vz * dt;

      const fade = 1 - pt.age / pt.dur;
      _pos.set(pt.x, pt.y, pt.z);
      _euler.set(pt.age * 8, pt.age * 6, 0);
      _quat.setFromEuler(_euler);
      _scale.setScalar(pt.size * fade);
      _mat.compose(_pos, _quat, _scale);
      _col.setHex(pt.color).multiplyScalar(0.65 + 0.55 * fade);
      packColorIntoMat(_mat, _col);
      this.particleMesh.setMatrixAt(spCount, _mat);
      spCount++;
    }
    syncInstancedPool(this.particleMesh, spCount);

    let prCount = 0;
    if (projectiles) {
      for (let i = 0; i < projectiles.length && prCount < MAX_PROJ_VIS; i++) {
        const pr = projectiles[i];
        if (!pr.active) continue;
        _pos.set(pr.x, pr.y, pr.z);
        const yaw = Math.atan2(pr.vx, pr.vz);
        _euler.set(0, yaw, pr.roll || 0, "YXZ");
        _quat.setFromEuler(_euler);
        if (pr.kind === "wave") {
          _scale.set(2.4, 0.45, 1.35);
        } else if (pr.kind === "tower") {
          _scale.set(1.55, 1.55, 1.55);
        } else if (pr.kind === "orb") {
          _scale.set(1.35, 1.35, 1.35);
        } else {
          _scale.set(0.65, 0.65, 1.45);
        }
        _mat.compose(_pos, _quat, _scale);
        _col.setHex(pr.color);
        packColorIntoMat(_mat, _col);
        this.projMesh.setMatrixAt(prCount, _mat);
        prCount++;
      }
    }
    syncInstancedPool(this.projMesh, prCount);
  }
}
