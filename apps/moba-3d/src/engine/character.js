// True 3D Hierarchical Skeletal Heroes (5 Distinct Classes) + THREE.AnimationMixer State Machine
// + GPU Bone-Atlas Instanced Hero Renderer + Batched Minion & Contact Shadow Renderers.
// Every hero preserves its full 16-bone THREE.Bone hierarchy + THREE.Skeleton + THREE.AnimationMixer
// (0.12s crossFadeTo across Idle/Run/Attack1/Attack2/Skill1/Skill2/Ult/Death), while BatchedHeroRenderer
// packs all visible hero skeletons into ONE 64x20 RGBA32F bone texture upload and 5 class InstancedMeshes!
import * as THREE from "../../vendor/three.module.min.js";
import { mergeGeometries, tagColoredPart, tagSkinnedPart } from "./geom_utils.js";
import { createHokDualTeamInstancedMaterial, createHokUnifiedHeroMaterial } from "./shaders.js";

// 16-Bone Hierarchy Indices
const B = {
  ROOT: 0,
  PELVIS: 1,
  TORSO: 2,
  HEAD: 3,
  CAPE_TOP: 4,
  CAPE_BOT: 5,
  SHOULDER_L: 6,
  FOREARM_L: 7,
  HAND_L: 8,
  SHOULDER_R: 9,
  FOREARM_R: 10,
  HAND_R: 11,
  THIGH_L: 12,
  CALF_L: 13,
  THIGH_R: 14,
  CALF_R: 15
};

const BONE_SPEC = [
  { name: "Root",      parent: -1, pos: [0,     0.00,  0.00] },
  { name: "Pelvis",    parent:  0, pos: [0,     0.96,  0.00] },
  { name: "Torso",     parent:  1, pos: [0,     0.24,  0.00] },
  { name: "Head",      parent:  2, pos: [0,     0.56,  0.00] },
  { name: "CapeTop",   parent:  2, pos: [0,     0.46, -0.20] },
  { name: "CapeBot",   parent:  4, pos: [0,    -0.46, -0.05] },
  { name: "ShoulderL", parent:  2, pos: [-0.36, 0.44,  0.00] },
  { name: "ForearmL",  parent:  6, pos: [-0.10,-0.34,  0.00] },
  { name: "HandL",     parent:  7, pos: [0,    -0.30,  0.04] },
  { name: "ShoulderR", parent:  2, pos: [0.36,  0.44,  0.00] },
  { name: "ForearmR",  parent:  9, pos: [0.10, -0.34,  0.00] },
  { name: "HandR",     parent: 10, pos: [0,    -0.30,  0.04] },
  { name: "ThighL",    parent:  1, pos: [-0.19,-0.06,  0.00] },
  { name: "CalfL",     parent: 12, pos: [0,    -0.44,  0.00] },
  { name: "ThighR",    parent:  1, pos: [0.19, -0.06,  0.00] },
  { name: "CalfR",     parent: 14, pos: [0,    -0.44,  0.00] }
];

const BIND_WORLD = (() => {
  const out = [];
  for (let i = 0; i < BONE_SPEC.length; i++) {
    const s = BONE_SPEC[i];
    if (s.parent < 0) {
      out.push([s.pos[0], s.pos[1], s.pos[2]]);
    } else {
      const p = out[s.parent];
      out.push([p[0] + s.pos[0], p[1] + s.pos[1], p[2] + s.pos[2]]);
    }
  }
  return out;
})();

export const HERO_CLASSES = {
  warrior: {
    id: "warrior",
    title: "苍龙剑圣",
    role: "战士",
    scale: 1.06,
    moveSpeed: 6.4,
    attackRange: 2.85,
    maxHp: 3450,
    atk: 195,
    armor: 95,
    critRate: 0.24,
    attackCue: "attack_sword"
  },
  assassin: {
    id: "assassin",
    title: "影刃鬼武",
    role: "刺客",
    scale: 1.0,
    moveSpeed: 7.25,
    attackRange: 2.55,
    maxHp: 2750,
    atk: 245,
    armor: 62,
    critRate: 0.38,
    attackCue: "attack_blade"
  },
  mage: {
    id: "mage",
    title: "玄冰天女",
    role: "法师",
    scale: 1.0,
    moveSpeed: 6.0,
    attackRange: 8.6,
    maxHp: 2650,
    atk: 220,
    armor: 56,
    critRate: 0.20,
    attackCue: "attack_magic"
  },
  marksman: {
    id: "marksman",
    title: "流火神射",
    role: "射手",
    scale: 1.0,
    moveSpeed: 6.15,
    attackRange: 9.4,
    maxHp: 2580,
    atk: 228,
    armor: 54,
    critRate: 0.34,
    attackCue: "attack_bow"
  },
  tank: {
    id: "tank",
    title: "玄武重卫",
    role: "坦克",
    scale: 1.18,
    moveSpeed: 5.85,
    attackRange: 2.75,
    maxHp: 4650,
    atk: 158,
    armor: 155,
    critRate: 0.12,
    attackCue: "attack_tank"
  }
};

export const CLASS_ORDER = ["warrior", "assassin", "mage", "marksman", "tank"];

const _skinnedGeomCache = new Map();
let _sharedClips = null;

