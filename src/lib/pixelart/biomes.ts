import type { AudioEnergy, BiomeId } from "../types";

export const CANVAS_W = 256;
export const CANVAS_H = 144;

const BAYER4 = [
  [0, 8, 2, 10],
  [12, 4, 14, 6],
  [3, 11, 1, 9],
  [15, 7, 13, 5],
];

// Deterministic Mulberry32 PRNG
function makeRng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function hexToRgb(hex: string): [number, number, number] {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex);
  if (!m) return [217, 130, 43];
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function mixRgb(
  a: [number, number, number],
  b: [number, number, number],
  t: number
): [number, number, number] {
  return [
    Math.round(a[0] + (b[0] - a[0]) * t),
    Math.round(a[1] + (b[1] - a[1]) * t),
    Math.round(a[2] + (b[2] - a[2]) * t),
  ];
}

function rgbStr([r, g, b]: [number, number, number]): string {
  return `rgb(${r},${g},${b})`;
}

function maybeTint(palette: string[], tintHex: string | null, strength = 0.28): string[] {
  if (!tintHex) return palette;
  const target = hexToRgb(tintHex);
  return palette.map((c) => {
    const rgb = hexToRgb(c);
    // Keep very dark/very bright tones mostly intact for contrast
    const lum = (rgb[0] * 0.299 + rgb[1] * 0.587 + rgb[2] * 0.114) / 255;
    const s = strength * (1 - Math.abs(lum - 0.5) * 1.1);
    return rgbStr(mixRgb(rgb, target, Math.max(0, s)));
  });
}

function bayerBands(
  ctx: CanvasRenderingContext2D,
  y0: number,
  y1: number,
  colors: string[]
) {
  const h = y1 - y0;
  const n = colors.length - 1;
  for (let y = y0; y < y1; y++) {
    const t = ((y - y0) / Math.max(1, h)) * n;
    const i = Math.min(n - 1, Math.floor(t));
    const frac = t - i;
    if (frac < 0.08) {
      ctx.fillStyle = colors[i];
      ctx.fillRect(0, y, CANVAS_W, 1);
    } else if (frac > 0.92) {
      ctx.fillStyle = colors[i + 1];
      ctx.fillRect(0, y, CANVAS_W, 1);
    } else {
      ctx.fillStyle = colors[i];
      ctx.fillRect(0, y, CANVAS_W, 1);
      ctx.fillStyle = colors[i + 1];
      const by = BAYER4[y & 3];
      for (let x = 0; x < CANVAS_W; x++) {
        if (frac > by[x & 3] / 16) {
          ctx.fillRect(x, y, 1, 1);
        }
      }
    }
  }
}

export interface RenderParams {
  biome: Exclude<BiomeId, "auto">;
  seed: number;
  time: number;
  tintHex: string | null;
  energy: AudioEnergy;
}

export function renderBiome(ctx: CanvasRenderingContext2D, p: RenderParams) {
  ctx.imageSmoothingEnabled = false;
  switch (p.biome) {
    case "sunset-ocean":
      renderSunsetOcean(ctx, p);
      break;
    case "night-lantern":
      renderNightLantern(ctx, p);
      break;
    case "moonlit-coast":
      renderMoonlitCoast(ctx, p);
      break;
    case "golden-meadow":
      renderGoldenMeadow(ctx, p);
      break;
    case "summer-tree":
      renderSummerTree(ctx, p);
      break;
    case "night-canal":
      renderNightCanal(ctx, p);
      break;
  }
}

