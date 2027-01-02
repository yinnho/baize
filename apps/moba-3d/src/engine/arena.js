// 3D Honor-of-Kings Mid-Lane Canyon Battlefield (120 x 70 world units).
// Features normal-mapped carved slate road, breathing cyan-gold Bagua rune array,
// -0.8 sunken river with custom GLSL ripple/foam/specular water shader, twin stone arch bridges,
// elevated jungle cliffs, warm ancient stone lanterns, 3D wind-swaying stealth grass bushes,
// and 3D mechanism defense towers + hovering rotating crystals + range warning rings + lock-on lasers.
import * as THREE from "../../vendor/three.module.min.js";
import { mergeGeometries, tagColoredPart } from "./geom_utils.js";
import {
  createHokBushMaterial,
  createHokLitMaterial,
  createHokRoadMaterial,
  createHokSpireCrystalMaterial,
  createVfxPackedInstancedMaterial
} from "./shaders.js";

export const LANE_SLOPE = -0.15; // z = LANE_SLOPE * x  (Blue bottom-left -> Red top-right)
export const RIVER_SLOPE = 0.28; // x = RIVER_SLOPE * z (Top-left -> Bottom-right diagonal river)

export function laneCenterZ(x) {
  return LANE_SLOPE * x;
}

export function riverCenterX(z) {
  return RIVER_SLOPE * z;
}

export function distToLane(x, z) {
  const inv = 1 / Math.hypot(LANE_SLOPE, 1);
  return Math.abs(z - LANE_SLOPE * x) * inv;
}

export function distToRiver(x, z) {
  const inv = 1 / Math.hypot(1, RIVER_SLOPE);
  return Math.abs(x - RIVER_SLOPE * z) * inv;
}

export const BUSH_DEFS = [
  { id: 0, x: -6.8, z: -8.0, radius: 3.35 },
  { id: 1, x:  6.8, z:  8.0, radius: 3.35 },
  { id: 2, x: -15.6, z: -4.8, radius: 3.10 },
  { id: 3, x:  15.6, z:  4.8, radius: 3.10 }
];

export const STRUCTURE_DEFS = [
  { id: "blue_tower",   team: 0, kind: "tower",   name: "蓝方外塔", x: -22.5, z: laneCenterZ(-22.5), radius: 1.95, range: 11.0, maxHp: 4200, atk: 245 },
  { id: "blue_crystal", team: 0, kind: "crystal", name: "蓝方水晶", x: -45.0, z: laneCenterZ(-45.0), radius: 2.55, range: 10.5, maxHp: 6800, atk: 285 },
  { id: "red_tower",    team: 1, kind: "tower",   name: "红方外塔", x:  22.5, z: laneCenterZ( 22.5), radius: 1.95, range: 11.0, maxHp: 4200, atk: 245 },
  { id: "red_crystal",  team: 1, kind: "crystal", name: "红方水晶", x:  45.0, z: laneCenterZ( 45.0), radius: 2.55, range: 10.5, maxHp: 6800, atk: 285 }
];

export const FOUNTAIN_DEFS = [
  { team: 0, x: -54.0, z: laneCenterZ(-54.0), radius: 6.0 },
  { team: 1, x:  54.0, z: laneCenterZ( 54.0), radius: 6.0 }
];

const _mat4 = new THREE.Matrix4();
const _pos = new THREE.Vector3();
const _quat = new THREE.Quaternion();
const _scale = new THREE.Vector3();
const _euler = new THREE.Euler();
const _up = new THREE.Vector3(0, 1, 0);
const _laserDir = new THREE.Vector3();

export class CanyonArena {
  constructor(scene, textures) {
    this.scene = scene;
    this.textures = textures;
    this.root = new THREE.Group();
    this.scene.add(this.root);

    this.time = 0;
    this.bushes = BUSH_DEFS.map((b) => ({ ...b, allyOccupied: 0 }));
    this.structureVisuals = new Map();

    this.sharedTimeUniform = { value: 0 };

    this._buildTerrain();
    this._buildBaguaCenterArray();
    this._buildStoneRoadBridgesLanternsAndRocks();
    this._buildRiverWater();
    this._buildStealthBushes();
    this._buildStructures();
  }