function buildHeroSkinnedGeometry(classId, team) {
  const key = classId + "_" + team;
  if (_skinnedGeomCache.has(key)) return _skinnedGeomCache.get(key);

  const isBlue = team === 0;
  const teamMain = isBlue ? 0x1d7dfa : 0xe11d48;
  const teamBright = isBlue ? 0x38e8ff : 0xff6b4a;
  const teamCape = isBlue ? 0x0f4fb8 : 0x9f1239;
  const goldTrim = 0xf2c96b;
  const steelDark = classId === "assassin" ? 0x242938 : (classId === "tank" ? 0x394554 : 0x334155);
  const armorPlate =
    classId === "warrior"
      ? (isBlue ? 0xdbeafe : 0xfce7f3)
      : classId === "mage"
      ? (isBlue ? 0xbae6fd : 0xfecdd3)
      : classId === "marksman"
      ? 0xe2e8f0
      : classId === "tank"
      ? 0x64748b
      : 0x3f3f46;
  const skinTone = 0xf3cfb6;

  const parts = [];
  const addPart = (geom, x, y, z, col, boneA, wA = 1, boneB = 0, wB = 0) => {
    geom.translate(x, y, z);
    parts.push(tagSkinnedPart(geom, col, boneA, wA, boneB, wB));
  };

  // --- 1. Pelvis, Belt & Armored Tassets ---
  const [px, py, pz] = BIND_WORLD[B.PELVIS];
  addPart(new THREE.CylinderGeometry(0.24, 0.21, 0.24, 8), px, py, pz, steelDark, B.PELVIS);
  addPart(new THREE.CylinderGeometry(0.26, 0.26, 0.08, 8), px, py + 0.09, pz, goldTrim, B.PELVIS);
  const frontFlap = new THREE.BoxGeometry(0.26, 0.34, 0.07);
  addPart(frontFlap, px, py - 0.14, pz + 0.19, teamMain, B.PELVIS);
  const backFlap = new THREE.BoxGeometry(0.30, 0.36, 0.07);
  addPart(backFlap, px, py - 0.15, pz - 0.19, teamMain, B.PELVIS);

  // --- 2. Sculpted Armored Cuirass / Chestplate ---
  const [tx, ty, tz] = BIND_WORLD[B.TORSO];
  const chestW = classId === "tank" ? 0.38 : 0.30;
  addPart(new THREE.CylinderGeometry(chestW, 0.23, 0.52, 8), tx, ty + 0.24, tz, armorPlate, B.TORSO);
  const core = new THREE.OctahedronGeometry(0.12, 0);
  core.scale(1.0, 1.25, 0.65);
  addPart(core, tx, ty + 0.30, tz + chestW * 0.88, teamBright, B.TORSO);
  const collar = new THREE.CylinderGeometry(0.26, 0.31, 0.11, 8);
  addPart(collar, tx, ty + 0.48, tz, goldTrim, B.TORSO);

  // --- 3. Head, Face Visor & Class-Distinctive Helmet/Crown ---
  const [hx, hy, hz] = BIND_WORLD[B.HEAD];
  addPart(new THREE.BoxGeometry(0.30, 0.32, 0.30), hx, hy + 0.16, hz, skinTone, B.HEAD);
  const helmDome = new THREE.ConeGeometry(0.24, 0.30, 6);
  addPart(helmDome, hx, hy + 0.34, hz - 0.02, teamMain, B.HEAD);
  addPart(new THREE.BoxGeometry(0.34, 0.08, 0.32), hx, hy + 0.25, hz + 0.02, goldTrim, B.HEAD);

  if (classId === "warrior") {
    const plume = new THREE.ConeGeometry(0.09, 0.52, 5);
    plume.rotateX(-0.55);
    addPart(plume, hx, hy + 0.52, hz - 0.15, teamBright, B.HEAD);
    for (const s of [-1, 1]) {
      const wing = new THREE.BoxGeometry(0.06, 0.26, 0.16);
      wing.rotateZ(-s * 0.42);
      addPart(wing, hx + s * 0.21, hy + 0.34, hz, goldTrim, B.HEAD);
    }
  } else if (classId === "assassin") {
    addPart(new THREE.BoxGeometry(0.31, 0.15, 0.31), hx, hy + 0.10, hz + 0.02, steelDark, B.HEAD);
    for (const s of [-1, 1]) {
      const tail = new THREE.BoxGeometry(0.10, 0.06, 0.42);
      tail.rotateX(-0.25);
      addPart(tail, hx + s * 0.08, hy + 0.18, hz - 0.30, teamBright, B.HEAD);
    }
  } else if (classId === "mage") {
    const crown = new THREE.ConeGeometry(0.16, 0.38, 6);
    addPart(crown, hx, hy + 0.46, hz, goldTrim, B.HEAD);
    const halo = new THREE.TorusGeometry(0.46, 0.045, 5, 18);
    addPart(halo, tx, ty + 0.48, tz - 0.24, teamBright, B.TORSO);
  } else if (classId === "marksman") {
    for (const s of [-1, 1]) {
      const feather = new THREE.ConeGeometry(0.06, 0.44, 4);
      feather.rotateX(-0.48);
      feather.rotateZ(-s * 0.32);
      addPart(feather, hx + s * 0.18, hy + 0.40, hz - 0.10, goldTrim, B.HEAD);
    }
  } else if (classId === "tank") {
    for (const s of [-1, 1]) {
      const horn = new THREE.ConeGeometry(0.09, 0.42, 5);
      horn.rotateZ(-s * 0.78);
      addPart(horn, hx + s * 0.28, hy + 0.36, hz + 0.04, goldTrim, B.HEAD);
    }
  }

  // --- 4. Two-Segment Flowing Heroic Cape (smooth dual-bone skinning!) ---
  const [c1x, c1y, c1z] = BIND_WORLD[B.CAPE_TOP];
  const [c2x, c2y, c2z] = BIND_WORLD[B.CAPE_BOT];
  const capeW = classId === "tank" ? 0.72 : (classId === "assassin" ? 0.42 : 0.58);
  const capeUpper = new THREE.BoxGeometry(capeW, 0.48, 0.05);
  capeUpper.rotateX(0.12);
  addPart(capeUpper, c1x, c1y - 0.22, c1z - 0.03, teamCape, B.CAPE_TOP, 0.75, B.TORSO, 0.25);

  const capeLower = new THREE.BoxGeometry(capeW * 1.12, 0.56, 0.05);
  capeLower.rotateX(0.18);
  addPart(capeLower, c2x, c2y - 0.24, c2z - 0.06, teamMain, B.CAPE_BOT, 0.85, B.CAPE_TOP, 0.15);
  const capeTrim = new THREE.BoxGeometry(capeW * 1.14, 0.08, 0.06);
  addPart(capeTrim, c2x, c2y - 0.50, c2z - 0.10, goldTrim, B.CAPE_BOT);

  // --- 5. Left & Right Shoulders (Pauldrons), Arms, Vambraces & Hands ---
  for (const isLeft of [true, false]) {
    const sIdx = isLeft ? B.SHOULDER_L : B.SHOULDER_R;
    const fIdx = isLeft ? B.FOREARM_L : B.FOREARM_R;
    const hIdx = isLeft ? B.HAND_L : B.HAND_R;
    const sSign = isLeft ? -1 : 1;

    const [sx, sy, sz] = BIND_WORLD[sIdx];
    const [fx, fy, fz] = BIND_WORLD[fIdx];
    const [wx, wy, wz] = BIND_WORLD[hIdx];

    const pSize = classId === "tank" ? 0.26 : 0.19;
    const pauldron = new THREE.DodecahedronGeometry(pSize, 0);
    pauldron.scale(1.15, 0.85, 1.05);
    addPart(pauldron, sx + sSign * 0.05, sy + 0.03, sz, teamMain, sIdx);
    const pRim = new THREE.BoxGeometry(pSize * 1.7, 0.07, pSize * 1.5);
    pRim.rotateZ(sSign * -0.25);
    addPart(pRim, sx + sSign * 0.06, sy - 0.05, sz, goldTrim, sIdx);

    addPart(new THREE.CylinderGeometry(0.10, 0.09, 0.32, 6), (sx + fx) * 0.5, (sy + fy) * 0.5, sz, steelDark, sIdx);
    addPart(new THREE.CylinderGeometry(0.11, 0.095, 0.30, 6), fx, (fy + wy) * 0.5, (fz + wz) * 0.5, armorPlate, fIdx);
    addPart(new THREE.BoxGeometry(0.14, 0.14, 0.15), wx, wy, wz, goldTrim, hIdx);
  }

  // --- 6. Left & Right Thighs, Armored Greaves & War Boots ---
  for (const isLeft of [true, false]) {
    const tIdx = isLeft ? B.THIGH_L : B.THIGH_R;
    const cIdx = isLeft ? B.CALF_L : B.CALF_R;
    const [lx, ly, lz] = BIND_WORLD[tIdx];
    const [cx, cy, cz] = BIND_WORLD[cIdx];

    addPart(new THREE.CylinderGeometry(0.13, 0.11, 0.42, 6), lx, (ly + cy) * 0.5, lz, steelDark, tIdx);
    addPart(new THREE.OctahedronGeometry(0.11, 0), cx, cy + 0.03, cz + 0.08, goldTrim, cIdx);
    addPart(new THREE.CylinderGeometry(0.115, 0.095, 0.40, 6), cx, cy - 0.20, cz, armorPlate, cIdx);
    addPart(new THREE.BoxGeometry(0.17, 0.12, 0.28), cx, 0.06, cz + 0.05, teamMain, cIdx);
  }

  // --- 7. Iconic Class-Differentiated 3D Weapons (§2.4) ---
  const [hlx, hly, hlz] = BIND_WORLD[B.HAND_L];
  const [hrx, hry, hrz] = BIND_WORLD[B.HAND_R];

  if (classId === "warrior") {
    const hilt = new THREE.CylinderGeometry(0.045, 0.05, 0.42, 6);
    hilt.rotateX(Math.PI / 2);
    addPart(hilt, hrx, hry, hrz + 0.10, steelDark, B.HAND_R);

    const guard = new THREE.BoxGeometry(0.48, 0.11, 0.14);
    addPart(guard, hrx, hry, hrz + 0.30, goldTrim, B.HAND_R);

    const gem = new THREE.OctahedronGeometry(0.10, 0);
    addPart(gem, hrx, hry, hrz + 0.32, teamBright, B.HAND_R);

    const bladeBody = new THREE.BoxGeometry(0.19, 0.06, 1.38);
    addPart(bladeBody, hrx, hry, hrz + 1.04, 0xe2f1ff, B.HAND_R);

    const bladeFuller = new THREE.BoxGeometry(0.08, 0.075, 1.18);
    addPart(bladeFuller, hrx, hry, hrz + 0.98, teamBright, B.HAND_R);

    const bladeTip = new THREE.ConeGeometry(0.135, 0.38, 4);
    bladeTip.rotateY(Math.PI / 4);
    bladeTip.rotateX(Math.PI / 2);
    addPart(bladeTip, hrx, hry, hrz + 1.90, teamBright, B.HAND_R);
  } else if (classId === "assassin") {
    for (const [wx, wy, wz, bIdx] of [
      [hlx, hly, hlz, B.HAND_L],
      [hrx, hry, hrz, B.HAND_R]
    ]) {
      const grip = new THREE.CylinderGeometry(0.038, 0.038, 0.28, 6);
      grip.rotateX(Math.PI / 2);
      addPart(grip, wx, wy, wz + 0.06, goldTrim, bIdx);

      const bladeFwd = new THREE.ConeGeometry(0.09, 0.92, 4);
      bladeFwd.scale(0.55, 1, 1.2);
      bladeFwd.rotateX(Math.PI / 2);
      addPart(bladeFwd, wx, wy, wz + 0.62, teamBright, bIdx);

      const bladeBack = new THREE.ConeGeometry(0.065, 0.45, 4);
      bladeBack.rotateX(-Math.PI / 2);
      addPart(bladeBack, wx, wy, wz - 0.22, 0xe2e8f0, bIdx);
    }
  } else if (classId === "mage") {
    const shaft = new THREE.CylinderGeometry(0.042, 0.036, 1.95, 6);
    shaft.rotateX(0.32);
    addPart(shaft, hrx, hry + 0.42, hrz + 0.25, goldTrim, B.HAND_R);

    const headRing = new THREE.TorusGeometry(0.24, 0.04, 6, 16);
    addPart(headRing, hrx, hry + 1.32, hrz + 0.56, goldTrim, B.HAND_R);

    const staffGem = new THREE.OctahedronGeometry(0.17, 0);
    addPart(staffGem, hrx, hry + 1.32, hrz + 0.56, teamBright, B.HAND_R);

    const leftOrb = new THREE.OctahedronGeometry(0.14, 1);
    addPart(leftOrb, hlx, hly + 0.14, hlz + 0.18, teamBright, B.HAND_L);
  } else if (classId === "marksman") {
    const bowArc = new THREE.TorusGeometry(0.68, 0.048, 6, 16, Math.PI * 1.18);
    bowArc.rotateZ(-Math.PI * 0.59);
    bowArc.rotateY(Math.PI / 2);
    addPart(bowArc, hlx, hly + 0.10, hlz + 0.18, goldTrim, B.HAND_L);

    for (const s of [-1, 1]) {
      const tip = new THREE.ConeGeometry(0.07, 0.28, 4);
      tip.rotateX(s * 0.4);
      addPart(tip, hlx, hly + 0.10 + s * 0.68, hlz + 0.28, teamBright, B.HAND_L);
    }

    const arrow = new THREE.CylinderGeometry(0.025, 0.025, 0.95, 5);
    arrow.rotateX(Math.PI / 2);
    addPart(arrow, hrx, hry + 0.04, hrz + 0.48, teamBright, B.HAND_R);
  } else if (classId === "tank") {
    const shieldMain = new THREE.BoxGeometry(0.14, 1.26, 0.86);
    shieldMain.rotateY(0.35);
    addPart(shieldMain, hlx - 0.12, hly + 0.18, hlz + 0.26, teamMain, B.HAND_L);

    const shieldRim = new THREE.BoxGeometry(0.17, 1.34, 0.12);
    shieldRim.rotateY(0.35);
    addPart(shieldRim, hlx - 0.12, hly + 0.18, hlz + 0.66, goldTrim, B.HAND_L);

    const shieldBoss = new THREE.OctahedronGeometry(0.19, 0);
    addPart(shieldBoss, hlx - 0.18, hly + 0.20, hlz + 0.34, teamBright, B.HAND_L);

    const maceShaft = new THREE.CylinderGeometry(0.05, 0.045, 0.95, 6);
    maceShaft.rotateX(Math.PI / 2);
    addPart(maceShaft, hrx, hry, hrz + 0.35, steelDark, B.HAND_R);

    const maceHead = new THREE.DodecahedronGeometry(0.24, 0);
    addPart(maceHead, hrx, hry, hrz + 0.88, goldTrim, B.HAND_R);
  }

  const merged = mergeGeometries(parts);
  merged.boundingSphere = new THREE.Sphere(new THREE.Vector3(0, 1.25, 0), 3.6);
  _skinnedGeomCache.set(key, merged);
  return merged;
}

