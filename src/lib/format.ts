import { convertFileSrc } from "@tauri-apps/api/core";
import type { AudioPathInfo, Track } from "./types";

export function coverUrl(path: string | null | undefined): string | null {
  if (!path) return null;
  if (path.startsWith("http://") || path.startsWith("https://")) return path;
  try {
    return convertFileSrc(path);
  } catch {
    return null;
  }
}

export function makeAlbumId(albumArtist: string, album: string): string {
  return `${albumArtist.trim().toLowerCase()}::${album.trim().toLowerCase()}`;
}

export function formatDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return "00:00";
  const totalSec = Math.floor(ms / 1000);
  const hours = Math.floor(totalSec / 3600);
  const mins = Math.floor((totalSec % 3600) / 60);
  const secs = totalSec % 60;
  const pad = (n: number) => n.toString().padStart(2, "0");
  if (hours > 0) return `${hours}:${pad(mins)}:${pad(secs)}`;
  return `${pad(mins)}:${pad(secs)}`;
}

export function formatTrackSpec(track: Track, audioPath?: AudioPathInfo): string {
  const parts: string[] = [];
  const codec = (audioPath?.codec || track.codec || "AUDIO").toUpperCase();
  parts.push(codec);

  const br = audioPath?.bitrate_kbps || track.bitrate_kbps;
  if (br > 0) parts.push(`${br} kb/s`);

  const bd = audioPath?.bit_depth ?? track.bit_depth;
  if (bd && bd > 0) parts.push(`${bd}-bit`);

  const sr = audioPath?.sample_rate || track.sample_rate;
  if (sr > 0) parts.push(`${(sr / 1000).toFixed(1)} kHz`);

  if (audioPath?.output_mode) {
    parts.push(audioPath.output_mode);
  } else {
    parts.push(track.channels === 1 ? "Mono" : "Stereo");
  }
  return parts.join(" • ");
}

export function formatBadgeSpec(track: Track): string {
  const codec = (track.codec || "").toUpperCase();
  const sr = track.sample_rate > 0 ? Math.round(track.sample_rate / 1000) : 0;
  if (track.bit_depth && sr) {
    return `${codec} ${track.bit_depth}/${sr}`;
  }
  if (sr) return `${codec} ${sr}k`;
  return codec || "AUDIO";
}

export function pluralTracks(count: number): string {
  const mod10 = count % 10;
  const mod100 = count % 100;
  if (mod10 === 1 && mod100 !== 11) return `${count} трек`;
  if (mod10 >= 2 && mod10 <= 4 && (mod100 < 10 || mod100 >= 20)) return `${count} трека`;
  return `${count} треков`;
}

export function hashString(str: string): number {
  let h = 2166136261 >>> 0;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}