// 1. Red sunset over sea with giant sun, cliffs, clouds & shimmering reflections
function renderSunsetOcean(ctx: CanvasRenderingContext2D, p: RenderParams) {
  const rng = makeRng(p.seed ^ 0x1a2b);
  const pal = maybeTint(
    ["#2c1423", "#641c2f", "#b22d34", "#dc472f", "#f27c32", "#ffca62", "#fff0aa"],
    p.tintHex,
    0.26
  );
  const seaY = 98;

  // Sky bands with dithering
  bayerBands(ctx, 0, seaY, [pal[1], pal[2], pal[3], pal[4]]);

  // Giant sun
  const sunX = Math.floor(130 + (rng() - 0.5) * 90);
  const sunY = seaY - 2;
  const sunR = 30 + Math.floor(rng() * 8) + Math.round(p.energy.low * 2);
  for (let y = -sunR; y <= 0; y++) {
    const hw = Math.floor(Math.sqrt(sunR * sunR - y * y));
    const ratio = Math.abs(y) / sunR;
    ctx.fillStyle = ratio < 0.28 ? pal[6] : ratio < 0.65 ? pal[5] : pal[4];
    ctx.fillRect(sunX - hw, sunY + y, hw * 2, 1);
  }

  // Layered drifting clouds
  const cloudCount = 6;
  for (let i = 0; i < cloudCount; i++) {
    const baseW = 28 + Math.floor(rng() * 44);
    const speed = 2.2 + rng() * 3.5;
    const cx = Math.floor(((rng() * (CANVAS_W + 90) + p.time * speed) % (CANVAS_W + 90)) - 45);
    const cy = 12 + Math.floor(rng() * 68);
    ctx.fillStyle = i % 2 === 0 ? pal[0] : pal[1];
    ctx.fillRect(cx, cy, baseW, 3);
    ctx.fillRect(cx + 6, cy - 3, Math.max(8, baseW - 14), 3);
    ctx.fillStyle = pal[3];
    ctx.fillRect(cx + 2, cy + 3, Math.max(6, baseW - 6), 1);
  }

  // Distant side cliffs
  ctx.fillStyle = pal[1];
  for (let x = 0; x < 64; x++) {
    const h = Math.max(0, Math.floor((64 - x) * 0.55 - Math.sin(x * 0.22 + rng()) * 3));
    ctx.fillRect(x, seaY - h, 1, h);
  }
  ctx.fillStyle = pal[0];
  for (let x = CANVAS_W - 46; x < CANVAS_W; x++) {
    const h = Math.max(0, Math.floor((x - (CANVAS_W - 46)) * 0.45));
    ctx.fillRect(x, seaY - h, 1, h);
  }

  // Ocean body
  bayerBands(ctx, seaY, CANVAS_H, [pal[2], pal[1], pal[0]]);

  // Shimmering sun reflection ripples
  for (let y = seaY + 1; y < CANVAS_H; y++) {
    const depth = (y - seaY) / (CANVAS_H - seaY);
    const spread = (1 - depth * 0.55) * sunR;
    const wave = Math.sin(y * 0.8 + p.time * 2.4) * (2 + depth * 4);
    const w = Math.max(2, Math.floor(spread * (0.4 + 0.55 * Math.sin(y * 1.4 - p.time * 1.8))));
    ctx.fillStyle = depth < 0.25 ? pal[6] : depth < 0.55 ? pal[5] : pal[4];
    ctx.fillRect(Math.floor(sunX + wave - w / 2), y, w, 1);

    // Random dark wave streaks
    const sx = Math.floor(((y * 73 + p.time * 8 * (1 + depth)) % CANVAS_W));
    ctx.fillStyle = pal[0];
    ctx.fillRect(sx, y, 10 + Math.floor(depth * 18), 1);
  }
}