  terrainHeightAt(x, z) {
    const dLane = distToLane(x, z);
    const dRiver = distToRiver(x, z);

    const roadMask = smoothstep(5.8, 8.6, dLane);

    let h = 0;
    if (dRiver < 8.5) {
      const riverDepth = (1 - smoothstep(4.2, 7.6, dRiver)) * -0.84;
      h += riverDepth * smoothstep(5.2, 7.8, dLane);
    }

    const bushClear = this._minBushDist(x, z);
    const jungleFactor = roadMask * smoothstep(5.8, 9.2, dRiver) * smoothstep(3.2, 5.4, bushClear);
    if (jungleFactor > 0.001) {
      const ridge =
        0.55 +
        0.45 * Math.sin(x * 0.16 + z * 0.21) +
        0.32 * Math.cos(x * 0.29 - z * 0.17);
      const outerWall = smoothstep(15.5, 29.0, dLane) * 3.6 + smoothstep(54.0, 64.0, Math.abs(x)) * 3.2;
      h += jungleFactor * (0.42 * ridge + outerWall);
    }
    return h;
  }

  _minBushDist(x, z) {
    let minD = 999;
    for (let i = 0; i < BUSH_DEFS.length; i++) {
      const b = BUSH_DEFS[i];
      const d = Math.hypot(x - b.x, z - b.z);
      if (d < minD) minD = d;
    }
    return minD;
  }

  _buildTerrain() {
    const segX = 48;
    const segZ = 28;
    const geom = new THREE.PlaneGeometry(136, 82, segX, segZ);
    geom.rotateX(-Math.PI / 2);

    const pos = geom.attributes.position;
    const colors = new Float32Array(pos.count * 3);
    const c = new THREE.Color();

    for (let i = 0; i < pos.count; i++) {
      const x = pos.getX(i);
      const z = pos.getZ(i);
      const y = this.terrainHeightAt(x, z);
      pos.setY(i, y);

      const dLane = distToLane(x, z);
      const dRiver = distToRiver(x, z);

      if (y < -0.25) {
        c.setRGB(0.08, 0.20, 0.24);
      } else if (y > 1.45) {
        const t = Math.min(1, (y - 1.45) / 3.2);
        c.setRGB(0.16 + t * 0.12, 0.20 + t * 0.10, 0.25 + t * 0.10);
      } else if (dRiver < 8.8 && dLane > 5.8) {
        c.setRGB(0.13, 0.30, 0.25);
      } else {
        const v = 0.5 + 0.5 * Math.sin(x * 0.23) * Math.cos(z * 0.27);
        c.setRGB(0.12 + v * 0.05, 0.31 + v * 0.09, 0.20 + v * 0.05);
      }
      colors[i * 3] = c.r;
      colors[i * 3 + 1] = c.g;
      colors[i * 3 + 2] = c.b;
    }

    geom.setAttribute("color", new THREE.BufferAttribute(colors, 3));
    geom.computeVertexNormals();
    this._terrainGeom = geom;
  }

