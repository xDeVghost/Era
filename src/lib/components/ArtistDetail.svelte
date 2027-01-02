<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { coverUrl, formatBadgeSpec, formatDuration, makeAlbumId } from "../format";
  import { pluralAlbumsLoc, pluralTracksLoc, t } from "../i18n.svelte";
  import { player } from "../stores/player.svelte";
  import { ui } from "../stores/ui.svelte";
  import type { ArtistDetail } from "../types";
  import Icon from "./Icon.svelte";

  interface Props {
    artistName: string;
  }
  let { artistName }: Props = $props();

  let detail = $state<ArtistDetail | null>(null);
  let hoveredTrackId = $state<string | null>(null);

  $effect(() => {
    const name = artistName;
    let cancelled = false;
    invoke<ArtistDetail>("get_artist_detail", { artistName: name })
      .then((res) => {
        if (!cancelled) detail = res;
      })
      .catch((e) => console.error(e));
    return () => {
      cancelled = true;
    };
  });

  async function onTrackClick(idx: number) {
    const tr = detail?.tracks[idx];
    if (!tr) return;
    if (player.currentTrack?.id === tr.id) {
      await player.togglePlayPause();
    } else {
      await player.playTracks(detail!.tracks, idx);
    }
  }

  const surface = $derived(detail?.surface_color ?? "#3a352f");
  const accent = $derived(detail?.accent_color ?? "#d9822b");
</script>

