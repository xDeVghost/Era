<script lang="ts">
  import { coverUrl, formatDuration, formatTrackSpec } from "../format";
  import { t } from "../i18n.svelte";
  import { cast } from "../stores/cast.svelte";
  import { player } from "../stores/player.svelte";
  import { ui } from "../stores/ui.svelte";
  import Icon from "./Icon.svelte";

  const track = $derived(player.currentTrack);
  const cover = $derived(coverUrl(track?.cover_path));
  const spec = $derived(track ? formatTrackSpec(track, player.snapshot.audio_path) : "");
  const barBg = $derived(
    ui.settings.dynamic_mini_player_tint && track?.surface_color
      ? track.surface_color
      : "var(--mini-player-bg)"
  );
  const progressPct = $derived.by(() => {
    const dur = player.durationMs;
    if (!dur || dur <= 0) return 0;
    return Math.min(100, Math.max(0, (player.currentPositionMs / dur) * 100));
  });

  function onSeekInput(e: Event) {
    player.isSeeking = true;
    player.seekPreviewMs = Number((e.target as HTMLInputElement).value);
  }

  async function onSeekCommit(e: Event) {
    const val = Number((e.target as HTMLInputElement).value);
    player.isSeeking = false;
    await player.seekTo(val);
  }

  let prevVol = 0.8;
  async function toggleMute() {
    if (player.volume > 0.01) {
      prevVol = player.volume;
      await player.setVolume(0);
    } else {
      await player.setVolume(prevVol || 0.8);
    }
  }
</script>