  _buildStoneRoadBridgesLanternsAndRocks() {
    // 1. Mid-lane normal-mapped carved slate avenue ribbon
    const segs = 64;
    const halfW = 5.4;
    const positions = [];
    const normals = [];
    const uvs = [];
    const indices = [];

    const lenFactor = Math.hypot(1, LANE_SLOPE);
    const perpX = -LANE_SLOPE / lenFactor;
    const perpZ = 1 / lenFactor;

    for (let i = 0; i <= segs; i++) {
      const t = i / segs;
      const x = -57 + t * 114;
      const z = laneCenterZ(x);
      const archCrown = Math.max(0, 1 - (x * x) / 68) * 0.16;
      const y = 0.04 + archCrown;

      positions.push(x - perpX * halfW, y, z - perpZ * halfW);
      positions.push(x + perpX * halfW, y, z + perpZ * halfW);
      normals.push(0, 1, 0, 0, 1, 0);
      uvs.push(t, 0, t, 1);

      if (i < segs) {
        const a = i * 2;
        const b = a + 1;
        const c = a + 2;
        const d = a + 3;
        indices.push(a, b, c, b, d, c);
      }
    }

    const roadGeom = new THREE.BufferGeometry();
    roadGeom.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
    roadGeom.setAttribute("normal", new THREE.Float32BufferAttribute(normals, 3));
    roadGeom.setAttribute("uv", new THREE.Float32BufferAttribute(uvs, 2));
    roadGeom.setIndex(indices);

    const roadMat = createHokRoadMaterial(this.textures);
    const roadMesh = new THREE.Mesh(roadGeom, roadMat);
    roadMesh.matrixAutoUpdate = false;
    roadMesh.updateMatrix();
    this.root.add(roadMesh);

    // 2. Single Merged Static Terrain + Architecture + Canyon Stone + Fountain Rings Mesh = 1 Draw Call!
    const staticStoneParts = this._terrainGeom ? [this._terrainGeom] : [];
    const pushStone = (g, hex) => {
      staticStoneParts.push(tagColoredPart(g, hex));
    };
    const laneAngle = -Math.atan2(LANE_SLOPE, 1);
    const bridgeHex = 0x6f7f92;

    const curbSegments = [
      [-48, -28],
      [-18, -8.5],
      [8.5, 18],
      [28, 48]
    ];
    for (let s = 0; s < curbSegments.length; s++) {
      const [x0, x1] = curbSegments[s];
      const cx = (x0 + x1) * 0.5;
      const cz = laneCenterZ(cx);
      const segLen = Math.hypot(x1 - x0, laneCenterZ(x1) - laneCenterZ(x0));
      for (const side of [-1, 1]) {
        const g = new THREE.BoxGeometry(segLen, 0.34, 0.55);
        g.rotateY(laneAngle);
        g.translate(cx + perpX * side * (halfW + 0.25), 0.17, cz + perpZ * side * (halfW + 0.25));
        pushStone(g, bridgeHex);
      }
    }

    for (const side of [-1, 1]) {
      const bxOff = perpX * side * (halfW + 0.35);
      const bzOff = perpZ * side * (halfW + 0.35);

      const archSegs = 8;
      for (let k = 0; k < archSegs; k++) {
        const u0 = -7.8 + (k / archSegs) * 15.6;
        const u1 = -7.8 + ((k + 1) / archSegs) * 15.6;
        const um = (u0 + u1) * 0.5;
        const crown = Math.max(0, 1 - (um * um) / 68) * 0.22;
        const beam = new THREE.BoxGeometry((15.6 / archSegs) * 1.04, 0.62, 0.52);
        beam.rotateY(laneAngle);
        beam.translate(um + bxOff, 0.42 + crown, laneCenterZ(um) + bzOff);
        pushStone(beam, bridgeHex);
      }

      for (const px of [-7.6, -3.8, 0, 3.8, 7.6]) {
        const crown = Math.max(0, 1 - (px * px) / 68) * 0.22;
        const post = new THREE.BoxGeometry(0.68, 1.85, 0.72);
        post.rotateY(laneAngle);
        post.translate(px + bxOff, 0.05 + crown, laneCenterZ(px) + bzOff);
        pushStone(post, bridgeHex);

        const cap = new THREE.OctahedronGeometry(0.36, 0);
        cap.translate(px + bxOff, 1.08 + crown, laneCenterZ(px) + bzOff);
        pushStone(cap, 0xd8b46a);
      }
    }

    for (let i = 0; i < FOUNTAIN_DEFS.length; i++) {
      const f = FOUNTAIN_DEFS[i];
      const base = new THREE.CylinderGeometry(5.8, 6.4, 0.36, 12);
      base.translate(f.x, 0.18, f.z);
      pushStone(base, bridgeHex);

      const inner = new THREE.CylinderGeometry(4.3, 4.6, 0.50, 12);
      inner.translate(f.x, 0.26, f.z);
      pushStone(inner, bridgeHex);

      const ringG = new THREE.RingGeometry(3.5, 4.25, 28);
      ringG.rotateX(-Math.PI / 2);
      ringG.translate(f.x, 0.53, f.z);
      pushStone(ringG, f.team === 0 ? 0x38bdf8 : 0xf43f5e);
    }

    // 10 Ancient Chinese Stone Lanterns + Shader-Animated Golden Flames (0 per-frame JS loops!)
    const lanternSpots = [
      [-9.2, laneCenterZ(-9.2) - 6.3],
      [-9.2, laneCenterZ(-9.2) + 6.3],
      [ 9.2, laneCenterZ( 9.2) - 6.3],
      [ 9.2, laneCenterZ( 9.2) + 6.3],
      [-25.5, laneCenterZ(-25.5) - 6.4],
      [-25.5, laneCenterZ(-25.5) + 6.4],
      [ 25.5, laneCenterZ( 25.5) - 6.4],
      [ 25.5, laneCenterZ( 25.5) + 6.4],
      [-41.5, laneCenterZ(-41.5) - 6.6],
      [ 41.5, laneCenterZ( 41.5) + 6.6]
    ];

    const lPed = new THREE.CylinderGeometry(0.32, 0.46, 0.55, 6);
    lPed.translate(0, 0.275, 0);
    const lPole = new THREE.CylinderGeometry(0.14, 0.17, 1.45, 6);
    lPole.translate(0, 1.25, 0);
    const lTray = new THREE.CylinderGeometry(0.46, 0.26, 0.18, 6);
    lTray.translate(0, 1.98, 0);
    const lRoof = new THREE.ConeGeometry(0.68, 0.52, 6);
    lRoof.translate(0, 2.86, 0);
    const lanternProto = mergeGeometries([
      tagColoredPart(lPed, 0x5d6b7d),
      tagColoredPart(lPole, 0x5d6b7d),
      tagColoredPart(lTray, 0x6f7f92),
      tagColoredPart(lRoof, 0x4b5868)
    ]);

    const flameProto = new THREE.OctahedronGeometry(0.28, 1);

    for (let i = 0; i < lanternSpots.length; i++) {
      const [lx, lz] = lanternSpots[i];
      const ly = Math.max(0, this.terrainHeightAt(lx, lz));
      const lg = lanternProto.clone();
      lg.translate(lx, ly, lz);
      staticStoneParts.push(lg);

      const fg = flameProto.clone();
      fg.translate(lx, ly + 2.34, lz);
      pushStone(fg, 0xffe478);
    }

    // 44 Sculpted Canyon Cliff Boulders merged directly into static stone mesh
    const rockProto = new THREE.DodecahedronGeometry(1.0, 0);
    const rockCount = 44;
    for (let i = 0; i < rockCount; i++) {
      const side = i % 2 === 0 ? 1 : -1;
      const t = Math.floor(i / 2) / (rockCount / 2);
      const rx = -56 + t * 112 + Math.sin(i * 3.7) * 2.4;
      const distOut = 15.5 + (i % 5) * 3.2;
      const rz = laneCenterZ(rx) + side * distOut;
      if (distToRiver(rx, rz) < 6.5) continue;

      const ry = this.terrainHeightAt(rx, rz);
      _pos.set(rx, ry + 0.6, rz);
      _euler.set(i * 0.7, i * 1.3, i * 0.4);
      _quat.setFromEuler(_euler);
      const sx = 1.6 + (i % 4) * 0.75;
      const sy = 1.2 + (i % 3) * 0.95;
      const sz = 1.5 + ((i + 1) % 4) * 0.65;
      _scale.set(sx, sy, sz);
      _mat4.compose(_pos, _quat, _scale);

      const rg = rockProto.clone();
      rg.applyMatrix4(_mat4);
      pushStone(rg, i % 3 === 0 ? 0x445668 : 0x38495a);
    }

    const mergedStone = mergeGeometries(staticStoneParts);
    this._terrainGeom = null;
    const stoneMat = createHokLitMaterial({
      vertexColors: true,
      specPower: 22.0,
      specStrength: 0.20
    });
    const stoneMesh = new THREE.Mesh(mergedStone, stoneMat);
    stoneMesh.matrixAutoUpdate = false;
    stoneMesh.updateMatrix();
    this.root.add(stoneMesh);
  }