function buildUnifiedRosterGeometry(heroes) {
  let totalVerts = 0;
  const geoms = [];
  for (let i = 0; i < heroes.length; i++) {
    const h = heroes[i];
    const g = buildHeroSkinnedGeometry(h.classId, h.team);
    geoms.push(g);
    totalVerts += g.attributes.position.count;
  }
  const posOut = new Float32Array(totalVerts * 3);
  const normOut = new Float32Array(totalVerts * 3);
  const colOut = new Float32Array(totalVerts * 3);
  const skinIdxOut = new Float32Array(totalVerts * 4);
  const skinWgtOut = new Float32Array(totalVerts * 4);
  const slotOut = new Float32Array(totalVerts);

  let vOffset = 0;
  for (let i = 0; i < geoms.length; i++) {
    const g = geoms[i];
    const cnt = g.attributes.position.count;
    posOut.set(g.attributes.position.array, vOffset * 3);
    normOut.set(g.attributes.normal.array, vOffset * 3);
    colOut.set(g.attributes.color.array, vOffset * 3);
    skinIdxOut.set(g.attributes.skinIndex.array, vOffset * 4);
    skinWgtOut.set(g.attributes.skinWeight.array, vOffset * 4);
    slotOut.fill(i, vOffset, vOffset + cnt);
    vOffset += cnt;
  }

  const out = new THREE.BufferGeometry();
  out.setAttribute("position", new THREE.BufferAttribute(posOut, 3));
  out.setAttribute("normal", new THREE.BufferAttribute(normOut, 3));
  out.setAttribute("color", new THREE.BufferAttribute(colOut, 3));
  out.setAttribute("skinIndex", new THREE.Float32BufferAttribute(skinIdxOut, 4));
  out.setAttribute("skinWeight", new THREE.Float32BufferAttribute(skinWgtOut, 4));
  out.setAttribute("aHeroSlot", new THREE.Float32BufferAttribute(slotOut, 1));
  out.boundingSphere = new THREE.Sphere(new THREE.Vector3(0, 1.25, 0), 120.0);
  return out;
}