<footer class="mini-player" style="background: {barBg};">
  <div
    class={["track-area", !track && "disabled"]}
    role="button"
    tabindex={track ? 0 : -1}
    onclick={() => {
      if (track) ui.nowPlayingOpen = true;
    }}
    onkeydown={(e) => {
      if (track && (e.key === "Enter" || e.key === " ")) ui.nowPlayingOpen = true;
    }}
    title={track ? t("expand_player") : ""}
  >
    <div class="cover-box">
      {#if cover}
        <img src={cover} alt={track?.title ?? ""} />
      {:else}
        <div class="cover-empty"><Icon name="disc" size={28} /></div>
      {/if}
    </div>
    <div class="track-meta">
      <div class="title">{track?.title ?? t("nothing_playing")}</div>
      <div class="artist">
        {#if track && track.provider_id !== "subsonic"}
          <button
            type="button"
            class="link-text"
            style="--link-hover: #ffd58a;"
            onclick={(e) => {
              e.stopPropagation();
              ui.openArtist(track.artist);
            }}
          >
            {track.artist}
          </button>
        {:else}
          {track?.artist ?? t("pick_track")}
        {/if}
      </div>
      {#if spec}
        <div class="spec">{spec}</div>
      {/if}
    </div>
  </div>

  <div class="center-controls">
    <div class="transport">
      <button
        class={["t-btn subtle", player.snapshot.shuffle && "on"]}
        onclick={() => player.toggleShuffle()}
        title={t("shuffle")}
      >
        <Icon name="shuffle" size={18} />
      </button>
      <button class="t-btn" onclick={() => player.prev()} title={t("prev")}>
        <Icon name="prev" size={22} />
      </button>
      <button
        class="t-play"
        onclick={() => player.togglePlayPause()}
        title={player.isPlaying ? t("pause") : t("play")}
      >
        <Icon name={player.isPlaying ? "pause" : "play"} size={24} />
      </button>
      <button class="t-btn" onclick={() => player.next()} title={t("next")}>
        <Icon name="next" size={22} />
      </button>
      <button
        class={["t-btn subtle", player.snapshot.repeat !== "off" && "on"]}
        onclick={() => player.cycleRepeat()}
        title={t("repeat")}
      >
        <Icon name={player.snapshot.repeat === "one" ? "repeat-one" : "repeat"} size={18} />
      </button>
    </div>

    <div class="seek-row">
      <span class="time">{formatDuration(player.currentPositionMs)}</span>
      <div class="seek-wrap">
        <div class="seek-track">
          <div class="seek-fill" style="width: {progressPct}%;"></div>
        </div>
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
      <span class="time">{formatDuration(player.durationMs)}</span>
    </div>
  </div>

  <div class="right-controls">
    <button
      class="r-btn"
      onclick={() => {
        if (track && track.provider_id !== "subsonic") ui.addToPlaylistTracks = [track];
      }}
      disabled={!track || track.provider_id === "subsonic"}
      title={t("add_to_playlist")}
    >
      <Icon name="playlist-add" size={20} />
    </button>

    <button
      class={["r-btn", ui.queueOpen && "active"]}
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

    <button
      data-popover-toggle="cast"
      class={["r-btn", (ui.castPanelOpen || cast.active) && "active"]}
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

    <button class="r-btn" onclick={toggleMute} title={t("volume")}>
      <Icon name={player.volume < 0.01 ? "volume-mute" : "volume"} size={20} />
    </button>

    <input
      type="range"
      class="vol-slider"
      min="0"
      max="1"
      step="0.01"
      value={player.volume}
      oninput={(e) => player.setVolume(Number((e.target as HTMLInputElement).value))}
      aria-label={t("volume")}
    />

    <button
      data-popover-toggle="audio"
      class={["r-btn", ui.audioPanelOpen && "active"]}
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
</footer>

<style>
  .mini-player {
    height: var(--miniplayer-h);
    display: grid;
    grid-template-columns: minmax(260px, 1.15fr) minmax(320px, 1.35fr) minmax(240px, 0.95fr);
    align-items: center;
    color: rgba(255, 255, 255, 0.95);
    box-shadow: 0 -2px 12px rgba(0, 0, 0, 0.18);
    transition: background 380ms var(--ease-md);
    position: relative;
    z-index: 30;
    flex-shrink: 0;
  }

  .track-area {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 14px;
    width: 100%;
    height: 100%;
    padding: 0 14px 0 0;
    text-align: left;
    min-width: 0;
    color: inherit;
    transition: background 140ms var(--ease-md);
  }

  .track-area:hover:not(.disabled) {
    background: rgba(255, 255, 255, 0.06);
  }

  .track-area.disabled {
    cursor: default;
  }

  .cover-box {
    width: var(--miniplayer-h);
    height: var(--miniplayer-h);
    flex-shrink: 0;
    background: rgba(0, 0, 0, 0.28);
    overflow: hidden;
  }

  .cover-box img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .cover-empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: rgba(255, 255, 255, 0.5);
  }

  .track-meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .title {
    font-size: 14px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .artist {
    font-size: 12.5px;
    color: rgba(255, 255, 255, 0.8);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .spec {
    font-size: 11px;
    font-family: var(--font-mono);
    color: rgba(255, 255, 255, 0.72);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-top: 1px;
  }

  .center-controls {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 0 12px;
  }

  .transport {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .t-btn {
    width: 30px;
    height: 30px;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.92);
    transition: background 120ms var(--ease-md), color 120ms var(--ease-md);
  }

  .t-btn.subtle {
    color: rgba(255, 255, 255, 0.56);
  }

  .t-btn.on {
    color: #ffd58a;
  }

  .t-btn:hover {
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
  }

  .t-play {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.88);
    color: #1f1a14;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.25);
    transition: transform 110ms var(--ease-md), background 120ms var(--ease-md);
  }

  .t-play:hover {
    background: #ffffff;
    transform: scale(1.05);
  }

  .seek-row {
    width: 100%;
    max-width: 480px;
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .time {
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: rgba(255, 255, 255, 0.8);
    min-width: 36px;
    text-align: center;
  }

  .seek-wrap {
    position: relative;
    flex: 1;
    height: 16px;
    display: flex;
    align-items: center;
  }

  .seek-track {
    width: 100%;
    height: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.26);
    overflow: hidden;
  }

  .seek-fill {
    height: 100%;
    background: rgba(255, 255, 255, 0.92);
  }

  .seek-wrap input[type="range"] {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    cursor: pointer;
  }

  .seek-wrap:hover .seek-track {
    height: 4px;
  }

  .right-controls {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    padding-right: 16px;
  }

  .r-btn {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.86);
    transition: background 120ms var(--ease-md), color 120ms var(--ease-md);
  }

  .r-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.12);
    color: #fff;
  }

  .r-btn.active {
    background: rgba(255, 255, 255, 0.2);
    color: #fff;
  }

  .r-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .vol-slider {
    -webkit-appearance: none;
    appearance: none;
    width: 88px;
    height: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.3);
    cursor: pointer;
  }

  .vol-slider::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.95);
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.3);
  }
</style>