  _buildBaguaCenterArray() {
    const geom = new THREE.CircleGeometry(5.1, 48);
    geom.rotateX(-Math.PI / 2);

    this.baguaUniforms = {
      uTime: this.sharedTimeUniform,
      uTex: { value: this.textures.baguaTex }
    };

    const mat = new THREE.ShaderMaterial({
      uniforms: this.baguaUniforms,
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      vertexShader: `
        varying vec2 vUv;
        void main() {
          vUv = uv;
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        }
      `,
      fragmentShader: `
        uniform float uTime;
        uniform sampler2D uTex;
        varying vec2 vUv;
        void main() {
          vec2 p = vUv - 0.5;
          float r = length(p) * 2.0;
          float ang = uTime * 0.18;
          float c = cos(ang);
          float s = sin(ang);
          vec2 rotUv = vec2(p.x * c - p.y * s, p.x * s + p.y * c) + 0.5;
          vec4 tex = texture2D(uTex, rotUv);
          float pulse = 0.74 + 0.26 * sin(uTime * 2.4 - r * 3.5);
          float waveRing = smoothstep(0.05, 0.0, abs(r - fract(uTime * 0.28)));
          vec3 col = tex.rgb * (1.08 * pulse) + vec3(0.22, 0.85, 1.0) * waveRing * 0.35;
          float alpha = clamp(tex.a * pulse + waveRing * 0.28, 0.0, 0.92) * smoothstep(1.02, 0.88, r);
          gl_FragColor = vec4(col, alpha);
        }
      `
    });

    const mesh = new THREE.Mesh(geom, mat);
    mesh.position.set(0, 0.23, 0);
    mesh.renderOrder = 1;
    mesh.matrixAutoUpdate = false;
    mesh.updateMatrix();
    this.root.add(mesh);
  }

