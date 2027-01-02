// Procedural PBR & Rune Texture Bakery (100% offline, zero file:// CORS tainting, < 6 MB VRAM).
import * as THREE from "../../vendor/three.module.min.js";

function hash2(x, y) {
  const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453123;
  return n - Math.floor(n);
}

function valueNoise(x, y) {
  const xi = Math.floor(x);
  const yi = Math.floor(y);
  const xf = x - xi;
  const yf = y - yi;
  const u = xf * xf * (3 - 2 * xf);
  const v = yf * yf * (3 - 2 * yf);
  const a = hash2(xi, yi);
  const b = hash2(xi + 1, yi);
  const c = hash2(xi, yi + 1);
  const d = hash2(xi + 1, yi + 1);
  return (a * (1 - u) + b * u) * (1 - v) + (c * (1 - u) + d * u) * v;
}

function fbm(x, y) {
  return (
    valueNoise(x, y) * 0.55 +
    valueNoise(x * 2.03, y * 2.03) * 0.28 +
    valueNoise(x * 4.11, y * 4.11) * 0.17
  );
}

export function createArenaTextures() {
  // 1. Carved Canyon Slate Road Albedo + Tangent Normal + Roughness (256x256 DataTextures -> < 0.8 MB VRAM)
  // Note: U runs along the 114-unit lane length (repeat X=18), V runs across the 10.8-unit road width (repeat Y=1)
  // so we can bake golden Honor-of-Kings trim borders & central carved slate slabs directly!
  const size = 256;
  const heightField = new Float32Array(size * size);
  const albedoData = new Uint8Array(size * size * 4);
  const normalData = new Uint8Array(size * size * 4);
  const roughData = new Uint8Array(size * size * 4);

  const colsAlongU = 2;
  const rowsAcrossV = 4;
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const u = x / size;
      const v = y / size;

      // Golden ornamental border strips near v = 0.06 and v = 0.94
      const edgeDistV = Math.min(v, 1 - v);
      const isGoldTrim = edgeDistV > 0.045 && edgeDistV < 0.085;
      const isCenterInlay = Math.abs(v - 0.5) < 0.028;

      const rowIdx = Math.floor(v * rowsAcrossV);
      const stagger = (rowIdx % 2) * 0.5;
      const cu = (u * colsAlongU + stagger) % 1;
      const cv = (v * rowsAcrossV) % 1;

      const edgeX = Math.min(cu, 1 - cu);
      const edgeY = Math.min(cv, 1 - cv);
      const groove = Math.min(edgeX * 1.25, edgeY);
      const bevel = Math.min(1, Math.max(0, (groove - 0.045) / 0.075));

      const tileSeed = hash2(Math.floor(u * colsAlongU + stagger), rowIdx);
      const grain = fbm(u * 12 + tileSeed * 7, v * 12 + tileSeed * 3);
      const micro = valueNoise(u * 36, v * 36);
      const h = isGoldTrim ? 0.92 : bevel * (0.68 + grain * 0.25 + micro * 0.07);
      heightField[y * size + x] = h;

      const idx = (y * size + x) * 4;
      if (isGoldTrim) {
        albedoData[idx] = 196;
        albedoData[idx + 1] = 164;
        albedoData[idx + 2] = 94;
      } else if (isCenterInlay && bevel > 0.25) {
        albedoData[idx] = 74;
        albedoData[idx + 1] = 128;
        albedoData[idx + 2] = 148;
      } else {
        const baseLum = bevel < 0.22 ? 34 : (86 + tileSeed * 22 + grain * 28);
        albedoData[idx] = Math.min(255, Math.round(baseLum * 0.88));
        albedoData[idx + 1] = Math.min(255, Math.round(baseLum * 0.96));
        albedoData[idx + 2] = Math.min(255, Math.round(baseLum * 1.08));
      }
      albedoData[idx + 3] = 255;

      const rough = isGoldTrim ? 95 : (bevel < 0.22 ? 238 : Math.round(132 + (1 - grain) * 62));
      roughData[idx] = rough;
      roughData[idx + 1] = rough;
      roughData[idx + 2] = rough;
      roughData[idx + 3] = 255;
    }
  }

  const strength = 3.2;
  for (let y = 0; y < size; y++) {
    const ym = (y - 1 + size) % size;
    const yp = (y + 1) % size;
    for (let x = 0; x < size; x++) {
      const xm = (x - 1 + size) % size;
      const xp = (x + 1) % size;
      const dx = (heightField[y * size + xp] - heightField[y * size + xm]) * strength;
      const dy = (heightField[yp * size + x] - heightField[ym * size + x]) * strength;
      let nx = -dx;
      let ny = -dy;
      let nz = 1.0;
      const inv = 1 / Math.hypot(nx, ny, nz);
      nx *= inv;
      ny *= inv;
      nz *= inv;
      const idx = (y * size + x) * 4;
      normalData[idx] = Math.round((nx * 0.5 + 0.5) * 255);
      normalData[idx + 1] = Math.round((ny * 0.5 + 0.5) * 255);
      normalData[idx + 2] = Math.round((nz * 0.5 + 0.5) * 255);
      normalData[idx + 3] = 255;
    }
  }

  const stoneAlbedo = new THREE.DataTexture(albedoData, size, size, THREE.RGBAFormat);
  stoneAlbedo.wrapS = stoneAlbedo.wrapT = THREE.RepeatWrapping;
  stoneAlbedo.repeat.set(14, 1);
  stoneAlbedo.colorSpace = THREE.SRGBColorSpace;
  stoneAlbedo.needsUpdate = true;

  const stoneNormal = new THREE.DataTexture(normalData, size, size, THREE.RGBAFormat);
  stoneNormal.wrapS = stoneNormal.wrapT = THREE.RepeatWrapping;
  stoneNormal.repeat.set(14, 1);
  stoneNormal.needsUpdate = true;

  const stoneRoughness = new THREE.DataTexture(roughData, size, size, THREE.RGBAFormat);
  stoneRoughness.wrapS = stoneRoughness.wrapT = THREE.RepeatWrapping;
  stoneRoughness.repeat.set(14, 1);
  stoneRoughness.needsUpdate = true;

  // 2. Cyan-Gold Bagua Rune Array Texture (512x512 CanvasTexture)
  const baguaCanvas = document.createElement("canvas");
  baguaCanvas.width = 512;
  baguaCanvas.height = 512;
  const bctx = baguaCanvas.getContext("2d");
  drawBaguaRuneCanvas(bctx, 512);
  const baguaTex = new THREE.CanvasTexture(baguaCanvas);
  baguaTex.colorSpace = THREE.SRGBColorSpace;
  baguaTex.needsUpdate = true;

  // 3. Soft Radial Particle / Aura Glow Sprite (128x128 CanvasTexture)
  const glowCanvas = document.createElement("canvas");
  glowCanvas.width = 128;
  glowCanvas.height = 128;
  const gctx = glowCanvas.getContext("2d");
  const grad = gctx.createRadialGradient(64, 64, 2, 64, 64, 62);
  grad.addColorStop(0.0, "rgba(255,255,255,1)");
  grad.addColorStop(0.32, "rgba(220,245,255,0.75)");
  grad.addColorStop(0.68, "rgba(120,210,255,0.22)");
  grad.addColorStop(1.0, "rgba(0,0,0,0)");
  gctx.fillStyle = grad;
  gctx.fillRect(0, 0, 128, 128);
  const glowTex = new THREE.CanvasTexture(glowCanvas);
  glowTex.needsUpdate = true;

  return {
    stoneAlbedo,
    stoneNormal,
    stoneRoughness,
    baguaTex,
    glowTex
  };
}

