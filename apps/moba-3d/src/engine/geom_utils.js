// Lightweight offline BufferGeometry merger & skinned-part tagger (zero external addon imports).
import * as THREE from "../../vendor/three.module.min.js";

/**
 * Paint uniform vertex RGB color + optional 2-bone skin weights onto a BufferGeometry (in-place).
 * Converts indexed geometry to non-indexed or preserves index cleanly.
 */
export function tagSkinnedPart(geom, hexColor, boneA, weightA = 1.0, boneB = 0, weightB = 0.0) {
  const g = geom.index ? geom.toNonIndexed() : geom;
  g.computeVertexNormals();
  const count = g.attributes.position.count;

  const col = new THREE.Color(hexColor);
  const colors = new Float32Array(count * 3);
  // Use Float32 skinIndex so WebGL2/wgpu binds native Float32x4 directly with zero CPU vertex widening.
  const skinIndices = new Float32Array(count * 4);
  const skinWeights = new Float32Array(count * 4);

  for (let i = 0; i < count; i++) {
    colors[i * 3] = col.r;
    colors[i * 3 + 1] = col.g;
    colors[i * 3 + 2] = col.b;

    skinIndices[i * 4] = boneA;
    skinIndices[i * 4 + 1] = boneB;
    skinIndices[i * 4 + 2] = 0;
    skinIndices[i * 4 + 3] = 0;

    skinWeights[i * 4] = weightA;
    skinWeights[i * 4 + 1] = weightB;
    skinWeights[i * 4 + 2] = 0;
    skinWeights[i * 4 + 3] = 0;
  }

  g.setAttribute("color", new THREE.BufferAttribute(colors, 3));
  g.setAttribute("skinIndex", new THREE.Float32BufferAttribute(skinIndices, 4));
  g.setAttribute("skinWeight", new THREE.Float32BufferAttribute(skinWeights, 4));
  return g;
}

/**
 * Tag a static non-skinned part with uniform vertex RGB color.
 */
export function tagColoredPart(geom, hexColor) {
  const g = geom.index ? geom.toNonIndexed() : geom;
  g.computeVertexNormals();
  const count = g.attributes.position.count;
  const col = new THREE.Color(hexColor);
  const colors = new Float32Array(count * 3);
  for (let i = 0; i < count; i++) {
    colors[i * 3] = col.r;
    colors[i * 3 + 1] = col.g;
    colors[i * 3 + 2] = col.b;
  }
  g.setAttribute("color", new THREE.BufferAttribute(colors, 3));
  return g;
}

/**
 * Merge an array of BufferGeometries into a single BufferGeometry (preserving position, normal, uv, color, skinIndex, skinWeight).
 */
export function mergeGeometries(geoms) {
  const nonIndexed = geoms.map((g) => (g.index ? g.toNonIndexed() : g));
  let totalVerts = 0;
  let hasColor = true;
  let hasUv = true;
  let hasSkin = true;

  for (let i = 0; i < nonIndexed.length; i++) {
    const g = nonIndexed[i];
    if (!g.attributes.normal) g.computeVertexNormals();
    totalVerts += g.attributes.position.count;
    if (!g.attributes.color) hasColor = false;
    if (!g.attributes.uv) hasUv = false;
    if (!g.attributes.skinIndex || !g.attributes.skinWeight) hasSkin = false;
  }

  const posOut = new Float32Array(totalVerts * 3);
  const normOut = new Float32Array(totalVerts * 3);
  const uvOut = hasUv ? new Float32Array(totalVerts * 2) : null;
  const colOut = hasColor ? new Float32Array(totalVerts * 3) : null;
  const skinIdxOut = hasSkin ? new Float32Array(totalVerts * 4) : null;
  const skinWgtOut = hasSkin ? new Float32Array(totalVerts * 4) : null;

  let vOffset = 0;
  for (let i = 0; i < nonIndexed.length; i++) {
    const g = nonIndexed[i];
    const cnt = g.attributes.position.count;
    posOut.set(g.attributes.position.array, vOffset * 3);
    normOut.set(g.attributes.normal.array, vOffset * 3);
    if (uvOut) uvOut.set(g.attributes.uv.array, vOffset * 2);
    if (colOut) colOut.set(g.attributes.color.array, vOffset * 3);
    if (skinIdxOut) skinIdxOut.set(g.attributes.skinIndex.array, vOffset * 4);
    if (skinWgtOut) skinWgtOut.set(g.attributes.skinWeight.array, vOffset * 4);
    vOffset += cnt;
  }

  const out = new THREE.BufferGeometry();
  out.setAttribute("position", new THREE.BufferAttribute(posOut, 3));
  out.setAttribute("normal", new THREE.BufferAttribute(normOut, 3));
  if (uvOut) out.setAttribute("uv", new THREE.BufferAttribute(uvOut, 2));
  if (colOut) out.setAttribute("color", new THREE.BufferAttribute(colOut, 3));
  if (skinIdxOut) out.setAttribute("skinIndex", new THREE.Float32BufferAttribute(skinIdxOut, 4));
  if (skinWgtOut) out.setAttribute("skinWeight", new THREE.Float32BufferAttribute(skinWgtOut, 4));
  out.computeBoundingSphere();
  return out;
}