  _buildRiverWater() {
    const riverAngle = Math.atan2(RIVER_SLOPE, 1);
    const riverGeom = new THREE.PlaneGeometry(14.6, 86, 10, 24);
    riverGeom.rotateX(-Math.PI / 2);
    riverGeom.rotateY(riverAngle);

    this.waterUniforms = {
      uTime: this.sharedTimeUniform,
      uSunDir: { value: new THREE.Vector3(-0.42, 0.78, 0.46).normalize() }
    };

    const waterMat = new THREE.ShaderMaterial({
      uniforms: this.waterUniforms,
      transparent: true,
      depthWrite: false,
      vertexShader: `
        uniform float uTime;
        varying vec2 vUv;
        varying vec3 vWorldPos;
        void main() {
          vUv = uv;
          vec3 pos = position;
          float ripple = sin(pos.z * 0.75 + uTime * 2.4) * 0.035 + cos(pos.x * 1.1 - uTime * 1.9) * 0.025;
          pos.y += ripple;
          vec4 wp = modelMatrix * vec4(pos, 1.0);
          vWorldPos = wp.xyz;
          gl_Position = projectionMatrix * viewMatrix * wp;
        }
      `,
      fragmentShader: `
        uniform float uTime;
        uniform vec3 uSunDir;
        varying vec2 vUv;
        varying vec3 vWorldPos;

        float wavePattern(vec2 p) {
          float a = sin(p.x * 2.4 + p.y * 1.7 + uTime * 2.1);
          float b = sin(p.x * 3.9 - p.y * 2.8 - uTime * 1.6);
          float c = cos((p.x + p.y) * 5.1 + uTime * 2.8);
          return (a + b * 0.7 + c * 0.45) / 2.15;
        }

        void main() {
          vec2 flowUv = vec2(vUv.x * 4.0, vUv.y * 18.0 - uTime * 0.55);
          float w1 = wavePattern(flowUv);
          float w2 = wavePattern(flowUv * 1.8 + vec2(2.3, uTime * 0.35));

          vec3 n = normalize(vec3((w1 - w2) * 0.24, 1.0, (w1 + w2) * 0.24));
          vec3 viewDir = normalize(cameraPosition - vWorldPos);
          vec3 halfVec = normalize(uSunDir + viewDir);
          float nh = max(dot(n, halfVec), 0.0);
          float nh2 = nh * nh;
          float spec = nh2 / (21.0 - 20.0 * nh2);
          float omv = 1.0 - max(dot(n, viewDir), 0.0);
          float fresnel = (omv * omv) * (0.45 + 0.55 * omv);

          float bankDist = min(vUv.x, 1.0 - vUv.x);
          float bridgeDist = abs(vWorldPos.z + 0.15 * vWorldPos.x);
          float shoreFoam = smoothstep(0.14, 0.02, bankDist + w1 * 0.025);
          float pierFoam = smoothstep(6.9, 5.5, bridgeDist) * (0.55 + 0.45 * sin(uTime * 3.4 + vUv.x * 18.0));
          float caustic = smoothstep(0.42, 0.88, w1 * 0.5 + w2 * 0.5 + 0.45);

          vec3 deepCol = vec3(0.04, 0.24, 0.36);
          vec3 shallowCol = vec3(0.11, 0.56, 0.64);
          vec3 baseCol = mix(shallowCol, deepCol, smoothstep(0.04, 0.34, bankDist));
          baseCol += vec3(0.16, 0.68, 0.78) * caustic * 0.22;
          baseCol = mix(baseCol, vec3(0.45, 0.82, 0.96), fresnel * 0.32);
          baseCol += vec3(1.0, 0.95, 0.82) * spec * 0.78;

          float foam = clamp(shoreFoam * 0.78 + pierFoam * 0.55, 0.0, 1.0);
          vec3 finalCol = mix(baseCol, vec3(0.84, 0.97, 1.0), foam);
          finalCol = (finalCol * (2.35 * finalCol + 0.06)) / (finalCol * (2.15 * finalCol + 1.42) + 0.12);
          float alpha = clamp(0.76 + foam * 0.20 - smoothstep(0.03, 0.0, bankDist) * 0.5, 0.0, 0.94);

          gl_FragColor = vec4(finalCol, alpha);
        }
      `
    });

    const water = new THREE.Mesh(riverGeom, waterMat);
    water.position.y = -0.26;
    water.renderOrder = 1;
    water.matrixAutoUpdate = false;
    water.updateMatrix();
    this.root.add(water);
  }

