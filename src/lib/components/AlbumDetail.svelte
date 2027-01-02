<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { coverUrl, formatBadgeSpec, formatDuration } from "../format";
  import { pluralTracksLoc, t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { player } from "../stores/player.svelte";
  import { ui } from "../stores/ui.svelte";
  import type { Album, Track } from "../types";
  import Icon from "./Icon.svelte";

  interface Props {
    albumId: string;
    source?: "local" | "subsonic";
    meta?: Album;
  }
  let { albumId, source = "local", meta }: Props = $props();

  let tracks = $state<Track[]>([]);
  let hoveredTrackId = $state<string | null>(null);
  let selectedIds = $state<Set<string>>(new Set());

  const album = $derived(
    source === "subsonic"
      ? (meta ?? null)
      : (library.albums.find((a) => a.id === albumId) ?? meta ?? null)
  );
  const cover = $derived(coverUrl(album?.cover_path ?? tracks[0]?.cover_path));
  const surfaceColor = $derived(album?.surface_color ?? tracks[0]?.surface_color ?? "#3a352f");
  const accentColor = $derived(album?.accent_color ?? tracks[0]?.accent_color ?? "#d9822b");
  const totalDuration = $derived(tracks.reduce((acc, t) => acc + t.duration_ms, 0));

  $effect(() => {
    const id = albumId;
    const src = source;
    let cancelled = false;
    const loader =
      src === "subsonic"
        ? invoke<Track[]>("subsonic_get_album_tracks", { albumId: id })
        : library.getAlbumTracks(id);
    loader
      .then((list) => {
        if (!cancelled) {
          tracks = list;
          selectedIds = new Set();
        }
      })
      .catch((e) => {
        if (!cancelled) ui.showToast(String(e));
      });
    return () => {
      cancelled = true;
    };
  });

  function isCurrent(t: Track): boolean {
    return player.currentTrack?.id === t.id;
  }

  async function onRowClick(e: MouseEvent, track: Track, idx: number) {
    if (source === "local" && (e.ctrlKey || e.metaKey)) {
      const next = new Set(selectedIds);
      if (next.has(track.id)) next.delete(track.id);
      else next.add(track.id);
      selectedIds = next;
      return;
    }
    if (selectedIds.size > 0) {
      selectedIds = new Set();
      return;
    }
    await playFromIndex(idx);
  }

  async function playFromIndex(idx: number) {
    const t = tracks[idx];
    if (t && isCurrent(t)) {
      await player.togglePlayPause();
    } else {
      await player.playTracks(tracks, idx);
    }
  }

  async function playAlbum(shuffle = false) {
    if (!tracks.length) return;
    if (source === "subsonic") {
      if (shuffle && !player.snapshot.shuffle) await player.toggleShuffle();
      if (!shuffle && player.snapshot.shuffle) await player.toggleShuffle();
      await player.playTracks(tracks, 0);
    } else {
      await player.playAlbum(albumId, 0, shuffle);
    }
  }

  async function addAlbumToQueue() {
    if (!tracks.length) return;
    await player.addToQueue(tracks);
    ui.showToast(`${t("added_to_queue")}: ${pluralTracksLoc(tracks.length)}`);
  }

  async function addSelectedToPlaylist() {
    const chosen = tracks.filter((t) => selectedIds.has(t.id));
    if (chosen.length) {
      ui.addToPlaylistTracks = chosen;
    }
  }

  function openCoverContextMenu(e: MouseEvent) {
    if (source !== "local") return;
    e.preventDefault();
    e.stopPropagation();
    ui.openContextMenu(e.clientX, e.clientY, [
      {
        label: t("ctx_load_cover"),
        icon: "image",
        action: async () => {
          await library.pickAndSetAlbumCover(albumId);
        },
      },
      {
        label: t("ctx_fetch_cover_online"),
        icon: "download",
        action: async () => {
          await library.fetchAlbumCoverOnline(albumId);
        },
      },
      {
        label: t("ctx_show_in_explorer"),
        icon: "folder",
        action: async () => {
          try {
            await invoke("show_album_in_explorer", { albumId });
          } catch (err) {
            ui.showToast(String(err));
          }
        },
      },
      { kind: "separator" },
      {
        label: t("ctx_refresh"),
        icon: "refresh",
        shortcut: "Ctrl+R",
        action: async () => {
          await library.rescan();
          await library.refreshAll();
        },
      },
    ]);
  }
</script>

<div class="album-page">
  <div class="hero-backdrop" style="background: {surfaceColor};">
    <div class="hero-topbar">
      <button class="hero-icon-btn" onclick={() => ui.goBack()} title={t("back")}>
        <Icon name="back" size={22} />
      </button>
      <div class="hero-topbar-right">
        {#if source === "local"}
          {#if selectedIds.size > 0}
            <button class="selection-chip" onclick={addSelectedToPlaylist}>
              <Icon name="playlist-add" size={16} />
              <span>{t("to_playlist_count")} ({selectedIds.size})</span>
            </button>
            <button class="hero-icon-btn" onclick={() => (selectedIds = new Set())} title={t("clear_selection")}>
              <Icon name="close" size={20} />
            </button>
          {:else}
            <button
              class="hero-icon-btn"
              onclick={() => (ui.addToPlaylistTracks = tracks)}
              title={t("add_to_playlist")}
            >
              <Icon name="playlist-add" size={21} />
            </button>
          {/if}
        {/if}
      </div>
    </div>
  </div>

  <div class="album-card-sheet">
    <div class="album-header">
      <div class="cover-panel" style="background: linear-gradient(145deg, {surfaceColor}, rgba(0,0,0,0.28));">
        <div class="cover-frame" role="region" aria-label={album?.title ?? "Album"} oncontextmenu={openCoverContextMenu}>
          {#if cover}
            <img src={cover} alt={album?.title ?? "Album"} />
          {:else}
            <div class="cover-empty"><Icon name="disc" size={72} /></div>
          {/if}
        </div>
      </div>

      <div class="info-and-tracks">
        <div class="info-section">
          <div class="info-text">
            <h1>{album?.title ?? tracks[0]?.album ?? t("album_fallback")}</h1>
            <div class="artist-line">
              {#if source === "local" && (album?.artist || tracks[0]?.album_artist)}
                <button
                  type="button"
                  class="link-text"
                  onclick={() => ui.openArtist(album?.artist ?? tracks[0]?.album_artist ?? "")}
                >
                  {album?.artist ?? tracks[0]?.album_artist ?? ""}
                </button>
              {:else}
                {album?.artist ?? tracks[0]?.album_artist ?? ""}
              {/if}
            </div>
            <div class="meta-line">
              {#if album?.year}<span>{album.year}</span><span>•</span>{/if}
              <span>{pluralTracksLoc(tracks.length)}</span>
              <span>•</span>
              <span>{formatDuration(totalDuration)}</span>
            </div>
          </div>

          <div class="cta-row">
            <button
              class="fab-action primary"
              style="background: {accentColor};"
              onclick={() => playAlbum(false)}
              title={t("play_album")}
            >
              <Icon name="play" size={22} />
            </button>
            <button
              class="fab-action"
              style="color: {accentColor}; border-color: {accentColor}55;"
              onclick={() => playAlbum(true)}
              title={t("shuffle")}
            >
              <Icon name="shuffle" size={19} />
            </button>
            <button
              class="fab-action"
              style="color: {accentColor}; border-color: {accentColor}55;"
              onclick={addAlbumToQueue}
              title={t("add_to_queue")}
            >
              <Icon name="playlist-add" size={19} />
            </button>
          </div>
        </div>

        <div class="track-table-head">
          <div class="col-num">#</div>
          <div class="col-title">{t("col_track")}</div>
          <div class="col-format">{t("col_format")}</div>
          <div class="col-dur">{t("col_time")}</div>
          <div class="col-actions"></div>
        </div>

        <div class="track-list">
          {#each tracks as track, idx (track.id)}
            <div
              class={["track-row", isCurrent(track) && "active", selectedIds.has(track.id) && "selected"]}
              style="--row-accent: {accentColor}"
              role="button"
              tabindex="0"
              onmouseenter={() => (hoveredTrackId = track.id)}
              onmouseleave={() => (hoveredTrackId = null)}
              onclick={(e) => onRowClick(e, track, idx)}
              oncontextmenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                ui.closeContextMenu();
              }}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") playFromIndex(idx);
              }}
            >
              <div class="col-num">
                {#if hoveredTrackId === track.id}
                  <button
                    class="row-play-btn"
                    onclick={(e) => {
                      e.stopPropagation();
                      playFromIndex(idx);
                    }}
                    title={isCurrent(track) && player.isPlaying ? t("pause") : t("play")}
                    aria-label={isCurrent(track) && player.isPlaying ? t("pause") : t("play")}
                  >
                    <Icon name={isCurrent(track) && player.isPlaying ? "pause" : "play"} size={18} />
                  </button>
                {:else if isCurrent(track)}
                  <span class={["eq-bars", !player.isPlaying && "paused"]} style="color: {accentColor}">
                    <span></span><span></span><span></span>
                  </span>
                {:else}
                  <span class="num-text">{track.track_number ?? idx + 1}</span>
                {/if}
              </div>

              <div class="col-title">
                <div class="t-title">{track.title}</div>
                {#if track.artist && track.artist !== album?.artist}
                  <div class="t-artist">{track.artist}</div>
                {/if}
              </div>

              <div class="col-format">
                <span class="format-badge">{formatBadgeSpec(track)}</span>
              </div>

              <div class="col-dur">{formatDuration(track.duration_ms)}</div>

              <div class="col-actions">
                <button
                  class="mini-action"
                  onclick={(e) => {
                    e.stopPropagation();
                    player.addToQueue([track]);
                    ui.showToast(`«${track.title}» — ${t("added_track_to_queue")}`);
                  }}
                  title={t("add_to_queue")}
                >
                  <Icon name="plus" size={16} />
                </button>
                {#if source === "local"}
                  <button
                    class="mini-action"
                    onclick={(e) => {
                      e.stopPropagation();
                      ui.addToPlaylistTracks = [track];
                    }}
                    title={t("add_to_playlist")}
                  >
                    <Icon name="playlist-add" size={16} />
                  </button>
                  <button
                    class="mini-action"
                    onclick={(e) => {
                      e.stopPropagation();
                      ui.tagEditorTrack = track;
                    }}
                    title={t("edit_tags")}
                  >
                    <Icon name="edit" size={15} />
                  </button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      </div>
    </div>
  </div>
</div>

<style>
  .album-page {
    height: 100%;
    overflow-y: auto;
    position: relative;
    background: var(--bg);
    padding-bottom: 36px;
  }

  .hero-backdrop {
    height: 190px;
    width: 100%;
    transition: background 320ms var(--ease-md);
  }

  .hero-topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 20px;
  }

  .hero-topbar-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .hero-icon-btn {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.92);
    transition: background 140ms var(--ease-md);
  }

  .hero-icon-btn:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .selection-chip {
    gap: 6px;
    padding: 6px 14px;
    border-radius: var(--radius-pill);
    background: rgba(255, 255, 255, 0.2);
    color: #fff;
    font-size: 13px;
    font-weight: 500;
  }

  .album-card-sheet {
    max-width: 1120px;
    margin: -120px auto 0;
    padding: 0 28px;
    position: relative;
    z-index: 2;
  }

  .album-header {
    display: grid;
    grid-template-columns: 330px 1fr;
    background: var(--bg-elevated);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-2);
    overflow: hidden;
    min-height: 400px;
  }

  @media (max-width: 900px) {
    .album-header {
      grid-template-columns: 1fr;
    }
    .cover-panel {
      padding: 24px;
    }
  }

  .cover-panel {
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: 28px;
  }

  .cover-frame {
    width: 100%;
    aspect-ratio: 1 / 1;
    border-radius: 4px;
    overflow: hidden;
    background: #2b2b30;
    border: 3px solid rgba(255, 255, 255, 0.92);
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.35);
  }

  .cover-frame img {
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
    color: rgba(255, 255, 255, 0.7);
  }

  .info-and-tracks {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .info-section {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    padding: 26px 26px 20px;
    gap: 16px;
    border-bottom: 1px solid var(--border);
  }

  .info-text h1 {
    margin: 0;
    font-size: 26px;
    font-weight: 600;
    color: var(--text-primary);
    line-height: 1.18;
  }

  .artist-line {
    margin-top: 6px;
    font-size: 15px;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .meta-line {
    margin-top: 4px;
    display: flex;
    gap: 8px;
    font-size: 12.5px;
    color: var(--text-muted);
  }

  .cta-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-shrink: 0;
  }

  .fab-action {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    border: 1.5px solid transparent;
    background: var(--bg-subtle);
    transition: transform 130ms var(--ease-md), filter 130ms var(--ease-md), background 130ms var(--ease-md);
  }

  .fab-action:hover {
    transform: scale(1.06);
    filter: brightness(1.05);
  }

  .fab-action.primary {
    width: 44px;
    height: 44px;
    color: #ffffff;
    box-shadow: var(--shadow-2);
  }

  .track-table-head {
    display: grid;
    grid-template-columns: 44px 1fr 100px 64px 96px;
    align-items: center;
    padding: 10px 18px 8px;
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
    border-bottom: 1px solid var(--border);
  }

  .track-list {
    display: flex;
    flex-direction: column;
    padding: 4px 0 8px;
  }

  .track-row {
    display: grid;
    grid-template-columns: 44px 1fr 100px 64px 96px;
    align-items: center;
    min-height: 46px;
    padding: 4px 18px;
    cursor: pointer;
    transition: background 120ms var(--ease-md);
  }

  .track-row:hover {
    background: var(--bg-hover);
  }

  .track-row.active {
    background: color-mix(in srgb, var(--row-accent) 10%, transparent);
  }

  .track-row.selected {
    background: var(--accent-soft);
  }

  .col-num {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    color: var(--text-secondary);
  }

  .num-text {
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .row-play-btn {
    width: 30px;
    height: 30px;
    border-radius: 50%;
    color: var(--row-accent);
    background: color-mix(in srgb, var(--row-accent) 14%, transparent);
  }

  .col-title {
    min-width: 0;
    padding-right: 12px;
  }

  .t-title {
    font-size: 13.5px;
    font-weight: 500;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .track-row.active .t-title {
    color: var(--row-accent);
    font-weight: 600;
  }

  .t-artist {
    font-size: 12px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .format-badge {
    display: inline-block;
    padding: 2px 7px;
    border-radius: 4px;
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    font-family: var(--font-mono);
    background: var(--bg-subtle);
    color: var(--text-secondary);
  }

  .col-dur {
    font-size: 12.5px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    text-align: right;
    padding-right: 8px;
  }

  .col-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 2px;
    opacity: 0;
    transition: opacity 120ms var(--ease-md);
  }

  .track-row:hover .col-actions {
    opacity: 1;
  }

  .mini-action {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    color: var(--text-secondary);
  }

  .mini-action:hover {
    background: var(--bg-active);
    color: var(--text-primary);
  }
</style>