// 2. Night lantern in tall swaying grass
function renderNightLantern(ctx: CanvasRenderingContext2D, p: RenderParams) {
  const rng = makeRng(p.seed ^ 0x4f12);
  const pal = maybeTint(
    ["#0c1220", "#162138", "#233454", "#3d557d", "#8d6328", "#e8aa42", "#ffe694"],
    p.tintHex,
    0.2
  );
  const horizonY = 74;

  bayerBands(ctx, 0, horizonY, [pal[0], pal[1], pal[2]]);

  // Calmly twinkling stars
  for (let i = 0; i < 42; i++) {
    const sx = Math.floor(rng() * CANVAS_W);
    const sy = Math.floor(rng() * (horizonY - 8));
    const tw = Math.sin(p.time * (0.4 + rng() * 0.9) + i) * 0.5 + 0.5;
    if (tw > 0.3) {
      ctx.fillStyle = tw > 0.86 ? "#ffffff" : pal[3];
      ctx.fillRect(sx, sy, 1, 1);
    }
  }

  // Dark distant field
  ctx.fillStyle = pal[0];
  ctx.fillRect(0, horizonY, CANVAS_W, CANVAS_H - horizonY);

  // Lantern position & calm warm gaslamp glow halo
  const lx = 128 + Math.floor((rng() - 0.5) * 40);
  const ly = 44;
  const glowR = 56 + Math.round(p.energy.mid * 3.5 + Math.sin(p.time * 0.85) * 1.4);
  for (let y = Math.max(0, ly - glowR); y < Math.min(CANVAS_H, ly + glowR + 28); y++) {
    const dy = (y - ly) * 1.1;
    for (let x = Math.max(0, lx - glowR); x < Math.min(CANVAS_W, lx + glowR); x += 2) {
      const dx = x - lx;
      const dist = Math.sqrt(dx * dx + dy * dy);
      if (dist < glowR) {
        const f = 1 - dist / glowR;
        const thresh = BAYER4[y & 3][x & 3] / 16;
        if (f * f > thresh * 0.85) {
          ctx.fillStyle = f > 0.65 ? pal[5] : pal[4];
          ctx.fillRect(x, y, 2, 1);
        }
      }
    }
  }

  // Illuminated meadow patch beneath lantern
  for (let y = horizonY; y < horizonY + 34; y++) {
    const w = Math.floor((y - horizonY + 8) * 3.8);
    ctx.fillStyle = y < horizonY + 18 ? pal[5] : pal[4];
    ctx.fillRect(lx - Math.floor(w / 2), y, w, 1);
  }

  // Iron lantern post
  ctx.fillStyle = "#0a0e16";
  ctx.fillRect(lx - 2, ly + 8, 4, 62);
  ctx.fillRect(lx - 8, ly - 8, 16, 2);
  ctx.fillRect(lx - 6, ly - 11, 12, 3);
  ctx.fillRect(lx - 5, ly + 7, 10, 2);
  // Warm glass core
  ctx.fillStyle = pal[6];
  ctx.fillRect(lx - 4, ly - 6, 8, 13);
  ctx.fillStyle = "#fff7d1";
  ctx.fillRect(lx - 2, ly - 4, 4, 9);

  // Foreground swaying wheat / grass blades
  const bladeCount = 96;
  for (let i = 0; i < bladeCount; i++) {
    const bx = Math.floor((i / bladeCount) * CANVAS_W + (rng() - 0.5) * 6);
    const bh = 18 + Math.floor(rng() * 56);
    const sway = Math.sin(p.time * 1.6 + bx * 0.06 + i * 0.4) * (2.5 + bh * 0.06);
    const distFromLight = Math.abs(bx - lx);
    const lit = distFromLight < 48;
    for (let s = 0; s < bh; s++) {
      const t = s / bh;
      const x = Math.round(bx + sway * t * t);
      const y = CANVAS_H - s;
      ctx.fillStyle = lit && t > 0.65 ? pal[5] : lit && t > 0.45 ? pal[4] : "#060910";
      ctx.fillRect(x, y, s < bh * 0.4 ? 2 : 1, 1);
    }
  }
}

