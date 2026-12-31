import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { CastDevice, CastStatus, Track } from "../types";

const defaultCastStatus: CastStatus = {
  active: false,
  device: null,
  state: "stopped",
  position_ms: 0,
  duration_ms: 0,
  volume: 0.8,
  track: null,
  last_error: null,
};

class CastStore {
  devices = $state<CastDevice[]>([]);
  scanning = $state(false);
  connectingId = $state<string | null>(null);
  status = $state<CastStatus>(defaultCastStatus);
  error = $state<string | null>(null);

  lastSyncAt = 0;
  private volTimer: number | null = null;
  private pendingVol: number | null = null;
  private lastVolSentAt = 0;

  get active(): boolean {
    return this.status.active;
  }

  get isPlaying(): boolean {
    return this.status.active && this.status.state === "playing";
  }

  private applyStatus(st: CastStatus) {
    this.status = st;
    this.lastSyncAt = performance.now();
  }

  async init() {
    try {
      this.applyStatus(await invoke<CastStatus>("cast_get_status"));
    } catch {
      // ignore if unavailable
    }
    await listen<CastStatus>("cast://state", (event) => {
      this.applyStatus(event.payload);
    });
  }

  async discover() {
    if (this.scanning) return;
    this.scanning = true;
    this.error = null;
    try {
      this.devices = await invoke<CastDevice[]>("cast_discover");
    } catch (e) {
      this.error = String(e);
    } finally {
      this.scanning = false;
    }
  }

  async connect(device: CastDevice) {
    if (this.status.active && this.status.device?.id === device.id) return;
    this.connectingId = device.id;
    this.error = null;
    try {
      this.applyStatus(await invoke<CastStatus>("cast_connect", { deviceId: device.id }));
    } catch (e) {
      this.error = String(e);
    } finally {
      this.connectingId = null;
    }
  }

  async castTrack(track: Track) {
    this.error = null;
    try {
      this.applyStatus(await invoke<CastStatus>("cast_play_track", { track }));
    } catch (e) {
      this.error = String(e);
    }
  }

  async playTracks(tracks: Track[], startIndex = 0, shuffle?: boolean) {
    if (!tracks.length) return;
    this.error = null;
    try {
      this.applyStatus(
        await invoke<CastStatus>("cast_play_tracks", {
          tracks,
          startIndex,
          shuffle: shuffle ?? null,
        })
      );
    } catch (e) {
      this.error = String(e);
    }
  }

  async next() {
    this.error = null;
    try {
      this.applyStatus(await invoke<CastStatus>("cast_next"));
    } catch (e) {
      this.error = String(e);
    }
  }

  async prev() {
    this.error = null;
    try {
      this.applyStatus(await invoke<CastStatus>("cast_prev"));
    } catch (e) {
      this.error = String(e);
    }
  }

  async jumpToIndex(index: number) {
    this.error = null;
    try {
      this.applyStatus(await invoke<CastStatus>("cast_jump_to_index", { index }));
    } catch (e) {
      this.error = String(e);
    }
  }

  async togglePlayPause() {
    this.error = null;
    try {
      this.applyStatus(await invoke<CastStatus>("cast_toggle_play_pause"));
    } catch (e) {
      this.error = String(e);
    }
  }

  async seek(ms: number) {
    this.error = null;
    const clamped = Math.max(0, Math.round(ms));
    this.applyStatus({ ...this.status, position_ms: clamped });
    try {
      this.applyStatus(await invoke<CastStatus>("cast_seek", { positionMs: clamped }));
    } catch (e) {
      this.error = String(e);
    }
  }

  private async flushVolume() {
    if (this.pendingVol === null) return;
    const v = this.pendingVol;
    this.pendingVol = null;
    this.lastVolSentAt = performance.now();
    try {
      this.applyStatus(await invoke<CastStatus>("cast_set_volume", { volume: v }));
    } catch (e) {
      this.error = String(e);
    }
  }

  async setVolume(volume: number) {
    const v = Math.max(0, Math.min(1, volume));
    this.status = { ...this.status, volume: v };
    this.pendingVol = v;
    const elapsed = performance.now() - this.lastVolSentAt;
    if (elapsed >= 120 && this.volTimer === null) {
      await this.flushVolume();
      return;
    }
    if (this.volTimer === null) {
      this.volTimer = window.setTimeout(() => {
        this.volTimer = null;
        this.flushVolume();
      }, Math.max(16, 120 - elapsed));
    }
  }

  async disconnect() {
    this.error = null;
    if (this.volTimer !== null) {
      window.clearTimeout(this.volTimer);
      this.volTimer = null;
    }
    this.pendingVol = null;
    try {
      this.applyStatus(await invoke<CastStatus>("cast_disconnect"));
    } catch (e) {
      this.error = String(e);
    }
  }
}

export const cast = new CastStore();
