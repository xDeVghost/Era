import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AudioDeviceInfo, AudioSettings, PlaybackSnapshot, Track } from "../types";
import { cast } from "./cast.svelte";

const defaultAudioSettings: AudioSettings = {
  device_id: null,
  exclusive_mode: false,
  bit_perfect_bypass: true,
  replaygain_mode: "off",
  preamp_db: 0,
  crossfade_enabled: false,
  crossfade_secs: 4,
  speed: 1,
  pitch: 1,
  eq_enabled: false,
  eq_bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  volume: 0.8,
};

const defaultSnapshot: PlaybackSnapshot = {
  state: "stopped",
  current_track: null,
  position_ms: 0,
  duration_ms: 0,
  queue: [],
  queue_index: 0,
  shuffle: false,
  repeat: "off",
  automix: false,
  audio_path: {
    codec: "",
    bitrate_kbps: 0,
    sample_rate: 0,
    bit_depth: null,
    channels: 2,
    output_mode: "WASAPI Shared",
    output_sample_rate: 0,
    output_bit_depth: 0,
    dsp_bypassed: false,
    fallback_reason: null,
  },
  energy: { low: 0, mid: 0, high: 0 },
};

class PlayerStore {
  snapshot = $state<PlaybackSnapshot>(defaultSnapshot);
  audioSettings = $state<AudioSettings>(defaultAudioSettings);
  devices = $state<AudioDeviceInfo[]>([]);
  isSeeking = $state(false);
  seekPreviewMs = $state(0);

  private lastSyncAt = 0;
  private rafId = 0;
  private displayPosMs = $state(0);

  get currentPositionMs(): number {
    if (this.isSeeking) return this.seekPreviewMs;
    return this.displayPosMs;
  }

  get durationMs(): number {
    return cast.active
      ? cast.status.duration_ms || this.snapshot.duration_ms
      : this.snapshot.duration_ms;
  }

  get volume(): number {
    return cast.active ? cast.status.volume : this.audioSettings.volume;
  }

  get isPlaying(): boolean {
    return cast.active ? cast.isPlaying : this.snapshot.state === "playing";
  }

  get currentTrack(): Track | null {
    return (cast.active && cast.status.track) ? cast.status.track : this.snapshot.current_track;
  }

  async init() {
    try {
      const [snap, settings, devs] = await Promise.all([
        invoke<PlaybackSnapshot>("get_playback_state"),
        invoke<AudioSettings>("get_audio_settings"),
        invoke<AudioDeviceInfo[]>("list_audio_devices"),
      ]);
      this.applySnapshot(snap);
      this.audioSettings = settings;
      this.devices = devs;
    } catch (e) {
      console.error("PlayerStore init failed:", e);
    }

    await listen<PlaybackSnapshot>("playback://state", (event) => {
      this.applySnapshot(event.payload);
    });

    const tick = () => {
      if (!this.isSeeking) {
        if (cast.active) {
          const max = cast.status.duration_ms || this.snapshot.duration_ms || 0;
          if (cast.isPlaying) {
            const elapsed = performance.now() - cast.lastSyncAt;
            const next = cast.status.position_ms + elapsed;
            this.displayPosMs = max > 0 ? Math.min(max, next) : next;
          } else {
            this.displayPosMs = cast.status.position_ms;
          }
        } else if (this.snapshot.state === "playing") {
          const elapsed = performance.now() - this.lastSyncAt;
          const max = this.snapshot.duration_ms || 0;
          const speed = this.snapshot.audio_path.dsp_bypassed
            ? 1
            : this.audioSettings.speed * this.audioSettings.pitch;
          const next = this.snapshot.position_ms + elapsed * speed;
          this.displayPosMs = max > 0 ? Math.min(max, next) : next;
        }
      }
      this.rafId = requestAnimationFrame(tick);
    };
    this.rafId = requestAnimationFrame(tick);
  }

  destroy() {
    if (this.rafId) cancelAnimationFrame(this.rafId);
  }

  private applySnapshot(snap: PlaybackSnapshot) {
    this.snapshot = snap;
    this.lastSyncAt = performance.now();
    if (!this.isSeeking) {
      this.displayPosMs = snap.position_ms;
    }
  }

  async refreshDevices() {
    try {
      this.devices = await invoke<AudioDeviceInfo[]>("list_audio_devices");
    } catch (e) {
      console.error(e);
    }
  }

  async playTracks(tracks: Track[], startIndex = 0) {
    if (!tracks.length) return;
    if (cast.active) {
      await cast.playTracks(tracks, startIndex);
      return;
    }
    await invoke("play_tracks", { tracks, startIndex });
  }

  async playAlbum(albumId: string, startIndex = 0, shuffle?: boolean) {
    if (cast.active) {
      const tracks = await invoke<Track[]>("get_album_tracks", { albumId });
      if (tracks.length) {
        const idx = Math.min(startIndex, tracks.length - 1);
        await cast.playTracks(tracks, idx, shuffle);
      }
      return;
    }
    await invoke("play_album", { albumId, startIndex, shuffle: shuffle ?? null });
  }

  async togglePlayPause() {
    if (cast.active) {
      await cast.togglePlayPause();
      return;
    }
    await invoke("toggle_play_pause");
  }

  async next() {
    if (cast.active) {
      await cast.next();
      return;
    }
    await invoke("next_track");
  }

  async prev() {
    if (cast.active) {
      await cast.prev();
      return;
    }
    await invoke("prev_track");
  }

  async seekTo(ms: number) {
    const dur = this.durationMs;
    const clamped = Math.max(0, Math.min(ms, dur || ms));
    this.displayPosMs = clamped;
    if (cast.active) {
      await cast.seek(clamped);
      return;
    }
    this.snapshot = { ...this.snapshot, position_ms: clamped };
    this.lastSyncAt = performance.now();
    await invoke("seek_to", { positionMs: Math.round(clamped) });
  }

  async setVolume(volume: number) {
    const v = Math.max(0, Math.min(1, volume));
    if (cast.active) {
      await cast.setVolume(v);
      return;
    }
    this.audioSettings = { ...this.audioSettings, volume: v };
    await invoke("set_volume", { volume: v });
  }

  async toggleShuffle() {
    await invoke("set_shuffle", { shuffle: !this.snapshot.shuffle });
  }

  async cycleRepeat() {
    const next =
      this.snapshot.repeat === "off"
        ? "all"
        : this.snapshot.repeat === "all"
          ? "one"
          : "off";
    await invoke("set_repeat", { repeat: next });
  }

  async setAutomix(enabled: boolean) {
    await invoke("set_automix", { automix: enabled });
  }

  async addToQueue(tracks: Track[]) {
    if (!tracks.length) return;
    await invoke("add_to_queue", { tracks });
  }

  async playNext(tracks: Track[]) {
    if (!tracks.length) return;
    await invoke("play_next", { tracks });
  }

  async removeFromQueue(index: number) {
    await invoke("remove_from_queue", { index });
  }

  async reorderQueue(from: number, to: number) {
    if (from === to) return;
    await invoke("reorder_queue", { from, to });
  }

  async clearQueue() {
    await invoke("clear_queue");
  }

  async jumpToQueueIndex(index: number) {
    if (cast.active) {
      await cast.jumpToIndex(index);
      return;
    }
    await invoke("jump_to_queue_index", { index });
  }

  async updateAudioSettings(partial: Partial<AudioSettings>) {
    const next: AudioSettings = { ...this.audioSettings, ...partial };
    this.audioSettings = next;
    await invoke("update_audio_settings", { settings: next });
  }
}

export const player = new PlayerStore();