  _buildStealthBushes() {
    const bladeParts = [];
    for (let b = 0; b < 3; b++) {
      const g = new THREE.ConeGeometry(0.24, 1.55, 4, 1);
      g.translate(0, 0.77, 0);
      g.rotateZ((b - 1) * 0.24);
      g.rotateY((b * Math.PI * 2) / 3);
      bladeParts.push(g);
    }
    const tuftGeom = mergeGeometries(bladeParts);

    const tuftsPerBush = 22;
    const totalTufts = BUSH_DEFS.length * tuftsPerBush;
    const bushIds = new Float32Array(totalTufts);

    this.bushUniforms = {
      uTime: this.sharedTimeUniform,
      uBushAlpha: { value: new THREE.Vector4(1, 1, 1, 1) }
    };

    const bushMat = createHokBushMaterial(this.bushUniforms);
    const bushMesh = new THREE.InstancedMesh(tuftGeom, bushMat, totalTufts);
    bushMesh.frustumCulled = false;
    bushMesh.renderOrder = 4;

    let idx = 0;
    for (let b = 0; b < BUSH_DEFS.length; b++) {
      const def = BUSH_DEFS[b];
      for (let k = 0; k < tuftsPerBush; k++) {
        const r = Math.sqrt((k + 0.5) / tuftsPerBush) * (def.radius - 0.35);
        const theta = k * 2.399963;
        const gx = def.x + Math.cos(theta) * r;
        const gz = def.z + Math.sin(theta) * r;
        const gy = Math.max(-0.05, this.terrainHeightAt(gx, gz));

        _pos.set(gx, gy, gz);
        _euler.set(0, theta * 1.7, 0);
        _quat.setFromEuler(_euler);
        const hScale = 0.88 + (1 - r / def.radius) * 0.42;
        _scale.set(0.95 + (k % 3) * 0.14, hScale, 0.95 + (k % 3) * 0.14);
        _mat4.compose(_pos, _quat, _scale);
        bushMesh.setMatrixAt(idx, _mat4);
        bushIds[idx] = b;
        idx++;
      }
    }
    tuftGeom.setAttribute("aBushId", new THREE.InstancedBufferAttribute(bushIds, 1));
    bushMesh.instanceMatrix.needsUpdate = true;
    bushMesh.matrixAutoUpdate = false;
    bushMesh.updateMatrix();
    this.root.add(bushMesh);
  }

  _buildStructures() {
    // Batched InstancedMesh structures: cuts 24+ per-structure Meshes (10..14 DCs) down to 4 InstancedMeshes (2..4 DCs)
    // while preserving full crystal bob/spin, golden halo, warning range rings, and targeting lasers!
    const towerParts = [];
    const tBase = new THREE.CylinderGeometry(1.75, 2.15, 0.75, 8);
    tBase.translate(0, 0.375, 0);
    const tMid = new THREE.CylinderGeometry(1.15, 1.55, 2.15, 8);
    tMid.translate(0, 1.82, 0);
    const tCrown = new THREE.CylinderGeometry(1.52, 1.05, 0.55, 8);
    tCrown.translate(0, 3.15, 0);
    towerParts.push(tBase, tMid, tCrown);
    for (let p = 0; p < 4; p++) {
      const ang = (p * Math.PI) / 2 + Math.PI / 4;
      const fin = new THREE.BoxGeometry(0.32, 1.45, 0.55);
      fin.rotateY(-ang);
      fin.translate(Math.cos(ang) * 1.28, 3.72, Math.sin(ang) * 1.28);
      towerParts.push(fin);
    }
    const towerGeom = mergeGeometries(towerParts);

    const crystalBodyParts = [];
    const altar1 = new THREE.CylinderGeometry(2.55, 2.95, 0.60, 8);
    altar1.translate(0, 0.30, 0);
    const altar2 = new THREE.CylinderGeometry(1.90, 2.25, 0.65, 8);
    altar2.translate(0, 0.92, 0);
    crystalBodyParts.push(altar1, altar2);
    for (let p = 0; p < 6; p++) {
      const ang = (p * Math.PI) / 3;
      const claw = new THREE.ConeGeometry(0.32, 2.1, 5);
      claw.rotateZ(-0.26);
      claw.rotateY(-ang);
      claw.translate(Math.cos(ang) * 1.88, 2.0, Math.sin(ang) * 1.88);
      crystalBodyParts.push(claw);
    }
    const crystalBodyGeom = mergeGeometries(crystalBodyParts);

    const bodyMat = createHokLitMaterial({
      color: 0xffffff,
      specPower: 28.0,
      specStrength: 0.30
    });

    this.towerBodyMesh = new THREE.InstancedMesh(towerGeom, bodyMat, 4);
    this.towerBodyMesh.frustumCulled = false;
    this.towerBodyMesh.instanceColor = new THREE.InstancedBufferAttribute(new Float32Array(4 * 3), 3);
    this.root.add(this.towerBodyMesh);

    this.crystalBodyMesh = new THREE.InstancedMesh(crystalBodyGeom, bodyMat, 2);
    this.crystalBodyMesh.frustumCulled = false;
    this.crystalBodyMesh.instanceColor = new THREE.InstancedBufferAttribute(new Float32Array(2 * 3), 3);
    this.root.add(this.crystalBodyMesh);

    // Merged unit spire crystal + tilted golden halo ring (1 InstancedMesh for all 6 structures)
    const crysG = tagColoredPart(new THREE.OctahedronGeometry(0.82, 0), 0xffffff);
    crysG.scale(0.78, 1.42, 0.78);
    const haloG = tagColoredPart(new THREE.TorusGeometry(0.82 * 1.28, 0.07, 6, 18), 0xffe69c);
    haloG.rotateX(Math.PI / 2 + 0.22);
    const spireGeom = mergeGeometries([crysG, haloG]);
    const spireMat = createHokSpireCrystalMaterial(this.sharedTimeUniform);
    this.spireCrystalMesh = new THREE.InstancedMesh(spireGeom, spireMat, 6);
    this.spireCrystalMesh.frustumCulled = false;
    this.spireCrystalMesh.instanceColor = new THREE.InstancedBufferAttribute(new Float32Array(6 * 3), 3);
    this.spireCrystalMesh.matrixAutoUpdate = false;
    this.spireCrystalMesh.updateMatrix();
    this.root.add(this.spireCrystalMesh);

    // Structure warning range rings are rendered inside BatchedBlobShadowRenderer (0 extra DCs!).

    // Shared targeting laser InstancedMesh (0 draws when idle; color packed in instanceMatrix[0..2][3] -> 1 bufferSubData!)
    const laserGeom = new THREE.CylinderGeometry(0.08, 0.12, 1.0, 6, 1, true);
    laserGeom.translate(0, 0.5, 0);
    const laserMat = createVfxPackedInstancedMaterial({
      opacity: 0.84,
      blending: THREE.AdditiveBlending
    });
    this.laserMesh = new THREE.InstancedMesh(laserGeom, laserMat, 6);
    this.laserMesh.count = 0;
    this.laserMesh.frustumCulled = false;
    this.laserMesh.renderOrder = 5;
    this.laserMesh.matrixAutoUpdate = false;
    this.laserMesh.updateMatrix();
    this.root.add(this.laserMesh);

    this._bodyStateKey = "";
    this._structColTmp = new THREE.Color();

    // Populate initial static body placements
    let tIdx = 0;
    let cIdx = 0;
    for (let i = 0; i < STRUCTURE_DEFS.length; i++) {
      const def = STRUCTURE_DEFS[i];
      const isBlue = def.team === 0;
      const spireHeight = def.kind === "crystal" ? 3.25 : 4.45;
      _pos.set(def.x, 0, def.z);
      _quat.identity();
      _scale.set(1, 1, 1);
      _mat4.compose(_pos, _quat, _scale);
      this._structColTmp.setHex(isBlue ? 0x5c728a : 0x735b66);
      if (def.kind === "tower") {
        this.towerBodyMesh.setMatrixAt(tIdx, _mat4);
        this.towerBodyMesh.setColorAt(tIdx, this._structColTmp);
        tIdx++;
      } else {
        this.crystalBodyMesh.setMatrixAt(cIdx, _mat4);
        this.crystalBodyMesh.setColorAt(cIdx, this._structColTmp);
        cIdx++;
      }
      this.structureVisuals.set(def.id, { def, spireHeight });
    }
    this.towerBodyMesh.count = tIdx;
    this.towerBodyMesh.instanceMatrix.needsUpdate = true;
    this.towerBodyMesh.instanceColor.needsUpdate = true;
    this.crystalBodyMesh.count = cIdx;
    this.crystalBodyMesh.instanceMatrix.needsUpdate = true;
    this.crystalBodyMesh.instanceColor.needsUpdate = true;
  }