<div class="artist-page">
  <div class="hero" style="background: {surface};">
    <div class="hero-top">
      <button class="hero-back" onclick={() => ui.goBack()} title={t("back")}>
        <Icon name="back" size={22} />
      </button>
    </div>

    <div class="hero-content">
      <div class="artist-avatar">
        {#if coverUrl(detail?.albums[0]?.cover_path)}
          <img src={coverUrl(detail?.albums[0]?.cover_path)} alt={artistName} />
        {:else}
          <Icon name="disc" size={48} />
        {/if}
      </div>

      <div class="hero-meta">
        <h1>{artistName}</h1>
        {#if detail}
          <div class="stats">
            <span>{pluralAlbumsLoc(detail.albums.length)}</span>
            <span>•</span>
            <span>{pluralTracksLoc(detail.tracks.length)}</span>
            <span>•</span>
            <span>{formatDuration(detail.total_duration_ms)}</span>
          </div>
        {/if}
      </div>

      {#if detail && detail.tracks.length > 0}
        <div class="hero-cta">
          <button
            class="play-btn"
            style="background: {accent};"
            onclick={() => player.playTracks(detail!.tracks, 0)}
            title={t("play_all")}
          >
            <Icon name="play" size={22} />
          </button>
          <button
            class="shuf-btn"
            onclick={async () => {
              if (!player.snapshot.shuffle) await player.toggleShuffle();
              await player.playTracks(detail!.tracks, 0);
            }}
            title={t("shuffle")}
          >
            <Icon name="shuffle" size={19} />
          </button>
        </div>
      {/if}
    </div>
  </div>

  {#if detail}
    <div class="body">
      {#if detail.albums.length > 0}
        <section class="sec">
          <h2>{t("artist_albums")}</h2>
          <div class="albums-grid">
            {#each detail.albums as album (album.id)}
              <div
                class="album-card"
                role="button"
                tabindex="0"
                onclick={() => ui.openAlbum(album.id)}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") ui.openAlbum(album.id);
                }}
              >
                <div class="cover-wrap">
                  {#if coverUrl(album.cover_path)}
                    <img src={coverUrl(album.cover_path)} alt={album.title} loading="lazy" />
                  {:else}
                    <div class="cover-empty"><Icon name="disc" size={44} /></div>
                  {/if}
                </div>
                <div class="meta">
                  <div class="al-title">{album.title}</div>
                  {#if album.year}
                    <div class="al-year">{album.year}</div>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      {#if detail.tracks.length > 0}
        <section class="sec">
          <h2>{t("artist_tracks")}</h2>
          <div class="track-list">
            {#each detail.tracks as track, idx (track.id)}
              <div
                class={["t-row", player.currentTrack?.id === track.id && "active"]}
                style="--row-accent: {accent}"
                role="button"
                tabindex="0"
                onmouseenter={() => (hoveredTrackId = track.id)}
                onmouseleave={() => (hoveredTrackId = null)}
                onclick={() => onTrackClick(idx)}
                oncontextmenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  ui.closeContextMenu();
                }}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") onTrackClick(idx);
                }}
              >
                <div class="t-num">
                  {#if hoveredTrackId === track.id}
                    <Icon name={player.currentTrack?.id === track.id && player.isPlaying ? "pause" : "play"} size={18} />
                  {:else if player.currentTrack?.id === track.id}
                    <span class={["eq-bars", !player.isPlaying && "paused"]} style="color: {accent}">
                      <span></span><span></span><span></span>
                    </span>
                  {:else}
                    <span>{idx + 1}</span>
                  {/if}
                </div>
                <div class="t-info">
                  <div class="t-title">{track.title}</div>
                </div>
                <div class="t-album">
                  <button
                    type="button"
                    class="link-text"
                    onclick={(e) => {
                      e.stopPropagation();
                      ui.openAlbum(makeAlbumId(track.album_artist || track.artist, track.album));
                    }}
                  >
                    {track.album}
                  </button>
                </div>
                <span class="fmt">{formatBadgeSpec(track)}</span>
                <span class="dur">{formatDuration(track.duration_ms)}</span>
              </div>
            {/each}
          </div>
        </section>
      {/if}
    </div>
  {/if}
</div>

<style>
  .artist-page {
    height: 100%;
    overflow-y: auto;
    background: var(--bg);
    padding-bottom: 36px;
  }

  .hero {
    padding: 14px 24px 28px;
    color: #fff;
  }

  .hero-top {
    margin-bottom: 14px;
  }

  .hero-back {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.92);
  }

  .hero-back:hover {
    background: rgba(255, 255, 255, 0.14);
  }

  .hero-content {
    display: flex;
    align-items: center;
    gap: 22px;
    max-width: 1120px;
    margin: 0 auto;
  }

  .artist-avatar {
    width: 108px;
    height: 108px;
    border-radius: 50%;
    overflow: hidden;
    background: rgba(0, 0, 0, 0.25);
    border: 3px solid rgba(255, 255, 255, 0.85);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.35);
  }

  .artist-avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .hero-meta {
    flex: 1;
    min-width: 0;
  }

  .hero-meta h1 {
    margin: 0;
    font-size: 32px;
    font-weight: 600;
  }

  .stats {
    margin-top: 6px;
    display: flex;
    gap: 8px;
    font-size: 13.5px;
    color: rgba(255, 255, 255, 0.82);
  }

  .hero-cta {
    display: flex;
    gap: 10px;
  }

  .play-btn {
    width: 46px;
    height: 46px;
    border-radius: 50%;
    color: #fff;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35);
  }

  .shuf-btn {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.16);
    color: #fff;
  }

  .body {
    max-width: 1120px;
    margin: 0 auto;
    padding: 24px 28px 0;
    display: flex;
    flex-direction: column;
    gap: 28px;
  }

  .sec h2 {
    margin: 0 0 14px;
    font-size: 17px;
    font-weight: 600;
  }

  .albums-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 18px;
  }

  .album-card {
    background: var(--bg-elevated);
    border-radius: var(--radius-sm);
    overflow: hidden;
    box-shadow: var(--shadow-1);
    cursor: pointer;
    transition: transform 150ms, box-shadow 150ms;
  }

  .album-card:hover {
    transform: translateY(-2px);
    box-shadow: var(--shadow-2);
  }

  .cover-wrap {
    width: 100%;
    aspect-ratio: 1 / 1;
    background: var(--bg-subtle);
  }

  .cover-wrap img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .cover-empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .meta {
    padding: 10px 12px 12px;
  }

  .al-title {
    font-size: 13.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .al-year {
    font-size: 12px;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .track-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .t-row {
    display: grid;
    grid-template-columns: 38px 1.3fr 1fr 96px 56px;
    align-items: center;
    gap: 10px;
    padding: 7px 12px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .t-row:hover {
    background: var(--bg-hover);
  }

  .t-row.active {
    background: color-mix(in srgb, var(--row-accent) 12%, transparent);
  }

  .t-num {
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .t-title {
    font-size: 13.5px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .t-row.active .t-title {
    color: var(--row-accent);
    font-weight: 600;
  }

  .t-album {
    font-size: 12.5px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fmt {
    font-family: var(--font-mono);
    font-size: 10.5px;
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--bg-subtle);
    color: var(--text-secondary);
    text-align: center;
  }

  .dur {
    font-size: 12.5px;
    color: var(--text-secondary);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
</style>