// 3. Moonlit coast with curved tree silhouette & drifting fireflies
function renderMoonlitCoast(ctx: CanvasRenderingContext2D, p: RenderParams) {
  const rng = makeRng(p.seed ^ 0x99cd);
  const pal = maybeTint(
    ["#0c182c", "#192d4a", "#2b4d6e", "#4d7c98", "#89b7cb", "#dceef4", "#f9e878"],
    p.tintHex,
    0.22
  );
  const seaY = 86;

  bayerBands(ctx, 0, seaY, [pal[0], pal[1], pal[2]]);

  // Stars
  for (let i = 0; i < 36; i++) {
    const sx = Math.floor(rng() * CANVAS_W);
    const sy = Math.floor(rng() * (seaY - 10));
    ctx.fillStyle = pal[4];
    ctx.fillRect(sx, sy, 1, 1);
  }

  // Soft pixel clouds
  for (let i = 0; i < 5; i++) {
    const cx = Math.floor(((rng() * 320 + p.time * (1.8 + rng() * 1.5)) % 320) - 40);
    const cy = 18 + Math.floor(rng() * 44);
    const w = 36 + Math.floor(rng() * 48);
    ctx.fillStyle = pal[1];
    ctx.fillRect(cx, cy, w, 6);
    ctx.fillStyle = pal[2];
    ctx.fillRect(cx + 8, cy - 5, w - 18, 5);
  }

  // Moon
  const mx = 42 + Math.floor(rng() * 52);
  const my = 24 + Math.floor(rng() * 14);
  const mr = 9;
  for (let y = -mr; y <= mr; y++) {
    const hw = Math.floor(Math.sqrt(mr * mr - y * y));
    ctx.fillStyle = y < 2 ? pal[5] : pal[4];
    ctx.fillRect(mx - hw, my + y, hw * 2, 1);
  }

  // Ocean with moon reflection
  bayerBands(ctx, seaY, CANVAS_H, [pal[3], pal[2], pal[1], pal[0]]);
  for (let y = seaY; y < CANVAS_H; y++) {
    const d = (y - seaY) / (CANVAS_H - seaY);
    const wave = Math.sin(y * 1.1 + p.time * 2.2) * (1.5 + d * 3);
    const rw = Math.floor(6 + d * 14 + Math.sin(y * 0.7 - p.time * 1.5) * 3);
    ctx.fillStyle = d < 0.35 ? pal[5] : pal[4];
    ctx.fillRect(Math.floor(mx + wave - rw / 2), y, rw, 1);
  }

  // Rocky foreground coast
  ctx.fillStyle = "#08111f";
  for (let x = 0; x < CANVAS_W; x++) {
    const leftBank = x < 90 ? Math.floor((90 - x) * 0.25) : 0;
    const rightBank = x > 140 ? Math.floor((x - 140) * 0.3) : 0;
    const h = Math.max(leftBank, rightBank, 4) + Math.floor(Math.sin(x * 0.14) * 3);
    ctx.fillRect(x, CANVAS_H - h, 1, h);
  }

  // Iconic curved silhouette tree on the right
  const tx = 196;
  const ty = CANVAS_H - 18;
  ctx.fillStyle = "#060c16";
  for (let i = 0; i < 64; i++) {
    const curve = Math.sin(i * 0.065) * 14 - i * 0.18;
    const thick = Math.max(3, 10 - Math.floor(i / 8));
    ctx.fillRect(Math.round(tx + curve), ty - i, thick, 2);
  }
  const canopyCenters: [number, number, number][] = [
    [tx - 24, ty - 62, 18],
    [tx - 4, ty - 70, 22],
    [tx + 18, ty - 60, 16],
    [tx - 38, ty - 50, 12],
    [tx + 28, ty - 48, 12],
  ];
  for (const [cx, cy, r] of canopyCenters) {
    for (let y = -r; y <= r; y++) {
      const hw = Math.floor(Math.sqrt(r * r - y * y) * 1.15);
      ctx.fillRect(cx - hw, cy + y, hw * 2, 1);
    }
  }

  // Drifting golden fireflies (react gently to audio high/mid energy)
  const ffCount = 26;
  for (let i = 0; i < ffCount; i++) {
    const fx =
      (rng() * CANVAS_W + Math.sin(p.time * 0.7 + i * 1.9) * 12 + CANVAS_W) % CANVAS_W;
    const fy =
      seaY - 14 + rng() * 64 + Math.cos(p.time * 0.9 + i * 1.3) * 8;
    const pulse = Math.sin(p.time * 2.5 + i * 2.1) * 0.5 + 0.5 + p.energy.high * 0.4;
    if (pulse > 0.45) {
      ctx.fillStyle = pal[6];
      const sz = pulse > 0.95 ? 2 : 1;
      ctx.fillRect(Math.floor(fx), Math.floor(fy), sz, sz);
    }
  }
}

