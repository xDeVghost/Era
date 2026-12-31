import { BIOME_LIST } from "../stores/ui.svelte";
import type { AudioEnergy, BiomeId } from "../types";
import { CANVAS_H, CANVAS_W, renderBiome } from "./biomes";

export interface PixelArtOptions {
  biome: BiomeId;
  seed: number;
  tintHex: string | null;
  getEnergy: () => AudioEnergy;
}

export class PixelArtEngine {
  private canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;
  private options: PixelArtOptions;
  private timer: number | null = null;
  private startMs = 0;
  private smoothEnergy: AudioEnergy = { low: 0, mid: 0, high: 0 };
  private readonly fps = 15; // Classic crisp pixel-art cadence, near-zero CPU/GPU load

  constructor(canvas: HTMLCanvasElement, options: PixelArtOptions) {
    this.canvas = canvas;
    this.canvas.width = CANVAS_W;
    this.canvas.height = CANVAS_H;
    const ctx = canvas.getContext("2d", { alpha: false });
    if (!ctx) throw new Error("2D context unavailable");
    this.ctx = ctx;
    this.options = options;
    this.startMs = performance.now();
  }

  updateOptions(next: Partial<PixelArtOptions>) {
    const prevBiome = this.options.biome;
    const prevSeed = this.options.seed;
    const prevTint = this.options.tintHex;
    this.options = { ...this.options, ...next };
    if (
      this.options.biome !== prevBiome ||
      this.options.seed !== prevSeed ||
      this.options.tintHex !== prevTint
    ) {
      this.drawFrame();
    }
  }

  private resolveBiome(): Exclude<BiomeId, "auto"> {
    if (this.options.biome !== "auto") return this.options.biome;
    const idx = ((this.options.seed % BIOME_LIST.length) + BIOME_LIST.length) % BIOME_LIST.length;
    return BIOME_LIST[idx].id;
  }

  private drawFrame() {
    const time = (performance.now() - this.startMs) / 1000;
    const raw = this.options.getEnergy();
    const a = 0.08; // silky exponential smoothing so lights breathe instead of strobing
    this.smoothEnergy = {
      low: this.smoothEnergy.low + (raw.low - this.smoothEnergy.low) * a,
      mid: this.smoothEnergy.mid + (raw.mid - this.smoothEnergy.mid) * a,
      high: this.smoothEnergy.high + (raw.high - this.smoothEnergy.high) * a,
    };
    renderBiome(this.ctx, {
      biome: this.resolveBiome(),
      seed: this.options.seed,
      time,
      tintHex: this.options.tintHex,
      energy: this.smoothEnergy,
    });
  }

  start() {
    if (this.timer !== null) return;
    this.drawFrame();
    this.timer = window.setInterval(() => {
      if (!document.hidden) this.drawFrame();
    }, Math.round(1000 / this.fps));
  }

  stop() {
    if (this.timer !== null) {
      window.clearInterval(this.timer);
      this.timer = null;
    }
  }
}