function qFromEuler(rx, ry, rz) {
  const q = new THREE.Quaternion().setFromEuler(new THREE.Euler(rx, ry, rz, "XYZ"));
  return [q.x, q.y, q.z, q.w];
}

function rotTrack(boneName, times, eulerTriples) {
  const values = new Float32Array(times.length * 4);
  for (let i = 0; i < times.length; i++) {
    const [rx, ry, rz] = eulerTriples[i];
    const q = qFromEuler(rx, ry, rz);
    values[i * 4] = q[0];
    values[i * 4 + 1] = q[1];
    values[i * 4 + 2] = q[2];
    values[i * 4 + 3] = q[3];
  }
  return new THREE.QuaternionKeyframeTrack(boneName + ".quaternion", times, values);
}

function posTrack(boneName, times, vecTriples) {
  const values = new Float32Array(times.length * 3);
  for (let i = 0; i < times.length; i++) {
    values[i * 3] = vecTriples[i][0];
    values[i * 3 + 1] = vecTriples[i][1];
    values[i * 3 + 2] = vecTriples[i][2];
  }
  return new THREE.VectorKeyframeTrack(boneName + ".position", times, values);
}

export function getHeroAnimationClips() {
  if (_sharedClips) return _sharedClips;

  const tIdle = [0, 0.8, 1.6];
  const clipIdle = new THREE.AnimationClip("Idle", 1.6, [
    posTrack("Pelvis", tIdle, [[0, 0.96, 0], [0, 0.99, 0], [0, 0.96, 0]]),
    rotTrack("Torso", tIdle, [[0.04, -0.14, 0], [0.01, -0.10, 0], [0.04, -0.14, 0]]),
    rotTrack("ShoulderL", tIdle, [[-0.22, 0, 0.16], [-0.28, 0, 0.20], [-0.22, 0, 0.16]]),
    rotTrack("ForearmL", tIdle, [[-0.45, 0, 0], [-0.52, 0, 0], [-0.45, 0, 0]]),
    rotTrack("ShoulderR", tIdle, [[-0.32, 0.15, -0.18], [-0.25, 0.12, -0.22], [-0.32, 0.15, -0.18]]),
    rotTrack("ForearmR", tIdle, [[-0.38, 0, 0], [-0.30, 0, 0], [-0.38, 0, 0]]),
    rotTrack("CapeTop", tIdle, [[0.14, 0, 0], [0.24, 0.04, 0], [0.14, 0, 0]]),
    rotTrack("CapeBot", tIdle, [[0.10, 0, 0], [0.22, -0.05, 0], [0.10, 0, 0]]),
    rotTrack("ThighL", tIdle, [[-0.08, 0, -0.05], [-0.05, 0, -0.05], [-0.08, 0, -0.05]]),
    rotTrack("CalfL", tIdle, [[0.14, 0, 0], [0.09, 0, 0], [0.14, 0, 0]]),
    rotTrack("ThighR", tIdle, [[0.08, 0, 0.05], [0.05, 0, 0.05], [0.08, 0, 0.05]]),
    rotTrack("CalfR", tIdle, [[0.10, 0, 0], [0.06, 0, 0], [0.10, 0, 0]])
  ]);

  const tRun = [0, 0.14, 0.28, 0.42, 0.56];
  const clipRun = new THREE.AnimationClip("Run", 0.56, [
    posTrack("Pelvis", tRun, [[0, 0.93, 0], [0, 1.01, 0], [0, 0.93, 0], [0, 1.01, 0], [0, 0.93, 0]]),
    rotTrack("Torso", tRun, [[0.24, 0.16, 0], [0.22, 0, 0], [0.24, -0.16, 0], [0.22, 0, 0], [0.24, 0.16, 0]]),
    rotTrack("Head", tRun, [[-0.16, -0.10, 0], [-0.14, 0, 0], [-0.16, 0.10, 0], [-0.14, 0, 0], [-0.16, -0.10, 0]]),
    rotTrack("ShoulderL", tRun, [[0.62, 0, 0.15], [0, 0, 0.15], [-0.72, 0, 0.15], [0, 0, 0.15], [0.62, 0, 0.15]]),
    rotTrack("ForearmL", tRun, [[-0.55, 0, 0], [-0.70, 0, 0], [-0.85, 0, 0], [-0.70, 0, 0], [-0.55, 0, 0]]),
    rotTrack("ShoulderR", tRun, [[-0.65, 0, -0.18], [-0.10, 0, -0.18], [0.52, 0, -0.18], [-0.10, 0, -0.18], [-0.65, 0, -0.18]]),
    rotTrack("ForearmR", tRun, [[-0.72, 0, 0], [-0.55, 0, 0], [-0.45, 0, 0], [-0.55, 0, 0], [-0.72, 0, 0]]),
    rotTrack("ThighL", tRun, [[-0.78, 0, 0], [0.05, 0, 0], [0.68, 0, 0], [-0.10, 0, 0], [-0.78, 0, 0]]),
    rotTrack("CalfL", tRun, [[0.22, 0, 0], [0.85, 0, 0], [0.18, 0, 0], [0.12, 0, 0], [0.22, 0, 0]]),
    rotTrack("ThighR", tRun, [[0.68, 0, 0], [-0.10, 0, 0], [-0.78, 0, 0], [0.05, 0, 0], [0.68, 0, 0]]),
    rotTrack("CalfR", tRun, [[0.18, 0, 0], [0.12, 0, 0], [0.22, 0, 0], [0.85, 0, 0], [0.18, 0, 0]]),
    rotTrack("CapeTop", tRun, [[0.58, 0.05, 0], [0.68, 0, 0], [0.58, -0.05, 0], [0.68, 0, 0], [0.58, 0.05, 0]]),
    rotTrack("CapeBot", tRun, [[0.34, -0.08, 0], [0.46, 0, 0], [0.34, 0.08, 0], [0.46, 0, 0], [0.34, -0.08, 0]])
  ]);

  const tAtk1 = [0, 0.11, 0.23, 0.42];
  const clipAttack1 = new THREE.AnimationClip("Attack1", 0.42, [
    rotTrack("Torso", tAtk1, [[0.05, -0.45, 0], [-0.08, -0.68, 0], [0.24, 0.65, 0], [0.04, -0.14, 0]]),
    rotTrack("ShoulderR", tAtk1, [[-0.4, 0, -0.2], [-1.75, -0.35, -0.45], [0.35, 0.55, -0.25], [-0.32, 0.15, -0.18]]),
    rotTrack("ForearmR", tAtk1, [[-0.4, 0, 0], [-0.75, 0, 0], [-0.10, 0, 0], [-0.38, 0, 0]]),
    rotTrack("HandR", tAtk1, [[0, 0, 0], [-0.3, 0, 0], [0.55, 0, -0.25], [0, 0, 0]]),
    rotTrack("ShoulderL", tAtk1, [[-0.3, 0, 0.2], [-0.55, 0.2, 0.3], [0.35, -0.3, 0.4], [-0.22, 0, 0.16]]),
    rotTrack("CapeTop", tAtk1, [[0.18, 0, 0], [0.32, 0.28, 0], [0.52, -0.35, 0], [0.16, 0, 0]])
  ]);

  const tAtk2 = [0, 0.11, 0.24, 0.42];
  const clipAttack2 = new THREE.AnimationClip("Attack2", 0.42, [
    rotTrack("Torso", tAtk2, [[0.12, 0.48, 0], [0.05, 0.72, 0], [0.22, -0.72, 0], [0.04, -0.14, 0]]),
    rotTrack("ShoulderR", tAtk2, [[0.1, 0.4, -0.2], [0.25, 0.85, -0.65], [-1.05, -0.65, -0.30], [-0.32, 0.15, -0.18]]),
    rotTrack("ShoulderL", tAtk2, [[-0.4, 0, 0.2], [-1.35, 0.3, 0.45], [0.28, -0.45, 0.25], [-0.22, 0, 0.16]]),
    rotTrack("HandR", tAtk2, [[0, 0, 0], [0.25, 0.4, 0], [0.45, -0.35, 0.2], [0, 0, 0]]),
    rotTrack("CapeTop", tAtk2, [[0.2, 0, 0], [0.38, -0.3, 0], [0.55, 0.35, 0], [0.16, 0, 0]])
  ]);

  const tSk1 = [0, 0.14, 0.28, 0.48];
  const clipSkill1 = new THREE.AnimationClip("Skill1", 0.48, [
    posTrack("Pelvis", tSk1, [[0, 0.96, 0], [0, 0.86, -0.08], [0, 0.94, 0.14], [0, 0.96, 0]]),
    rotTrack("Torso", tSk1, [[0.04, -0.14, 0], [-0.22, -0.52, 0], [0.34, 0.42, 0], [0.04, -0.14, 0]]),
    rotTrack("ShoulderR", tSk1, [[-0.32, 0, -0.2], [-2.25, -0.2, -0.15], [0.22, 0.28, -0.15], [-0.32, 0.15, -0.18]]),
    rotTrack("ShoulderL", tSk1, [[-0.22, 0, 0.2], [-1.95, 0.35, 0.15], [0.15, -0.2, 0.35], [-0.22, 0, 0.16]]),
    rotTrack("HandR", tSk1, [[0, 0, 0], [-0.45, 0, 0], [0.68, 0, 0], [0, 0, 0]]),
    rotTrack("CapeTop", tSk1, [[0.15, 0, 0], [0.10, 0.15, 0], [0.72, -0.15, 0], [0.15, 0, 0]])
  ]);

  const tSk2 = [0, 0.15, 0.32, 0.46];
  const clipSkill2 = new THREE.AnimationClip("Skill2", 0.46, [
    posTrack("Pelvis", tSk2, [[0, 0.96, 0], [0, 0.82, 0.18], [0, 0.92, 0.05], [0, 0.96, 0]]),
    rotTrack("Torso", tSk2, [[0.42, 0, 0], [0.55, 1.9, 0], [0.32, 4.1, 0], [0.04, 6.14, 0]]),
    rotTrack("ShoulderR", tSk2, [[0.2, 0, -1.1], [0, 0, -1.35], [0, 0, -1.25], [-0.32, 0.15, -0.18]]),
    rotTrack("ShoulderL", tSk2, [[0.2, 0, 1.1], [0, 0, 1.35], [0, 0, 1.25], [-0.22, 0, 0.16]]),
    rotTrack("CapeTop", tSk2, [[0.78, 0, 0], [0.92, -0.4, 0], [0.85, 0.4, 0], [0.18, 0, 0]])
  ]);

  const tUlt = [0, 0.12, 0.34, 0.50, 0.72];
  const clipUlt = new THREE.AnimationClip("Ult", 0.72, [
    posTrack("Root", tUlt, [[0, 0, 0], [0, -0.12, 0], [0, 2.35, 0], [0, 0.0, 0], [0, 0, 0]]),
    posTrack("Pelvis", tUlt, [[0, 0.96, 0], [0, 0.76, 0], [0, 1.04, 0], [0, 0.72, 0.12], [0, 0.96, 0]]),
    rotTrack("Torso", tUlt, [[0.1, 0, 0], [0.35, 0, 0], [-0.28, 0, 0], [0.52, 0, 0], [0.04, -0.14, 0]]),
    rotTrack("ShoulderR", tUlt, [[-0.3, 0, -0.2], [0.35, 0, -0.4], [-2.55, -0.2, -0.1], [0.38, 0.15, -0.2], [-0.32, 0.15, -0.18]]),
    rotTrack("ShoulderL", tUlt, [[-0.2, 0, 0.2], [0.35, 0, 0.4], [-2.45, 0.2, 0.1], [0.32, -0.15, 0.2], [-0.22, 0, 0.16]]),
    rotTrack("HandR", tUlt, [[0, 0, 0], [0, 0, 0], [-0.45, 0, 0], [0.75, 0, 0], [0, 0, 0]]),
    rotTrack("ThighL", tUlt, [[-0.1, 0, 0], [-0.65, 0, 0], [-0.55, 0, -0.15], [-0.72, 0, -0.15], [-0.08, 0, -0.05]]),
    rotTrack("ThighR", tUlt, [[0.1, 0, 0], [-0.55, 0, 0], [0.35, 0, 0.15], [-0.45, 0, 0.15], [0.08, 0, 0.05]]),
    rotTrack("CapeTop", tUlt, [[0.2, 0, 0], [0.3, 0, 0], [0.95, 0, 0], [0.15, 0, 0], [0.16, 0, 0]])
  ]);

  const tDie = [0, 0.22, 0.50, 0.65];
  const clipDeath = new THREE.AnimationClip("Death", 0.65, [
    posTrack("Pelvis", tDie, [[0, 0.96, 0], [0, 0.82, -0.15], [0, 0.24, -0.45], [0, 0.18, -0.52]]),
    rotTrack("Pelvis", tDie, [[0, 0, 0], [-0.42, 0.15, 0], [-1.38, 0.22, 0], [-1.52, 0.22, 0]]),
    rotTrack("ShoulderR", tDie, [[-0.3, 0, -0.2], [-0.9, 0, -0.8], [0.1, 0, -1.35], [0.1, 0, -1.42]]),
    rotTrack("ShoulderL", tDie, [[-0.2, 0, 0.2], [-0.8, 0, 0.8], [0.1, 0, 1.35], [0.1, 0, 1.42]]),
    rotTrack("Head", tDie, [[0, 0, 0], [-0.35, 0, 0], [0.2, 0.3, 0], [0.25, 0.35, 0]])
  ]);

  _sharedClips = {
    Idle: clipIdle,
    Run: clipRun,
    Attack1: clipAttack1,
    Attack2: clipAttack2,
    Skill1: clipSkill1,
    Skill2: clipSkill2,
    Ult: clipUlt,
    Death: clipDeath
  };
  return _sharedClips;
}