// 4. Giant sunlit cumulus clouds & golden wheat meadow (Ghibli vibe)
function renderGoldenMeadow(ctx: CanvasRenderingContext2D, p: RenderParams) {
  const rng = makeRng(p.seed ^ 0x55ab);
  const pal = maybeTint(
    ["#1a65d8", "#4f94ec", "#96c7f6", "#f4f7fa", "#46635c", "#a38336", "#ebd16b", "#fff1a8"],
    p.tintHex,
    0.16
  );
  const fieldY = 92;

  bayerBands(ctx, 0, fieldY, [pal[0], pal[1], pal[2]]);

  // Huge billowing cumulus cloud tower
  const drift = Math.floor((p.time * 1.2) % 30) - 15;
  const cx = 78 + Math.floor((rng() - 0.5) * 40) + drift;
  const puffs: [number, number, number][] = [
    [cx - 26, 78, 22],
    [cx + 6, 74, 28],
    [cx + 38, 80, 20],
    [cx - 10, 56, 24],
    [cx + 18, 58, 22],
    [cx + 2, 36, 18],
    [cx - 18, 42, 13],
  ];
  // Cloud shadow
  ctx.fillStyle = "#8cb1de";
  for (const [x, y, r] of puffs) {
    for (let dy = -r; dy <= r; dy++) {
      const hw = Math.floor(Math.sqrt(r * r - dy * dy));
      ctx.fillRect(x - hw + 2, y + dy + 3, hw * 2, 1);
    }
  }
  // Cloud sunlit body
  ctx.fillStyle = pal[3];
  for (const [x, y, r] of puffs) {
    for (let dy = -r; dy <= r; dy++) {
      const hw = Math.floor(Math.sqrt(r * r - dy * dy));
      ctx.fillRect(x - hw, y + dy, hw * 2, 1);
    }
  }

  // Distant treeline & barn silhouette
  ctx.fillStyle = pal[4];
  for (let x = 0; x < CANVAS_W; x++) {
    const h = 4 + Math.floor(Math.abs(Math.sin(x * 0.08 + p.seed)) * 7);
    ctx.fillRect(x, fieldY - h, 1, h);
  }
  ctx.fillStyle = "#5c3d38";
  ctx.fillRect(168, fieldY - 12, 22, 12);
  ctx.fillRect(166, fieldY - 15, 26, 3);
  ctx.fillStyle = "#d9c298";
  ctx.fillRect(172, fieldY - 7, 4, 4);

  // Golden sunlit wheat field
  bayerBands(ctx, fieldY, CANVAS_H, [pal[7], pal[6], pal[5], "#3d352d"]);

  // Wind ripples across the field
  for (let y = fieldY + 2; y < CANVAS_H - 14; y += 3) {
    const phase = (y * 11 + p.time * 18) % CANVAS_W;
    ctx.fillStyle = y < fieldY + 22 ? pal[7] : pal[6];
    ctx.fillRect(Math.floor(phase), y, 22, 1);
  }

  // Foreground stalks & blue wildflowers
  for (let i = 0; i < 64; i++) {
    const bx = Math.floor((i / 64) * CANVAS_W + (rng() - 0.5) * 4);
    const bh = 10 + Math.floor(rng() * 18);
    const sway = Math.sin(p.time * 2.0 + i * 0.5) * 2;
    ctx.fillStyle = "#2b2a3c";
    for (let s = 0; s < bh; s++) {
      const t = s / bh;
      ctx.fillRect(Math.round(bx + sway * t), CANVAS_H - s, 1, 1);
    }
    if (i % 7 === 0) {
      ctx.fillStyle = "#5ea3ff";
      ctx.fillRect(Math.round(bx + sway), CANVAS_H - bh, 2, 2);
    }
  }
}

