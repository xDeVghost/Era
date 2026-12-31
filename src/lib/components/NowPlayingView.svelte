<script lang="ts">
  import { untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { coverUrl, formatDuration, formatTrackSpec, hashString, makeAlbumId } from "../format";
  import { biomeLabel, t } from "../i18n.svelte";
  import { PixelArtEngine } from "../pixelart/engine";
  import { cast } from "../stores/cast.svelte";
  import { player } from "../stores/player.svelte";
  import { BIOME_LIST, ui } from "../stores/ui.svelte";
  import type { LyricsResponse } from "../types";
  import Icon from "./Icon.svelte";

  const appWindow = getCurrentWindow();
  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let engine: PixelArtEngine | null = null;
  let lyrics = $state<LyricsResponse | null>(null);

  const track = $derived(player.currentTrack);
  const cover = $derived(coverUrl(track?.cover_path));
  const spec = $derived(track ? formatTrackSpec(track, player.snapshot.audio_path) : "");
  const albumSeedKey = $derived((track?.album_artist ?? "") + "::" + (track?.album ?? "era"));
  const seed = $derived(hashString(albumSeedKey) + ui.sceneOffset);
  const tintHex = $derived(
    ui.settings.pixelart_tint_to_cover ? (track?.accent_color ?? null) : null
  );
  const audioReactive = $derived(ui.settings.pixelart_audio_reactive);
  const biomeSetting = $derived(ui.settings.pixelart_biome);
  const isPixelArt = $derived(ui.settings.background_mode === "pixelart");
  const activeBiomeLabel = $derived.by(() => {
    if (ui.settings.pixelart_biome !== "auto") {
      return biomeLabel(ui.settings.pixelart_biome);
    }
    const idx = ((seed % BIOME_LIST.length) + BIOME_LIST.length) % BIOME_LIST.length;
    return biomeLabel(BIOME_LIST[idx].id);
  });
  const activeWallhaven = $derived(
    ui.settings.background_mode === "wallhaven" && ui.wallhavenItems.length > 0
      ? ui.wallhavenItems[ui.wallhavenIndex % ui.wallhavenItems.length]
      : null
  );
  const visibleWallhavenTags = $derived.by(() => {
    const base = ui.settings.wallhaven_tags.slice(0, 6);
    const active = ui.settings.wallhaven_query;
    if (active && !base.includes(active)) {
      return [active, ...base.slice(0, 5)];
    }
    return base;
  });

  $effect(() => {
    if (
      ui.settings.background_mode === "wallhaven" &&
      ui.wallhavenItems.length === 0 &&
      !ui.wallhavenLoading &&
      !ui.wallhavenError &&
      ui.wallhavenLoadedQuery !== ui.settings.wallhaven_query
    ) {
      ui.loadWallhaven();
    }
  });
  const progressPct = $derived.by(() => {
    const dur = player.durationMs;
    if (!dur || dur <= 0) return 0;
    return Math.min(100, Math.max(0, (player.currentPositionMs / dur) * 100));
  });

  const activeLyricIdx = $derived.by(() => {
    if (!lyrics || !lyrics.synced) return -1;
    const pos = player.currentPositionMs;
    let best = -1;
    for (let i = 0; i < lyrics.lines.length; i++) {
      const t = lyrics.lines[i].time_ms;
      if (t !== null && t <= pos) best = i;
      else break;
    }
    return best;
  });

  // Effect 1: engine lifecycle ONLY — wrapped in untrack() so reading
  // player.snapshot.energy during initial drawFrame() NEVER restarts the engine!
  $effect(() => {
    const el = canvasEl;
    const active = isPixelArt;
    if (!el || !active) {
      untrack(() => {
        engine?.stop();
        engine = null;
      });
      return;
    }
    const inst = untrack(() => {
      const created = new PixelArtEngine(el, {
        biome: biomeSetting,
        seed,
        tintHex,
        getEnergy: () =>
          audioReactive ? player.snapshot.energy : { low: 0, mid: 0, high: 0 },
      });
      engine = created;
      created.start();
      return created;
    });
    return () => {
      inst.stop();
      if (engine === inst) engine = null;
    };
  });

  // Effect 2: update scene parameters in-place without resetting animation time
  $effect(() => {
    const b = biomeSetting;
    const s = seed;
    const t = tintHex;
    const r = audioReactive;
    untrack(() => {
      if (engine) {
        engine.updateOptions({
          biome: b,
          seed: s,
          tintHex: t,
          getEnergy: () => (r ? player.snapshot.energy : { low: 0, mid: 0, high: 0 }),
        });
      }
    });
  });

  const lyricsTrackId = $derived(track?.id ?? null);
  let lyricsScrollEl = $state<HTMLDivElement | null>(null);

  $effect(() => {
    if (ui.lyricsOpen && lyricsTrackId) {
      let cancelled = false;
      lyrics = null;
      invoke<LyricsResponse>("get_track_lyrics", { trackId: lyricsTrackId })
        .then((res) => {
          if (!cancelled) lyrics = res;
        })
        .catch(() => {
          if (!cancelled) lyrics = { synced: false, source: "none", lines: [] };
        });
      return () => {
        cancelled = true;
      };
    }
  });

  // Smoothly auto-scroll the active synced lyric line into the center
  $effect(() => {
    const idx = activeLyricIdx;
    if (!ui.lyricsOpen || idx < 0 || !lyricsScrollEl) return;
    const el = lyricsScrollEl.querySelector(`[data-lyric-idx="${idx}"]`);
    if (el instanceof HTMLElement) {
      el.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  });

  const lyricsSourceLabel = $derived.by(() => {
    if (!lyrics) return "";
    if (lyrics.source === "lrc") return t("lyrics_source_lrc");
    if (lyrics.source === "embedded") return t("lyrics_source_embedded");
    if (lyrics.source === "lrclib") return t("lyrics_source_lrclib");
    return "";
  });

  async function toggleFullscreen() {
    await ui.toggleFullscreen();
  }

  async function minimizeWindow() {
    await invoke("minimize_window");
  }

  async function toggleMaximize() {
    await appWindow.toggleMaximize();
  }

  async function closeWindow() {
    await appWindow.close();
  }

  function onSeekInput(e: Event) {
    player.isSeeking = true;
    player.seekPreviewMs = Number((e.target as HTMLInputElement).value);
  }

  async function onSeekCommit(e: Event) {
    const val = Number((e.target as HTMLInputElement).value);
    player.isSeeking = false;
    await player.seekTo(val);
  }

  async function cycleBiome(dir: number) {
    if (ui.settings.background_mode === "wallhaven") {
      if (dir > 0) ui.nextScene();
      else ui.prevScene();
      return;
    }
    const curIdx =
      ui.settings.pixelart_biome === "auto"
        ? ((seed % BIOME_LIST.length) + BIOME_LIST.length) % BIOME_LIST.length
        : BIOME_LIST.findIndex((b) => b.id === ui.settings.pixelart_biome);
    const nextIdx = (curIdx + dir + BIOME_LIST.length) % BIOME_LIST.length;
    await ui.updateSettings({ pixelart_biome: BIOME_LIST[nextIdx].id });
  }
</script>

<div class="now-playing">
  <!-- Background layer -->
  {#if ui.settings.background_mode === "pixelart"}
    <canvas bind:this={canvasEl} class="pixel-bg"></canvas>
  {:else if ui.settings.background_mode === "wallhaven" && activeWallhaven}
    <img src={activeWallhaven.path} alt="" class="img-bg" />
  {:else if ui.settings.background_mode === "custom" && ui.settings.custom_background_path}
    <img src={coverUrl(ui.settings.custom_background_path)} alt="" class="img-bg" />
  {:else if cover}
    <img src={cover} alt="" class="img-bg blurred" />
  {:else}
    <div class="fallback-bg"></div>
  {/if}

  <div class="vignette"></div>

  <!-- Top bar (acts as frameless window drag region when full-window) -->
  <div class="np-top" data-tauri-drag-region>
    <button class="np-icon-btn" onclick={() => (ui.nowPlayingOpen = false)} title="{t('back')} (Esc)">
      <Icon name="back" size={22} />
    </button>

    <div class="np-drag-spacer" data-tauri-drag-region></div>

    <div class="np-top-right">
      <div class="bg-chips">
        {#if ui.settings.background_mode === "pixelart"}
          <span class="chip label-chip">{activeBiomeLabel}</span>
          <button
            class="chip"
            onclick={() => (ui.sceneOffset += 1)}
            title={t("regenerate_scene")}
          >
            <Icon name="dice" size={14} />
            <span>{t("variant")}</span>
          </button>
        {:else if ui.settings.background_mode === "wallhaven"}
          {#each visibleWallhavenTags as tag (tag)}
            <button
              class={["chip", ui.settings.wallhaven_query === tag && "active"]}
              onclick={() => ui.loadWallhaven(tag)}
            >
              #{tag}
            </button>
          {/each}
          <button
            class="chip"
            onclick={() => ui.loadWallhaven(ui.settings.wallhaven_query, "random")}
            title={t("wallhaven_random")}
          >
            <Icon name="dice" size={14} />
          </button>
        {/if}
      </div>

      {#if !ui.isFullscreen}
        <div class="np-win-controls">
          <button class="np-win-btn" onclick={minimizeWindow} title={t("minimize")} aria-label={t("minimize")}>
            <Icon name="minimize" size={14} />
          </button>
          <button class="np-win-btn" onclick={toggleMaximize} title={t("maximize")} aria-label={t("maximize")}>
            <Icon name="maximize" size={12} />
          </button>
          <button class="np-win-btn close" onclick={closeWindow} title={t("close")} aria-label={t("close")}>
            <Icon name="close" size={15} />
          </button>
        </div>
      {/if}
    </div>
  </div>

  <!-- Lyrics overlay -->
  {#if ui.lyricsOpen}
    <div class="lyrics-overlay">
      {#if !lyrics}
        <div class="lyrics-empty">{t("lyrics_loading")}</div>
      {:else if lyrics.lines.length === 0}
        <div class="lyrics-empty">
          {t("lyrics_empty")}<br />
          <span>{t("lyrics_hint")}</span>
        </div>
      {:else}
        <div class="lyrics-panel">
          {#if lyricsSourceLabel}
            <div class="lyrics-source-row">
              <span class="lyrics-source-pill">{lyricsSourceLabel}</span>
              {#if lyrics.synced}
                <span class="lyrics-hint-inline">{t("lyrics_click_hint")}</span>
              {/if}
            </div>
          {/if}
          <div class="lyrics-scroll" bind:this={lyricsScrollEl}>
            {#each lyrics.lines as line, i}
              {#if lyrics.synced && line.time_ms !== null}
                <button
                  type="button"
                  data-lyric-idx={i}
                  class={["lyric-line clickable", i === activeLyricIdx && "active", i < activeLyricIdx && "past"]}
                  onclick={() => {
                    if (line.time_ms !== null) player.seekTo(line.time_ms);
                  }}
                >
                  {line.text || "♪"}
                </button>
              {:else}
                <p class="lyric-line">{line.text || "♪"}</p>
              {/if}
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}

  <!-- Floating Queue button -->
  <button
    class="floating-queue"
    onclick={() => {
      ui.queueOpen = !ui.queueOpen;
      if (ui.queueOpen) {
        ui.audioPanelOpen = false;
        ui.castPanelOpen = false;
      }
    }}
    title={t("queue_tooltip")}
  >
    <Icon name="queue" size={20} />
  </button>

  <!-- Bottom info & controls -->
  <div class="np-bottom">
    <div class="np-hero">
      <div class="np-cover">
        {#if cover}
          <img src={cover} alt={track?.title ?? ""} />
        {:else}
          <div class="np-cover-empty"><Icon name="disc" size={56} /></div>
        {/if}
      </div>

      <div class="np-meta">
        <h1>{track?.title ?? t("no_track")}</h1>
        <div class="np-sub">
          {#if track && track.provider_id !== "subsonic"}
            <button
              type="button"
              class="link-text"
              style="--link-hover: #ffd58a;"
              onclick={() => ui.openArtist(track.artist)}
            >
              {track.artist}
            </button>
            {#if track.album}
              <span> • </span>
              <button
                type="button"
                class="link-text"
                style="--link-hover: #ffd58a;"
                onclick={() => ui.openAlbum(makeAlbumId(track.album_artist || track.artist, track.album))}
              >
                {track.album}
              </button>
            {/if}
            {#if track.year}<span> • {track.year}</span>{/if}
          {:else}
            {track?.artist ?? ""}{track?.album ? ` • ${track.album}` : ""}{track?.year ? ` • ${track.year}` : ""}
          {/if}
        </div>
        {#if spec}
          <div class="np-spec">
            <span>{spec}</span>
            {#if player.snapshot.audio_path.dsp_bypassed}
              <span class="bp-badge">Bit-Perfect</span>
            {/if}
          </div>
        {/if}
      </div>
    </div>

    <div class="np-seek-row">
      <span class="np-time">{formatDuration(player.currentPositionMs)}</span>
      <div class="np-seek">
        <div class="np-seek-track">
          <div class="np-seek-fill" style="width: {progressPct}%;"></div>
        </div>
        <div class="np-seek-thumb" style="left: {progressPct}%;"></div>
        <input
          type="range"
          min="0"
          max={Math.max(1, player.durationMs)}
          step="100"
          value={player.currentPositionMs}
          oninput={onSeekInput}
          onchange={onSeekCommit}
          aria-label={t("col_time")}
        />
      </div>
      <span class="np-time">{formatDuration(player.durationMs)}</span>
    </div>

    <div class="np-controls">
      <div class="np-left">
        <button class="np-btn" onclick={() => player.prev()} title={t("prev")}>
          <Icon name="prev" size={22} />
        </button>
        <button class="np-btn" onclick={() => player.togglePlayPause()} title={player.isPlaying ? t("pause") : t("play")}>
          <Icon name={player.isPlaying ? "pause" : "play"} size={26} />
        </button>
        <button class="np-btn" onclick={() => player.next()} title={t("next")}>
          <Icon name="next" size={22} />
        </button>
        <button
          class={["np-btn muted", player.snapshot.shuffle && "on"]}
          onclick={() => player.toggleShuffle()}
          title={t("shuffle")}
        >
          <Icon name="shuffle" size={18} />
        </button>
        <button
          class={["np-btn muted", player.snapshot.repeat !== "off" && "on"]}
          onclick={() => player.cycleRepeat()}
          title={t("repeat")}
        >
          <Icon name={player.snapshot.repeat === "one" ? "repeat-one" : "repeat"} size={18} />
        </button>
        {#if track && track.provider_id !== "subsonic"}
          <button
            class="np-btn"
            onclick={() => (ui.addToPlaylistTracks = [track])}
            title={t("add_to_playlist")}
          >
            <Icon name="plus" size={20} />
          </button>
        {/if}
        <button class="np-btn" onclick={() => player.setVolume(player.volume > 0 ? 0 : 0.8)} title={t("volume")}>
          <Icon name={player.volume < 0.01 ? "volume-mute" : "volume"} size={19} />
        </button>
        <input
          type="range"
          class="np-vol"
          min="0"
          max="1"
          step="0.01"
          value={player.volume}
          oninput={(e) => player.setVolume(Number((e.target as HTMLInputElement).value))}
        />
        <button
          class={["np-btn text-toggle", ui.lyricsOpen && "on"]}
          onclick={() => (ui.lyricsOpen = !ui.lyricsOpen)}
          title={t("lyrics_toggle")}
        >
          <span>A</span>
        </button>
        <button
          data-popover-toggle="cast"
          class={["np-btn", (ui.castPanelOpen || cast.active) && "on"]}
          onclick={() => {
            ui.castPanelOpen = !ui.castPanelOpen;
            if (ui.castPanelOpen) {
              ui.audioPanelOpen = false;
              ui.queueOpen = false;
            }
          }}
          title={t("cast_btn_title")}
        >
          <Icon name="cast" size={19} />
        </button>
        <button
          data-popover-toggle="audio"
          class={["np-btn", ui.audioPanelOpen && "on"]}
          onclick={() => {
            ui.audioPanelOpen = !ui.audioPanelOpen;
            if (ui.audioPanelOpen) {
              ui.queueOpen = false;
              ui.castPanelOpen = false;
            }
          }}
          title={t("hifi_panel")}
        >
          <Icon name="speaker" size={19} />
        </button>
      </div>

      <div class="np-right">
        {#if ui.settings.background_mode === "pixelart" || ui.settings.background_mode === "wallhaven"}
          <button class="np-btn" onclick={() => cycleBiome(-1)} title={t("prev_bg")}>
            <Icon name="chevron-left" size={22} />
          </button>
          <button class="np-btn" onclick={() => cycleBiome(1)} title={t("next_bg")}>
            <Icon name="chevron-right" size={22} />
          </button>
        {/if}
        <button class="np-btn" onclick={toggleFullscreen} title={t("fullscreen")}>
          <Icon name={ui.isFullscreen ? "fullscreen-exit" : "fullscreen"} size={20} />
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .now-playing {
    position: fixed;
    inset: 0;
    z-index: 40;
    background: #0d1117;
    color: #ffffff;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    animation: npSlideUp 260ms var(--ease-md);
  }

  @keyframes npSlideUp {
    from {
      opacity: 0;
      transform: translateY(26px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }

  .pixel-bg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    image-rendering: pixelated;
    image-rendering: crisp-edges;
  }

  .img-bg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .img-bg.blurred {
    filter: blur(42px) brightness(0.65);
    transform: scale(1.12);
  }

  .fallback-bg {
    position: absolute;
    inset: 0;
    background: radial-gradient(circle at 30% 25%, #2a3342, #0d1117 75%);
  }

  .vignette {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      rgba(0, 0, 0, 0.35) 0%,
      rgba(0, 0, 0, 0.12) 45%,
      rgba(0, 0, 0, 0.72) 100%
    );
    pointer-events: none;
  }

  .np-top {
    position: relative;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 12px 12px 18px;
  }

  .np-drag-spacer {
    flex: 1;
    align-self: stretch;
    min-width: 24px;
  }

  .np-top-right {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .np-win-controls {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-left: 4px;
    padding: 2px;
    border-radius: var(--radius-pill);
    background: rgba(12, 16, 22, 0.34);
    backdrop-filter: blur(8px);
    border: 1px solid rgba(255, 255, 255, 0.12);
  }

  .np-win-btn {
    width: 30px;
    height: 26px;
    border-radius: var(--radius-pill);
    color: rgba(255, 255, 255, 0.86);
    transition: background 120ms var(--ease-md), color 120ms var(--ease-md);
  }

  .np-win-btn:hover {
    background: rgba(255, 255, 255, 0.16);
    color: #ffffff;
  }

  .np-win-btn.close:hover {
    background: #e53935;
    color: #ffffff;
  }

  .np-icon-btn {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.92);
    transition: background 140ms var(--ease-md);
  }

  .np-icon-btn:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .bg-chips {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 5px 11px;
    border-radius: var(--radius-pill);
    background: rgba(12, 16, 22, 0.45);
    backdrop-filter: blur(8px);
    color: rgba(255, 255, 255, 0.9);
    font-size: 12px;
    border: 1px solid rgba(255, 255, 255, 0.16);
    transition: background 140ms var(--ease-md);
  }

  .chip:hover,
  .chip.active {
    background: rgba(255, 255, 255, 0.2);
  }

  .label-chip {
    pointer-events: none;
  }

  .lyrics-overlay {
    position: relative;
    z-index: 2;
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px 60px;
    overflow: hidden;
  }

  .lyrics-panel {
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 100%;
    max-height: 100%;
    overflow: hidden;
  }

  .lyrics-source-row {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 8px;
  }

  .lyrics-source-pill {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    padding: 2px 9px;
    border-radius: var(--radius-pill);
    background: rgba(12, 16, 22, 0.55);
    border: 1px solid rgba(255, 255, 255, 0.22);
    color: rgba(255, 255, 255, 0.9);
  }

  .lyrics-hint-inline {
    font-size: 12px;
    color: rgba(255, 255, 255, 0.65);
    text-shadow: 0 1px 6px rgba(0, 0, 0, 0.55);
  }

  .lyrics-scroll {
    max-height: 100%;
    width: 100%;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    padding: 24px 0 48px;
  }

  .lyric-line {
    font-size: 20px;
    line-height: 1.6;
    margin: 6px 0;
    color: rgba(255, 255, 255, 0.55);
    text-shadow: 0 2px 10px rgba(0, 0, 0, 0.6);
    transition: color 200ms, transform 200ms;
    background: none;
    border: none;
    font-family: inherit;
  }

  .lyric-line.clickable {
    cursor: pointer;
    padding: 2px 12px;
    border-radius: 8px;
  }

  .lyric-line.clickable:hover {
    color: rgba(255, 255, 255, 0.9);
    background: rgba(255, 255, 255, 0.08);
  }

  .lyric-line.active {
    color: #ffffff;
    font-size: 25px;
    font-weight: 600;
  }

  .lyric-line.past {
    color: rgba(255, 255, 255, 0.36);
  }

  .lyrics-empty {
    text-align: center;
    font-size: 17px;
    color: rgba(255, 255, 255, 0.85);
    text-shadow: 0 2px 8px rgba(0, 0, 0, 0.65);
  }

  .lyrics-empty span {
    font-size: 13px;
    color: rgba(255, 255, 255, 0.6);
  }

  .floating-queue {
    position: absolute;
    right: 26px;
    bottom: 162px;
    z-index: 4;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    background: rgba(16, 18, 22, 0.78);
    backdrop-filter: blur(10px);
    color: #ffffff;
    border: 1px solid rgba(255, 255, 255, 0.16);
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.4);
    transition: transform 120ms var(--ease-md), background 140ms var(--ease-md);
  }

  .floating-queue:hover {
    background: rgba(28, 32, 40, 0.92);
    transform: scale(1.06);
  }

  .np-bottom {
    position: relative;
    z-index: 3;
    padding: 0 28px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .np-hero {
    display: flex;
    align-items: flex-end;
    gap: 24px;
  }

  .np-cover {
    width: 196px;
    height: 196px;
    border-radius: 8px;
    overflow: hidden;
    border: 4px solid rgba(255, 255, 255, 0.94);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.52);
    flex-shrink: 0;
    background: #1f2228;
  }

  .np-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .np-cover-empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: rgba(255, 255, 255, 0.6);
  }

  .np-meta {
    min-width: 0;
    padding-bottom: 12px;
  }

  .np-meta h1 {
    margin: 0;
    font-size: 36px;
    font-weight: 500;
    line-height: 1.15;
    text-shadow: 0 2px 16px rgba(0, 0, 0, 0.5);
  }

  .np-sub {
    margin-top: 6px;
    font-size: 16px;
    color: rgba(255, 255, 255, 0.88);
    text-shadow: 0 1px 10px rgba(0, 0, 0, 0.5);
  }

  .np-spec {
    margin-top: 6px;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    font-family: var(--font-mono);
    font-size: 12.5px;
    color: rgba(255, 255, 255, 0.78);
  }

  .bp-badge {
    padding: 2px 8px;
    border-radius: 4px;
    background: rgba(232, 165, 65, 0.28);
    border: 1px solid rgba(255, 212, 128, 0.55);
    color: #ffe2a6;
    font-weight: 600;
    font-size: 11px;
  }

  .np-seek-row {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .np-time {
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: rgba(255, 255, 255, 0.9);
    min-width: 40px;
  }

  .np-seek {
    position: relative;
    flex: 1;
    height: 18px;
    display: flex;
    align-items: center;
  }

  .np-seek-track {
    width: 100%;
    height: 2px;
    background: rgba(255, 255, 255, 0.35);
    border-radius: 999px;
  }

  .np-seek-fill {
    height: 100%;
    background: #ffffff;
    border-radius: 999px;
  }

  .np-seek-thumb {
    position: absolute;
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: #ffffff;
    transform: translateX(-50%);
    box-shadow: 0 1px 6px rgba(0, 0, 0, 0.45);
    pointer-events: none;
  }

  .np-seek input[type="range"] {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }

  .np-controls {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .np-left,
  .np-right {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .np-btn {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.92);
    transition: background 120ms var(--ease-md), color 120ms var(--ease-md);
  }

  .np-btn.muted {
    color: rgba(255, 255, 255, 0.56);
  }

  .np-btn.on {
    color: #ffd58a;
    background: rgba(255, 255, 255, 0.14);
  }

  .np-btn:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .text-toggle span {
    font-size: 16px;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .np-vol {
    -webkit-appearance: none;
    appearance: none;
    width: 96px;
    height: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.35);
    margin: 0 6px;
    cursor: pointer;
  }

  .np-vol::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: #ffffff;
  }
</style>