function markInstancedMatrixRange(mesh, activeCount) {
  mesh.count = activeCount;
  if (activeCount <= 0) return;
  const attr = mesh.instanceMatrix;
  if (typeof attr.clearUpdateRanges === "function") {
    attr.clearUpdateRanges();
    attr.addUpdateRange(0, activeCount * 16);
  }
  attr.needsUpdate = true;
}

/**
 * Detached 16-bone skeletal animation state machine for a single hero.
 * Rendering is batched across all heroes via `BatchedHeroRenderer`.
 */
export class HeroRig {
  constructor(_scene, classId, team, isPlayer = false) {
    this.classId = classId;
    this.team = team;
    this.isPlayer = isPlayer;
    this.clsScale = (HERO_CLASSES[classId] && HERO_CLASSES[classId].scale) || 1.0;

    this.bones = [];
    for (let i = 0; i < BONE_SPEC.length; i++) {
      const spec = BONE_SPEC[i];
      const bone = new THREE.Bone();
      bone.name = spec.name;
      bone.position.set(spec.pos[0], spec.pos[1], spec.pos[2]);
      this.bones.push(bone);
      if (spec.parent >= 0) {
        this.bones[spec.parent].add(bone);
      }
    }
    this.rootBone = this.bones[0];
    this.rootBone.updateMatrixWorld(true);
    this.skeleton = new THREE.Skeleton(this.bones);

    this.mixer = new THREE.AnimationMixer(this.rootBone);
    const clips = getHeroAnimationClips();
    this.actions = {};
    const names = Object.keys(clips);
    for (let i = 0; i < names.length; i++) {
      const name = names[i];
      const act = this.mixer.clipAction(clips[name]);
      if (name !== "Idle" && name !== "Run") {
        act.setLoop(THREE.LoopOnce, 1);
        act.clampWhenFinished = true;
      }
      this.actions[name] = act;
    }

    this.currentState = "Idle";
    this.actions.Idle.play();
    this.oneShotTimer = 0;
    this.mixer.update(0.001);
    this.rootBone.updateMatrixWorld(true);
    this.skeleton.update();
  }