// 5. Summer tree, wooden bench & water pier under crisp blue sky
function renderSummerTree(ctx: CanvasRenderingContext2D, p: RenderParams) {
  const rng = makeRng(p.seed ^ 0x7701);
  const pal = maybeTint(
    ["#4792ec", "#86c3f8", "#ffffff", "#254c3e", "#4ba84f", "#96dd62", "#f6b5a5", "#35303b"],
    p.tintHex,
    0.15
  );
  const groundY = 122;

  ctx.fillStyle = pal[0];
  ctx.fillRect(0, 0, CANVAS_W, groundY);

  // Right-side cumulus clouds
  const drift = Math.floor((p.time * 1.4) % 24) - 12;
  const puffs: [number, number, number][] = [
    [168 + drift, 102, 28],
    [198 + drift, 86, 32],
    [228 + drift, 104, 24],
    [142 + drift, 114, 18],
    [176 + drift, 56, 22],
    [216 + drift, 62, 18],
  ];
  ctx.fillStyle = pal[1];
  for (const [x, y, r] of puffs) {
    for (let dy = -r; dy <= r; dy++) {
      const hw = Math.floor(Math.sqrt(r * r - dy * dy));
      ctx.fillRect(x - hw - 4, y + dy + 2, hw * 2, 1);
    }
  }
  ctx.fillStyle = pal[2];
  for (const [x, y, r] of puffs) {
    for (let dy = -r; dy <= r; dy++) {
      const hw = Math.floor(Math.sqrt(r * r - dy * dy));
      ctx.fillRect(x - hw, y + dy, hw * 2, 1);
    }
  }

  // Ground bank & water on right
  ctx.fillStyle = pal[7];
  ctx.fillRect(0, groundY, 178, CANVAS_H - groundY);
  ctx.fillStyle = "#2b6fc9";
  ctx.fillRect(178, groundY + 4, CANVAS_W - 178, CANVAS_H - groundY);
  // Pier
  ctx.fillStyle = "#6c544e";
  ctx.fillRect(172, groundY - 3, 52, 4);
  for (let px = 178; px <= 218; px += 12) {
    ctx.fillRect(px, groundY + 1, 3, 9);
  }
  // Bobbing float & water shimmer
  const bob = Math.round(Math.sin(p.time * 2.5) * 1);
  ctx.fillStyle = "#ff6d2e";
  ctx.fillRect(240, groundY + 3 + bob, 2, 4);
  ctx.fillStyle = "#a8e0ff";
  for (let i = 0; i < 6; i++) {
    ctx.fillRect(184 + ((i * 19 + Math.floor(p.time * 10)) % 64), groundY + 6 + (i % 3) * 4, 8, 1);
  }

  // Bench under tree
  ctx.fillStyle = "#5a3d38";
  ctx.fillRect(62, groundY - 13, 30, 3);
  ctx.fillRect(62, groundY - 8, 30, 3);
  ctx.fillRect(65, groundY - 13, 3, 13);
  ctx.fillRect(86, groundY - 13, 3, 13);

  // Tree trunk
  ctx.fillStyle = "#4d3633";
  ctx.fillRect(42, groundY - 46, 12, 46);
  ctx.fillRect(36, groundY - 6, 24, 6);
  ctx.fillRect(46, groundY - 58, 8, 14);

  // Vibrant flowering canopy
  const leaves: [number, number, number][] = [
    [38, 62, 22],
    [60, 56, 24],
    [76, 68, 16],
    [48, 42, 18],
    [28, 72, 14],
  ];
  ctx.fillStyle = pal[3];
  for (const [x, y, r] of leaves) {
    for (let dy = -r; dy <= r; dy++) {
      const hw = Math.floor(Math.sqrt(r * r - dy * dy));
      ctx.fillRect(x - hw, y + dy + 2, hw * 2, 1);
    }
  }
  ctx.fillStyle = pal[4];
  for (const [x, y, r] of leaves) {
    for (let dy = -r; dy <= r; dy++) {
      const hw = Math.floor(Math.sqrt(r * r - dy * dy));
      ctx.fillRect(x - hw, y + dy, hw * 2, 1);
    }
  }
  // Sunlit highlights & blossoms
  for (let i = 0; i < 36; i++) {
    const lx = 20 + Math.floor(rng() * 68);
    const ly = 30 + Math.floor(rng() * 44);
    ctx.fillStyle = i % 3 === 0 ? pal[6] : pal[5];
    ctx.fillRect(lx, ly, 2, 2);
  }
}

