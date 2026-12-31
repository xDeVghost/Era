<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { coverUrl, formatBadgeSpec, formatDuration } from "../format";
  import { pluralTracksLoc, t } from "../i18n.svelte";
  import { player } from "../stores/player.svelte";
  import { ui } from "../stores/ui.svelte";
  import type { Album, Playlist, SubsonicSearchResult, Track } from "../types";
  import Icon from "./Icon.svelte";

  let subTab = $state<"albums" | "playlists" | "search">("albums");
  let listType = $state<"newest" | "alphabeticalByName" | "recent" | "random">("newest");
  let albums = $state<Album[]>([]);
  let playlists = $state<Playlist[]>([]);
  let searchQuery = $state("");
  let searchRes = $state<SubsonicSearchResult | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);

  const configured = $derived(
    !!ui.settings.subsonic_url.trim() && !!ui.settings.subsonic_username.trim()
  );

  async function loadAlbums() {
    if (!configured) return;
    loading = true;
    error = null;
    try {
      albums = await invoke<Album[]>("subsonic_get_albums", { listType });
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function loadPlaylists() {
    if (!configured) return;
    loading = true;
    error = null;
    try {
      playlists = await invoke<Playlist[]>("subsonic_get_playlists");
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function runSearch() {
    if (!configured || !searchQuery.trim()) {
      searchRes = null;
      return;
    }
    loading = true;
    error = null;
    try {
      searchRes = await invoke<SubsonicSearchResult>("subsonic_search", {
        query: searchQuery.trim(),
      });
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (!configured) return;
    const st = subTab;
    const _lt = listType;
    if (st === "albums") loadAlbums();
    else if (st === "playlists") loadPlaylists();
  });

  async function playAlbumQuick(e: Event, album: Album) {
    e.stopPropagation();
    try {
      const tracks = await invoke<Track[]>("subsonic_get_album_tracks", {
        albumId: album.id,
      });
      await player.playTracks(tracks, 0);
    } catch (err) {
      ui.showToast(String(err));
    }
  }
</script>

<div class="server-page">
  {#if !configured}
    <div class="empty-state">
      <Icon name="disc" size={52} />
      <h2>{t("server_not_configured")}</h2>
      <p>{t("server_not_configured_desc")}</p>
      <button class="primary-btn" onclick={() => (ui.settingsOpen = true)}>
        <Icon name="settings" size={18} />
        <span>{t("server_open_settings")}</span>
      </button>
    </div>
  {:else}
    <div class="sub-toolbar">
      <div class="sub-tabs">
        <button
          class={subTab === "albums" ? "active" : ""}
          onclick={() => (subTab = "albums")}
        >
          {t("tab_albums")}
        </button>
        <button
          class={subTab === "playlists" ? "active" : ""}
          onclick={() => (subTab = "playlists")}
        >
          {t("tab_playlists")}
        </button>
        <button
          class={subTab === "search" ? "active" : ""}
          onclick={() => (subTab = "search")}
        >
          <Icon name="search" size={16} />
          <span>{t("server_search_placeholder").replace("...", "")}</span>
        </button>
      </div>

      {#if subTab === "albums"}
        <div class="right-controls">
          <select bind:value={listType}>
            <option value="newest">{t("server_sort_newest")}</option>
            <option value="alphabeticalByName">{t("server_sort_alpha")}</option>
            <option value="recent">{t("server_sort_recent")}</option>
            <option value="random">{t("server_sort_random")}</option>
          </select>
          <button class="icon-btn" onclick={loadAlbums} title={t("refresh")}>
            <Icon name="refresh" size={18} />
          </button>
        </div>
      {:else if subTab === "playlists"}
        <button class="icon-btn" onclick={loadPlaylists} title={t("refresh")}>
          <Icon name="refresh" size={18} />
        </button>
      {/if}
    </div>

    {#if error}
      <div class="err-banner">
        <span>{error}</span>
        <button
          class="retry-btn"
          onclick={() => {
            if (subTab === "albums") loadAlbums();
            else if (subTab === "playlists") loadPlaylists();
            else runSearch();
          }}
        >
          {t("retry")}
        </button>
      </div>
    {/if}

    {#if subTab === "search"}
      <form
        class="search-bar"
        onsubmit={(e) => {
          e.preventDefault();
          runSearch();
        }}
      >
        <input
          type="text"
          bind:value={searchQuery}
          placeholder={t("server_search_placeholder")}
        />
        <button type="submit" class="primary-btn small">
          <Icon name="search" size={16} />
        </button>
      </form>
    {/if}

    {#if loading}
      <div class="loading-box">{t("scanning")}</div>
    {:else if subTab === "albums"}
      {#if albums.length === 0}
        <div class="empty-inline">{t("server_empty")}</div>
      {:else}
        <div class="albums-grid">
          {#each albums as album (album.id)}
            <div
              class="album-card"
              role="button"
              tabindex="0"
              onclick={() => ui.openAlbum(album.id, "subsonic", album)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ")
                  ui.openAlbum(album.id, "subsonic", album);
              }}
            >
              <div class="cover-wrap">
                {#if coverUrl(album.cover_path)}
                  <img src={coverUrl(album.cover_path)} alt={album.title} loading="lazy" />
                {:else}
                  <div class="cover-placeholder"><Icon name="disc" size={48} /></div>
                {/if}
                <button
                  class="hover-play"
                  onclick={(e) => playAlbumQuick(e, album)}
                  aria-label={album.title}
                >
                  <Icon name="play" size={24} />
                </button>
              </div>
              <div class="meta">
                <div class="title" title={album.title}>{album.title}</div>
                <div class="subtitle" title={album.artist}>
                  {album.artist}{album.year ? ` • ${album.year}` : ""}
                </div>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    {:else if subTab === "playlists"}
      {#if playlists.length === 0}
        <div class="empty-inline">{t("pl_empty_title")}</div>
      {:else}
        <div class="albums-grid">
          {#each playlists as pl (pl.id)}
            <div
              class="album-card"
              role="button"
              tabindex="0"
              onclick={() => ui.openPlaylist(pl.id, "subsonic", pl)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ")
                  ui.openPlaylist(pl.id, "subsonic", pl);
              }}
            >
              <div class="cover-wrap">
                {#if coverUrl(pl.cover_paths[0])}
                  <img src={coverUrl(pl.cover_paths[0])} alt={pl.name} loading="lazy" />
                {:else}
                  <div class="cover-placeholder"><Icon name="queue" size={44} /></div>
                {/if}
              </div>
              <div class="meta">
                <div class="title">{pl.name}</div>
                <div class="subtitle">{pluralTracksLoc(pl.track_count)}</div>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    {:else if subTab === "search" && searchRes}
      {#if searchRes.albums.length > 0}
        <h3 class="sec-h">{t("artist_albums")}</h3>
        <div class="albums-grid" style="margin-bottom:24px;">
          {#each searchRes.albums as album (album.id)}
            <div
              class="album-card"
              role="button"
              tabindex="0"
              onclick={() => ui.openAlbum(album.id, "subsonic", album)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ")
                  ui.openAlbum(album.id, "subsonic", album);
              }}
            >
              <div class="cover-wrap">
                {#if coverUrl(album.cover_path)}
                  <img src={coverUrl(album.cover_path)} alt={album.title} loading="lazy" />
                {:else}
                  <div class="cover-placeholder"><Icon name="disc" size={44} /></div>
                {/if}
              </div>
              <div class="meta">
                <div class="title">{album.title}</div>
                <div class="subtitle">{album.artist}</div>
              </div>
            </div>
          {/each}
        </div>
      {/if}

      {#if searchRes.tracks.length > 0}
        <h3 class="sec-h">{t("artist_tracks")}</h3>
        <div class="track-list">
          {#each searchRes.tracks as track, idx (track.id)}
            <div
              class="t-row"
              role="button"
              tabindex="0"
              onclick={() => player.playTracks(searchRes!.tracks, idx)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ")
                  player.playTracks(searchRes!.tracks, idx);
              }}
            >
              <div class="t-thumb">
                {#if coverUrl(track.cover_path)}
                  <img src={coverUrl(track.cover_path)} alt="" loading="lazy" />
                {:else}
                  <Icon name="music" size={16} />
                {/if}
              </div>
              <div class="t-info">
                <div class="t-title">{track.title}</div>
                <div class="t-sub">{track.artist} • {track.album}</div>
              </div>
              <span class="fmt">{formatBadgeSpec(track)}</span>
              <span class="dur">{formatDuration(track.duration_ms)}</span>
            </div>
          {/each}
        </div>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .server-page {
    height: 100%;
    overflow-y: auto;
    padding: 0 24px 36px;
  }

  .sub-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 0 18px;
    gap: 12px;
  }

  .sub-tabs {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .sub-tabs button {
    gap: 6px;
    height: 32px;
    padding: 0 14px;
    border-radius: var(--radius-pill);
    background: var(--bg-subtle);
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 500;
  }

  .sub-tabs button.active {
    background: var(--accent);
    color: #fff;
  }

  .right-controls {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .right-controls select {
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-subtle);
    color: var(--text-primary);
    font-size: 13px;
  }

  .right-controls select option {
    background: var(--surface-popover);
    color: var(--text-primary);
  }

  .err-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: rgba(229, 57, 53, 0.14);
    color: #e53935;
    font-size: 13px;
    margin-bottom: 16px;
  }

  .retry-btn {
    height: 28px;
    padding: 0 12px;
    border-radius: var(--radius-pill);
    background: rgba(229, 57, 53, 0.16);
    color: #e53935;
    font-size: 12.5px;
    font-weight: 500;
    flex-shrink: 0;
  }

  .retry-btn:hover {
    background: rgba(229, 57, 53, 0.24);
  }

  .search-bar {
    display: flex;
    gap: 8px;
    max-width: 460px;
    margin-bottom: 20px;
  }

  .search-bar input {
    flex: 1;
    height: 38px;
    padding: 0 14px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--border-strong);
    background: var(--bg-elevated);
    font-size: 13.5px;
  }

  .albums-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(172px, 1fr));
    gap: 20px;
  }

  .album-card {
    background: var(--bg-elevated);
    border-radius: var(--radius-sm);
    overflow: hidden;
    box-shadow: var(--shadow-1);
    cursor: pointer;
    transition: transform 160ms var(--ease-md), box-shadow 160ms var(--ease-md);
  }

  .album-card:hover {
    transform: translateY(-2px);
    box-shadow: var(--shadow-2);
  }

  .cover-wrap {
    position: relative;
    width: 100%;
    aspect-ratio: 1 / 1;
    background: var(--bg-subtle);
    overflow: hidden;
  }

  .cover-wrap img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .cover-placeholder {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .hover-play {
    position: absolute;
    right: 10px;
    bottom: 10px;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--accent);
    color: #fff;
    opacity: 0;
    transform: translateY(6px);
    transition: opacity 150ms, transform 150ms;
    box-shadow: var(--shadow-2);
  }

  .album-card:hover .hover-play {
    opacity: 1;
    transform: translateY(0);
  }

  .meta {
    padding: 10px 12px 12px;
  }

  .title {
    font-size: 13.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .subtitle {
    font-size: 12px;
    color: var(--text-secondary);
    margin-top: 2px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sec-h {
    font-size: 15px;
    font-weight: 600;
    margin: 0 0 12px;
  }

  .track-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .t-row {
    display: grid;
    grid-template-columns: 42px 1fr 96px 58px;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .t-row:hover {
    background: var(--bg-hover);
  }

  .t-thumb {
    width: 38px;
    height: 38px;
    border-radius: 4px;
    overflow: hidden;
    background: var(--bg-subtle);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .t-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .t-info {
    min-width: 0;
  }

  .t-title {
    font-size: 13.5px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .t-sub {
    font-size: 12px;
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

  .empty-state {
    height: 60vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    text-align: center;
    color: var(--text-muted);
  }

  .empty-state h2 {
    margin: 0;
    color: var(--text-primary);
    font-weight: 500;
  }

  .empty-state p {
    margin: 0 0 10px;
    max-width: 420px;
    color: var(--text-secondary);
  }

  .empty-inline,
  .loading-box {
    padding: 60px 0;
    text-align: center;
    color: var(--text-muted);
  }

  .primary-btn {
    gap: 8px;
    height: 38px;
    padding: 0 18px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: #fff;
    font-weight: 500;
  }

  .primary-btn.small {
    height: 38px;
    padding: 0 14px;
  }
</style>