  rebuildClass(newClassId) {
    if (newClassId === this.classId) return;
    this.classId = newClassId;
    this.clsScale = (HERO_CLASSES[newClassId] && HERO_CLASSES[newClassId].scale) || 1.0;
  }

  playState(stateName, durationHold = 0, timeScale = 1.0) {
    const next = this.actions[stateName];
    if (!next) return;

    if (this.currentState === stateName) {
      next.timeScale = timeScale;
      if (stateName !== "Idle" && stateName !== "Run" && durationHold > 0) {
        next.reset().play();
        this.oneShotTimer = durationHold;
      }
      return;
    }

    const prev = this.actions[this.currentState];
    this.currentState = stateName;
    next.reset();
    next.timeScale = timeScale;
    next.play();
    if (prev) {
      prev.crossFadeTo(next, 0.12, false);
    }
    if (durationHold > 0) {
      this.oneShotTimer = durationHold;
    }
  }

  /**
   * Advance skeletal animation state machine & compute 16 bone skinning matrices if visible.
   * Returns true if the hero should be drawn this frame.
   */
  stepSkeleton(hero, dt, viewerTeam, focusX, focusZ) {
    if (!hero.alive && this.currentState === "Death" && hero.respawnTimer < hero.respawnMax - 0.85) {
      return false;
    }

    const hiddenFromViewer = hero.inBush >= 0 && hero.team !== viewerTeam && !hero.revealedToEnemy;
    if (hiddenFromViewer && hero.alive) {
      return false;
    }

    if (!hero.alive) {
      if (this.currentState !== "Death") {
        this.oneShotTimer = 0;
        this.playState("Death", 0, 1.0);
      }
    } else {
      if (this.oneShotTimer > 0) {
        this.oneShotTimer = Math.max(0, this.oneShotTimer - dt);
      }
      if (this.oneShotTimer <= 0) {
        if (hero.moveSpeedCur > 0.35) {
          const rate = Math.max(0.75, Math.min(1.55, hero.moveSpeedCur / 6.0));
          this.playState("Run", 0, rate);
        } else {
          this.playState("Idle", 0, 1.0);
        }
      }
    }

    if (!this.isPlayer && (Math.abs(hero.x - focusX) > 25.0 || Math.abs(hero.z - focusZ) > 19.0)) {
      return false;
    }

    this.mixer.update(dt);
    this.rootBone.updateMatrixWorld(true);
    this.skeleton.update();
    return true;
  }

  dispose() {
    this.mixer.stopAllAction();
  }
}

// ============================================================================
// Unified Batched Hero Renderer (1 SINGLE Draw Call + 0 bufferSubData/frame for ALL 10..20 Heroes!)
// Packs 16 bone matrices (texels 0..63) + world matrix (texels 64..67) + [hitFlash, alpha, visible, 0] (texel 68)
// into ONE 72x20 RGBA32F DataTexture (23 KB), preserving full 5-class 16-bone AnimationMixer fidelity!
// ============================================================================
const MAX_HERO_SLOTS = 20;
const BONE_TEX_WIDTH = 72;
const BONE_ROW_FLOATS = BONE_TEX_WIDTH * 4; // 288 floats per hero row
const _hMat = new THREE.Matrix4();
const _hPos = new THREE.Vector3();
const _hQuat = new THREE.Quaternion();
const _hScale = new THREE.Vector3();
const _hEuler = new THREE.Euler();

export class BatchedHeroRenderer {
  constructor(scene) {
    this.scene = scene;
    this.boneAtlasData = new Float32Array(BONE_ROW_FLOATS * MAX_HERO_SLOTS);
    for (let s = 0; s < MAX_HERO_SLOTS; s++) {
      const row = s * BONE_ROW_FLOATS;
      for (let b = 0; b < 17; b++) {
        const base = row + b * 16;
        this.boneAtlasData[base] = 1;
        this.boneAtlasData[base + 5] = 1;
        this.boneAtlasData[base + 10] = 1;
        this.boneAtlasData[base + 15] = 1;
      }
    }
    this.boneTexture = new THREE.DataTexture(
      this.boneAtlasData,
      BONE_TEX_WIDTH,
      MAX_HERO_SLOTS,
      THREE.RGBAFormat,
      THREE.FloatType
    );
    this.boneTexture.minFilter = THREE.NearestFilter;
    this.boneTexture.magFilter = THREE.NearestFilter;
    this.boneTexture.generateMipmaps = false;
    this.boneTexture.needsUpdate = true;

    this.material = createHokUnifiedHeroMaterial(this.boneTexture);
    this.heroMesh = null;
    this._rosterKey = "";
  }

  getInstancedMeshes() {
    return [];
  }

  syncRoster(heroes) {
    let key = "";
    const count = Math.min(heroes.length, MAX_HERO_SLOTS);
    for (let i = 0; i < count; i++) {
      key += heroes[i].classId + heroes[i].team + ",";
    }
    if (key === this._rosterKey && this.heroMesh) return;
    this._rosterKey = key;

    const geom = buildUnifiedRosterGeometry(heroes.slice(0, count));
    if (!this.heroMesh) {
      this.heroMesh = new THREE.Mesh(geom, this.material);
      this.heroMesh.frustumCulled = false;
      this.heroMesh.renderOrder = 2;
      this.heroMesh.matrixAutoUpdate = false;
      this.heroMesh.updateMatrix();
      this.scene.add(this.heroMesh);
    } else {
      const oldGeom = this.heroMesh.geometry;
      this.heroMesh.geometry = geom;
      if (oldGeom) oldGeom.dispose();
    }
  }