// 6. Atmospheric night canal / cyberpunk city (in spirit of screenshot 2)
function renderNightCanal(ctx: CanvasRenderingContext2D, p: RenderParams) {
  const rng = makeRng(p.seed ^ 0xc0a1);
  const pal = maybeTint(
    ["#101920", "#1b2b34", "#2c4149", "#465e64", "#f0b464", "#e05252", "#9bd1b8"],
    p.tintHex,
    0.2
  );
  const waterY = 104;

  // Misty night sky
  bayerBands(ctx, 0, waterY, [pal[2], pal[3]]);

  // Distant skyline buildings
  ctx.fillStyle = pal[2];
  for (let x = 20; x < CANVAS_W - 20; x += 22) {
    const bw = 16 + Math.floor(rng() * 14);
    const bh = 30 + Math.floor(rng() * 46);
    ctx.fillRect(x, waterY - bh, bw, bh);
  }

  // Midground canal buildings left & right with lit windows
  const drawBuilding = (x: number, w: number, h: number, baseCol: string) => {
    ctx.fillStyle = baseCol;
    ctx.fillRect(x, waterY - h, w, h + 10);
    for (let wy = waterY - h + 6; wy < waterY - 6; wy += 9) {
      for (let wx = x + 4; wx < x + w - 5; wx += 7) {
        if (rng() > 0.42) {
          const warm = rng() > 0.35;
          const flicker = 0.75 + p.energy.mid * 0.25;
          ctx.fillStyle = warm ? pal[4] : pal[6];
          ctx.globalAlpha = Math.min(1, 0.55 + flicker * 0.35);
          ctx.fillRect(wx, wy, 4, 4);
          ctx.globalAlpha = 1;
        }
      }
    }
  };

  drawBuilding(0, 48, 86, pal[1]);
  drawBuilding(46, 36, 68, pal[0]);
  drawBuilding(176, 38, 76, pal[1]);
  drawBuilding(212, 44, 94, pal[0]);

  // Canal bridge in center
  ctx.fillStyle = pal[1];
  ctx.fillRect(76, waterY - 10, 108, 6);
  ctx.fillStyle = pal[5];
  ctx.fillRect(92, waterY - 4, 3, 2);
  ctx.fillRect(156, waterY - 4, 3, 2);

  // Dark canal water with glowing reflections
  bayerBands(ctx, waterY, CANVAS_H, [pal[1], pal[0]]);
  for (let y = waterY + 2; y < CANVAS_H; y++) {
    const wave = Math.sin(y * 0.9 + p.time * 2.0) * 2;
    if (y % 2 === 0) {
      ctx.fillStyle = pal[4];
      ctx.fillRect(Math.floor(24 + wave), y, 6, 1);
      ctx.fillRect(Math.floor(220 - wave), y, 8, 1);
      if (y < waterY + 24) {
        ctx.fillStyle = pal[5];
        ctx.fillRect(Math.floor(92 + wave), y, 3, 1);
        ctx.fillRect(Math.floor(156 - wave), y, 3, 1);
      }
    }
  }

  // Subtle animated rain streaks
  ctx.fillStyle = "rgba(210, 232, 240, 0.16)";
  for (let i = 0; i < 40; i++) {
    const rx = Math.floor((rng() * CANVAS_W - p.time * 22 + CANVAS_W * 4) % CANVAS_W);
    const ry = Math.floor((rng() * CANVAS_H + p.time * 110) % CANVAS_H);
    ctx.fillRect(rx, ry, 1, 5);
  }
}