function drawBaguaRuneCanvas(ctx, S) {
  const c = S * 0.5;
  ctx.clearRect(0, 0, S, S);

  const bg = ctx.createRadialGradient(c, c, S * 0.04, c, c, S * 0.48);
  bg.addColorStop(0.0, "rgba(56, 224, 248, 0.22)");
  bg.addColorStop(0.55, "rgba(232, 194, 106, 0.11)");
  bg.addColorStop(0.88, "rgba(34, 211, 238, 0.18)");
  bg.addColorStop(1.0, "rgba(0, 0, 0, 0)");
  ctx.fillStyle = bg;
  ctx.beginPath();
  ctx.arc(c, c, S * 0.48, 0, Math.PI * 2);
  ctx.fill();

  ctx.save();
  ctx.translate(c, c);

  const rings = [
    { r: S * 0.46, w: 4.2, col: "#38e8ff" },
    { r: S * 0.43, w: 2.0, col: "#f2ca74" },
    { r: S * 0.32, w: 3.0, col: "#f2ca74" },
    { r: S * 0.22, w: 2.4, col: "#38e8ff" },
    { r: S * 0.11, w: 2.2, col: "#f2ca74" }
  ];
  for (let i = 0; i < rings.length; i++) {
    ctx.strokeStyle = rings[i].col;
    ctx.lineWidth = rings[i].w;
    ctx.beginPath();
    ctx.arc(0, 0, rings[i].r, 0, Math.PI * 2);
    ctx.stroke();
  }

  ctx.strokeStyle = "rgba(242, 202, 116, 0.85)";
  ctx.lineWidth = 3.0;
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {
    const a = (i * Math.PI) / 4 + Math.PI / 8;
    const x = Math.cos(a) * S * 0.445;
    const y = Math.sin(a) * S * 0.445;
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.closePath();
  ctx.stroke();

  const trigrams = [
    [1, 1, 1],
    [0, 1, 1],
    [1, 0, 1],
    [0, 0, 1],
    [1, 1, 0],
    [0, 1, 0],
    [1, 0, 0],
    [0, 0, 0]
  ];
  for (let i = 0; i < 8; i++) {
    ctx.save();
    ctx.rotate((i * Math.PI) / 4);
    const tri = trigrams[i];
    for (let bar = 0; bar < 3; bar++) {
      const y = -S * 0.345 - bar * 13;
      const bw = 46;
      ctx.lineWidth = 5.5;
      ctx.lineCap = "round";
      ctx.strokeStyle = bar === 1 ? "#38e8ff" : "#f5d487";
      if (tri[bar] === 1) {
        ctx.beginPath();
        ctx.moveTo(-bw * 0.5, y);
        ctx.lineTo(bw * 0.5, y);
        ctx.stroke();
      } else {
        ctx.beginPath();
        ctx.moveTo(-bw * 0.5, y);
        ctx.lineTo(-7, y);
        ctx.moveTo(7, y);
        ctx.lineTo(bw * 0.5, y);
        ctx.stroke();
      }
    }
    ctx.strokeStyle = "rgba(56, 232, 255, 0.40)";
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(0, -S * 0.11);
    ctx.lineTo(0, -S * 0.31);
    ctx.stroke();
    ctx.restore();
  }

  ctx.strokeStyle = "rgba(245, 212, 135, 0.80)";
  ctx.lineWidth = 2.0;
  for (let i = 0; i < 32; i++) {
    const a = (i * Math.PI * 2) / 32;
    const r0 = S * 0.225;
    const r1 = i % 4 === 0 ? S * 0.265 : S * 0.245;
    ctx.beginPath();
    ctx.moveTo(Math.cos(a) * r0, Math.sin(a) * r0);
    ctx.lineTo(Math.cos(a) * r1, Math.sin(a) * r1);
    ctx.stroke();
  }

  ctx.strokeStyle = "#38e8ff";
  ctx.lineWidth = 2.8;
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {
    const a = (i * Math.PI) / 4;
    const rOuter = i % 2 === 0 ? S * 0.105 : S * 0.052;
    const x = Math.cos(a) * rOuter;
    const y = Math.sin(a) * rOuter;
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.closePath();
  ctx.fillStyle = "rgba(245, 212, 135, 0.35)";
  ctx.fill();
  ctx.stroke();

  ctx.restore();
}