  update(heroes, dt, viewerTeam, focusX = 0, focusZ = 0) {
    this.syncRoster(heroes);
    const count = Math.min(heroes.length, MAX_HERO_SLOTS);
    let anyVisible = false;

    for (let i = 0; i < count; i++) {
      const h = heroes[i];
      const rig = h.rig;
      const row = i * BONE_ROW_FLOATS;
      const metaOff = row + 272; // texel 68

      if (!rig.stepSkeleton(h, dt, viewerTeam, focusX, focusZ)) {
        this.boneAtlasData[metaOff + 2] = 0.0;
        continue;
      }

      anyVisible = true;
      this.boneAtlasData.set(rig.skeleton.boneMatrices, row);

      _hPos.set(h.x, h.groundY + h.airborneY, h.z);
      _hEuler.set(0, h.facing, 0);
      _hQuat.setFromEuler(_hEuler);
      _hScale.setScalar(rig.clsScale);
      _hMat.compose(_hPos, _hQuat, _hScale);
      this.boneAtlasData.set(_hMat.elements, row + 256);

      this.boneAtlasData[metaOff] = h.hitFlash > 0 ? 1.0 : 0.0;
      this.boneAtlasData[metaOff + 1] = h.alive && h.inBush >= 0 ? 0.46 : 1.0;
      this.boneAtlasData[metaOff + 2] = 1.0;
      this.boneAtlasData[metaOff + 3] = 0.0;
    }

    if (this.heroMesh) {
      this.heroMesh.visible = anyVisible;
    }
    if (anyVisible) {
      this.boneTexture.needsUpdate = true;
    }
  }
}

// ============================================================================
// Unified Ground Decal Renderer (1 SINGLE Draw Call + 1 bufferSubData for ALL Blob Shadows,
// Hero Foot Rings, Target Lock Ring, and Structure Warning Range Rings!)
// Encodes decalType in instanceMatrix[0][3]:
//   0=blobShadow, 1=playerGoldRing, 2=blueRing, 3=redRing, 4=lockRedRing,
//   5=towerBlueRange, 6=towerAmberRange, 7=towerOrangeWarn, 8=towerRedDanger
// ============================================================================
const MAX_GROUND_DECALS = 80;

export class BatchedBlobShadowRenderer {
  constructor(scene) {
    this.scene = scene;
    const geom = new THREE.PlaneGeometry(2.0, 2.0);
    geom.rotateX(-Math.PI / 2);
    const mat = new THREE.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      vertexShader: `
        varying vec2 vUv;
        varying float vKind;
        void main() {
          vUv = uv;
          vKind = instanceMatrix[0][3];
          vec3 objPos = mat3(instanceMatrix) * position + instanceMatrix[3].xyz;
          gl_Position = projectionMatrix * viewMatrix * (modelMatrix * vec4(objPos, 1.0));
        }
      `,
      fragmentShader: `
        varying vec2 vUv;
        varying float vKind;
        void main() {
          vec2 p = (vUv - 0.5) * 2.0;
          float r2 = dot(p, p);
          if (r2 > 1.0) discard;
          if (vKind < 0.5) {
            float alpha = smoothstep(1.0, 0.08, r2) * 0.44;
            gl_FragColor = vec4(0.02, 0.05, 0.09, alpha);
          } else if (vKind > 4.5) {
            float r = sqrt(r2);
            float ring = smoothstep(0.962, 0.978, r) * smoothstep(1.0, 0.990, r);
            if (ring < 0.01) discard;
            vec3 col = vKind < 5.5
              ? vec3(0.22, 0.74, 0.97)
              : (vKind < 6.5
                ? vec3(0.96, 0.62, 0.04)
                : (vKind < 7.5 ? vec3(1.0, 0.42, 0.21) : vec3(1.0, 0.18, 0.18)));
            gl_FragColor = vec4(col, ring * 0.34);
          } else {
            float r = sqrt(r2);
            float inner = vKind > 3.5 ? 0.82 : 0.80;
            float ring = smoothstep(inner - 0.04, inner + 0.02, r) * smoothstep(1.0, 0.94, r);
            if (ring < 0.01) discard;
            vec3 col = vKind < 1.5
              ? vec3(0.96, 0.83, 0.53)
              : (vKind < 2.5
                ? vec3(0.22, 0.74, 0.97)
                : (vKind < 3.5 ? vec3(0.96, 0.25, 0.37) : vec3(1.0, 0.30, 0.31)));
            float a = vKind > 3.5 ? 0.78 : 0.66;
            gl_FragColor = vec4(col, ring * a);
          }
        }
      `
    });
    this.mesh = new THREE.InstancedMesh(geom, mat, MAX_GROUND_DECALS);
    this.mesh.count = 0;
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = 1;
    this.mesh.matrixAutoUpdate = false;
    this.mesh.updateMatrix();
    this.scene.add(this.mesh);
  }

  update(heroes, minions, structures, viewerTeam, focusX = 0, focusZ = 0, lockTarget = null, timeSec = 0) {
    let count = 0;
    _hQuat.identity();

    // 1. Structure shadows + warning range rings
    for (let i = 0; i < structures.length && count < MAX_GROUND_DECALS; i++) {
      const st = structures[i];
      if (!st.alive) continue;
      if (Math.abs(st.x - focusX) > 30.0 || Math.abs(st.z - focusZ) > 24.0) continue;
      const rad = st.kind === "crystal" ? 3.2 : 2.35;
      _hPos.set(st.x + 0.25, 0.045, st.z - 0.30);
      _hScale.set(rad, 1, rad * 0.88);
      _hMat.compose(_hPos, _hQuat, _hScale);
      _hMat.elements[3] = 0.0;
      this.mesh.setMatrixAt(count++, _hMat);

      if (count < MAX_GROUND_DECALS) {
        const hasHeroTarget = Boolean(st.lockedTarget && st.lockedTarget.isHero && st.lockedTarget.alive);
        const isEnemyStructure = st.team !== viewerTeam;
        const rKind = (hasHeroTarget && st.lockedTarget.isPlayer)
          ? 8.0
          : (st.lockedTarget && st.lockedTarget.alive)
          ? (isEnemyStructure ? 7.0 : 5.0)
          : (isEnemyStructure ? 6.0 : 5.0);
        _hPos.set(st.x, 0.09, st.z);
        _hScale.set(st.range, 1, st.range);
        _hMat.compose(_hPos, _hQuat, _hScale);
        _hMat.elements[3] = rKind;
        this.mesh.setMatrixAt(count++, _hMat);
      }
    }

    // 2. Visible Hero shadows + team/protagonist foot rings
    for (let i = 0; i < heroes.length && count < MAX_GROUND_DECALS; i++) {
      const h = heroes[i];
      if (!h.alive) continue;
      if (h.inBush >= 0 && h.team !== viewerTeam && !h.revealedToEnemy) continue;
      if (!h.isPlayer && (Math.abs(h.x - focusX) > 25.0 || Math.abs(h.z - focusZ) > 19.0)) continue;
      const clsScale = h.rig ? h.rig.clsScale : 1.0;
      const airShrink = Math.max(0.45, 1.0 - (h.airborneY || 0) * 0.18);
      const rad = 1.02 * clsScale * airShrink;
      _hPos.set(h.x + 0.18, h.groundY + 0.048, h.z - 0.22);
      _hScale.set(rad, 1, rad * 0.84);
      _hMat.compose(_hPos, _hQuat, _hScale);
      _hMat.elements[3] = 0.0;
      this.mesh.setMatrixAt(count++, _hMat);

      if (count < MAX_GROUND_DECALS) {
        const rScale = (h.isPlayer ? 1.08 : 0.86) * clsScale;
        _hPos.set(h.x, h.groundY + 0.065, h.z);
        _hScale.set(rScale, 1, rScale);
        _hMat.compose(_hPos, _hQuat, _hScale);
        _hMat.elements[3] = h.isPlayer ? 1.0 : (h.team === 0 ? 2.0 : 3.0);
        this.mesh.setMatrixAt(count++, _hMat);
      }
    }

    // 3. Target Lock Ring (merged into the same single Draw Call!)
    if (lockTarget && lockTarget.alive && count < MAX_GROUND_DECALS) {
      const lr = (lockTarget.radius || 0.85) * (1.28 + 0.09 * Math.sin(timeSec * 9));
      _hPos.set(lockTarget.x, 0.24, lockTarget.z);
      _hScale.set(lr, 1, lr);
      _hMat.compose(_hPos, _hQuat, _hScale);
      _hMat.elements[3] = 4.0;
      this.mesh.setMatrixAt(count++, _hMat);
    }

    // 4. Visible Minion shadows
    for (let i = 0; i < minions.length && count < MAX_GROUND_DECALS; i++) {
      const m = minions[i];
      if (!m.alive) continue;
      if (Math.abs(m.x - focusX) > 25.0 || Math.abs(m.z - focusZ) > 19.0) continue;
      _hPos.set(m.x + 0.12, m.groundY + 0.045, m.z - 0.15);
      _hScale.set(0.62, 1, 0.52);
      _hMat.compose(_hPos, _hQuat, _hScale);
      _hMat.elements[3] = 0.0;
      this.mesh.setMatrixAt(count++, _hMat);
    }

    markInstancedMatrixRange(this.mesh, count);
  }
}