  getStructureInstancedMeshes() {
    return [
      this.towerBodyMesh,
      this.crystalBodyMesh,
      this.spireCrystalMesh,
      this.laserMesh
    ];
  }

  findBushAt(x, z) {
    for (let i = 0; i < this.bushes.length; i++) {
      const b = this.bushes[i];
      const dx = x - b.x;
      const dz = z - b.z;
      if (dx * dx + dz * dz <= b.radius * b.radius) {
        return b.id;
      }
    }
    return -1;
  }

  update(dt, structuresState, playerTeam, focusX = 0, focusZ = 0) {
    this.time += dt;
    this.sharedTimeUniform.value = this.time;

    const ba = this.bushUniforms.uBushAlpha.value;
    ba.x += ((this.bushes[0].allyOccupied ? 0.46 : 1.0) - ba.x) * 0.18;
    ba.y += ((this.bushes[1].allyOccupied ? 0.46 : 1.0) - ba.y) * 0.18;
    ba.z += ((this.bushes[2].allyOccupied ? 0.46 : 1.0) - ba.z) * 0.18;
    ba.w += ((this.bushes[3].allyOccupied ? 0.46 : 1.0) - ba.w) * 0.18;

    if (!structuresState) return;

    let bodyKey = "";
    let tCnt = 0;
    let cCnt = 0;
    let sCnt = 0;
    let lCnt = 0;

    for (let i = 0; i < structuresState.length; i++) {
      const st = structuresState[i];
      const vis = this.structureVisuals.get(st.id);
      if (!vis) continue;

      const inView = Math.abs(st.x - focusX) <= 30.0 && Math.abs(st.z - focusZ) <= 24.0;
      if (!inView) continue;

      const isBlue = st.team === 0;
      bodyKey += st.id + (st.alive ? "1" : "0");

      if (st.alive) {
        const yBob = vis.spireHeight + Math.sin(this.time * 2.5 + i) * 0.18;
        const hasHeroTarget = Boolean(st.lockedTarget && st.lockedTarget.isHero && st.lockedTarget.alive);

        if (st.lockedTarget && st.lockedTarget.alive) {
          const sx = st.x;
          const sy = yBob;
          const sz = st.z;
          const tx = st.lockedTarget.x;
          const ty = (st.lockedTarget.airborneY || 0) + 1.35;
          const tz = st.lockedTarget.z;
          _laserDir.set(tx - sx, ty - sy, tz - sz);
          const len = _laserDir.length();
          if (len > 0.1) {
            _laserDir.multiplyScalar(1 / len);
            _pos.set(sx, sy, sz);
            _quat.setFromUnitVectors(_up, _laserDir);
            const pulseW = hasHeroTarget ? 1.25 + 0.35 * Math.sin(this.time * 18) : 0.85;
            _scale.set(pulseW, len, pulseW);
            _mat4.compose(_pos, _quat, _scale);
            this._structColTmp.setHex(hasHeroTarget ? 0xff2a2a : (isBlue ? 0x38e8ff : 0xff7849));
            _mat4.elements[3] = this._structColTmp.r;
            _mat4.elements[7] = this._structColTmp.g;
            _mat4.elements[11] = this._structColTmp.b;
            this.laserMesh.setMatrixAt(lCnt, _mat4);
            lCnt++;
          }
        }
      }
    }

    // Only upload static tower/crystal bodies & GPU-animated spire crystals when visibility or alive state changes (0 bufferSubData/frame steady!)
    if (bodyKey !== this._bodyStateKey) {
      this._bodyStateKey = bodyKey;
      for (let i = 0; i < structuresState.length; i++) {
        const st = structuresState[i];
        const vis = this.structureVisuals.get(st.id);
        const inView = Math.abs(st.x - focusX) <= 30.0 && Math.abs(st.z - focusZ) <= 24.0;
        if (!inView || !vis) continue;
        const isBlue = st.team === 0;
        _pos.set(st.x, 0, st.z);
        _quat.identity();
        _scale.set(1, st.alive ? 1.0 : 0.35, 1);
        _mat4.compose(_pos, _quat, _scale);
        this._structColTmp.setHex(isBlue ? 0x5c728a : 0x735b66);
        if (st.kind === "tower") {
          this.towerBodyMesh.setMatrixAt(tCnt, _mat4);
          this.towerBodyMesh.setColorAt(tCnt, this._structColTmp);
          tCnt++;
        } else {
          this.crystalBodyMesh.setMatrixAt(cCnt, _mat4);
          this.crystalBodyMesh.setColorAt(cCnt, this._structColTmp);
          cCnt++;
        }
        if (st.alive) {
          const sc = st.kind === "crystal" ? 1.56 : 1.0;
          _pos.set(st.x, vis.spireHeight, st.z);
          _quat.identity();
          _scale.setScalar(sc);
          _mat4.compose(_pos, _quat, _scale);
          _mat4.elements[3] = i; // phase for GPU vertex bob + Y-spin
          this.spireCrystalMesh.setMatrixAt(sCnt, _mat4);
          this._structColTmp.setHex(isBlue ? 0x22d3ee : 0xf43f5e);
          this.spireCrystalMesh.setColorAt(sCnt, this._structColTmp);
          sCnt++;
        }
      }
      this.towerBodyMesh.count = tCnt;
      if (tCnt > 0) {
        this.towerBodyMesh.instanceMatrix.needsUpdate = true;
        this.towerBodyMesh.instanceColor.needsUpdate = true;
      }
      this.crystalBodyMesh.count = cCnt;
      if (cCnt > 0) {
        this.crystalBodyMesh.instanceMatrix.needsUpdate = true;
        this.crystalBodyMesh.instanceColor.needsUpdate = true;
      }
      this.spireCrystalMesh.count = sCnt;
      if (sCnt > 0) {
        this.spireCrystalMesh.instanceMatrix.needsUpdate = true;
        this.spireCrystalMesh.instanceColor.needsUpdate = true;
      }
    }

    this.laserMesh.count = lCnt;
    if (lCnt > 0) {
      this.laserMesh.instanceMatrix.needsUpdate = true;
    }
  }
}

function smoothstep(edge0, edge1, x) {
  const t = Math.max(0, Math.min(1, (x - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}