// ============================================================================
// Batched Minion Renderer (2 Dual-Team InstancedMeshes for ALL Blue/Red Melee & Caster Minions!)
// Encodes team (0=Blue, 1=Red) in instanceMatrix[0][3] -> 2 DCs + 2 bufferSubData instead of 4 + 4!
// ============================================================================
const MAX_MINIONS_PER_BUCKET = 36;
const _mMat = new THREE.Matrix4();
const _mPos = new THREE.Vector3();
const _mQuat = new THREE.Quaternion();
const _mScale = new THREE.Vector3();
const _mEuler = new THREE.Euler();

function buildMinionGeometry(isCaster, team) {
  const isBlue = team === 0;
  const mainCol = isBlue ? 0x2563eb : 0xdc2626;
  const accentCol = isBlue ? 0x38e8ff : 0xfb923c;
  const parts = [];

  if (!isCaster) {
    const body = new THREE.CylinderGeometry(0.24, 0.22, 0.62, 6);
    body.translate(0, 0.48, 0);
    parts.push(tagColoredPart(body, mainCol));

    const head = new THREE.BoxGeometry(0.24, 0.24, 0.24);
    head.translate(0, 0.92, 0);
    parts.push(tagColoredPart(head, 0xf1cfa8));

    const helm = new THREE.ConeGeometry(0.26, 0.24, 6);
    helm.translate(0, 1.12, 0);
    parts.push(tagColoredPart(helm, 0xf2c96b));

    const shield = new THREE.BoxGeometry(0.10, 0.52, 0.42);
    shield.translate(-0.29, 0.54, 0.14);
    parts.push(tagColoredPart(shield, accentCol));

    const sword = new THREE.BoxGeometry(0.08, 0.08, 0.68);
    sword.translate(0.28, 0.52, 0.34);
    parts.push(tagColoredPart(sword, 0xe2e8f0));
  } else {
    const robe = new THREE.ConeGeometry(0.32, 0.92, 6);
    robe.translate(0, 0.46, 0);
    parts.push(tagColoredPart(robe, mainCol));

    const hood = new THREE.ConeGeometry(0.22, 0.44, 6);
    hood.rotateX(-0.2);
    hood.translate(0, 1.08, -0.03);
    parts.push(tagColoredPart(hood, 0xf2c96b));

    const staff = new THREE.CylinderGeometry(0.03, 0.03, 1.05, 5);
    staff.rotateX(0.25);
    staff.translate(0.26, 0.66, 0.18);
    parts.push(tagColoredPart(staff, 0x94a3b8));

    const orb = new THREE.OctahedronGeometry(0.13, 0);
    orb.translate(0.26, 1.18, 0.31);
    parts.push(tagColoredPart(orb, accentCol));
  }

  return mergeGeometries(parts);
}

function buildDualTeamMinionGeometry(isCaster) {
  const gBlue = buildMinionGeometry(isCaster, 0);
  const gRed = buildMinionGeometry(isCaster, 1);
  gBlue.setAttribute("aColorRed", gRed.attributes.color);
  return gBlue;
}

export class BatchedMinionRenderer {
  constructor(scene) {
    this.scene = scene;
    const mat = createHokDualTeamInstancedMaterial({
      specPower: 22.0,
      specStrength: 0.28
    });

    this.buckets = {
      melee: new THREE.InstancedMesh(buildDualTeamMinionGeometry(false), mat, MAX_MINIONS_PER_BUCKET),
      mage:  new THREE.InstancedMesh(buildDualTeamMinionGeometry(true),  mat, MAX_MINIONS_PER_BUCKET)
    };

    const keys = Object.keys(this.buckets);
    for (let i = 0; i < keys.length; i++) {
      const m = this.buckets[keys[i]];
      m.count = 0;
      m.frustumCulled = false;
      m.matrixAutoUpdate = false;
      m.updateMatrix();
      this.scene.add(m);
    }
    this.clock = 0;
  }

  getInstancedMeshes() {
    return [this.buckets.melee, this.buckets.mage];
  }

  update(minions, dt, focusX = 0, focusZ = 0) {
    this.clock += dt;
    let cM = 0;
    let cC = 0;

    for (let i = 0; i < minions.length; i++) {
      const m = minions[i];
      if (!m.alive) continue;
      if (Math.abs(m.x - focusX) > 25.0 || Math.abs(m.z - focusZ) > 19.0) continue;

      const strideBob = m.moving ? Math.abs(Math.sin(this.clock * 11 + m.id)) * 0.11 : 0;
      const atkPitch = m.attackAnim > 0 ? Math.sin(m.attackAnim * Math.PI * 4) * 0.38 : 0;

      _mPos.set(m.x, m.groundY + strideBob + (m.airborneY || 0), m.z);
      _mEuler.set(atkPitch, m.facing, 0, "YXZ");
      _mQuat.setFromEuler(_mEuler);
      _mScale.set(1, 1, 1);
      _mMat.compose(_mPos, _mQuat, _mScale);
      _mMat.elements[3] = m.team === 1 ? 1.0 : 0.0;

      if (!m.isCaster && cM < MAX_MINIONS_PER_BUCKET) {
        this.buckets.melee.setMatrixAt(cM++, _mMat);
      } else if (m.isCaster && cC < MAX_MINIONS_PER_BUCKET) {
        this.buckets.mage.setMatrixAt(cC++, _mMat);
      }
    }

    markInstancedMatrixRange(this.buckets.melee, cM);
    markInstancedMatrixRange(this.buckets.mage, cC);
  }
}
