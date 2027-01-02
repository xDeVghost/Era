<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { coverUrl } from "../format";
  import { t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { player } from "../stores/player.svelte";
  import { ui } from "../stores/ui.svelte";
  import type { Album } from "../types";
  import Icon from "./Icon.svelte";

  async function onSortByChange(e: Event) {
    const next = (e.target as HTMLSelectElement).value as typeof library.albumSortBy;
    library.albumSortBy = next;
    await ui.updateSettings({ album_sort_by: next });
    await library.refreshAlbums();
  }

  async function toggleSortOrder() {
    const next = !library.albumSortAsc;
    library.albumSortAsc = next;
    await ui.updateSettings({ album_sort_asc: next });
    await library.refreshAlbums();
  }

  async function playAll(shuffle: boolean) {
    if (!library.tracks.length) return;
    if (shuffle && !player.snapshot.shuffle) await player.toggleShuffle();
    if (!shuffle && player.snapshot.shuffle) await player.toggleShuffle();
    await player.playTracks(library.tracks, 0);
  }

  const missingCoversCount = $derived(
    library.albums.filter((a) => !a.cover_path).length
  );

  async function playAlbumQuick(e: Event, album: Album) {
    e.stopPropagation();
    await player.playAlbum(album.id, 0);
  }

  function openAlbumContextMenu(e: MouseEvent, album: Album) {
    e.preventDefault();
    e.stopPropagation();
    ui.openContextMenu(e.clientX, e.clientY, [
      {
        label: t("play"),
        icon: "play",
        action: async () => {
          await player.playAlbum(album.id, 0);
        },
      },
      {
        label: t("add_to_queue"),
        icon: "plus",
        action: async () => {
          const list = await library.getAlbumTracks(album.id);
          await player.addToQueue(list);
          ui.showToast(t("added_to_queue"));
        },
      },
      {
        label: t("add_to_playlist"),
        icon: "playlist-add",
        action: async () => {
          const list = await library.getAlbumTracks(album.id);
          ui.addToPlaylistTracks = list;
        },
      },
      { kind: "separator" },
      {
        label: t("ctx_load_cover"),
        icon: "image",
        action: async () => {
          await library.pickAndSetAlbumCover(album.id);
        },
      },
      {
        label: t("ctx_fetch_cover_online"),
        icon: "download",
        action: async () => {
          await library.fetchAlbumCoverOnline(album.id);
        },
      },
      {
        label: t("ctx_show_in_explorer"),
        icon: "folder",
        action: async () => {
          try {
            await invoke("show_album_in_explorer", { albumId: album.id });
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

<div class="view-container">
  <div class="sub-toolbar">
    <div class="left-actions">
      <button class="text-action" onclick={() => playAll(false)} disabled={!library.tracks.length}>
        <Icon name="play" size={18} />
        <span>{t("play_all")}</span>
      </button>
      <button class="text-action" onclick={() => playAll(true)} disabled={!library.tracks.length}>
        <Icon name="shuffle" size={18} />
        <span>{t("shuffle")}</span>
      </button>
      {#if missingCoversCount > 0 || library.coverSync.syncing}
        <button
          class="text-action subtle"
          onclick={() => library.syncMissingCovers()}
          disabled={library.coverSync.syncing}
        >
          <Icon name="image" size={17} />
          <span>
            {#if library.coverSync.syncing}
              {t("cover_sync_progress")}: {library.coverSync.processed} / {library.coverSync.total}
            {:else}
              {t("cover_sync_btn")}
            {/if}
          </span>
        </button>
      {/if}
    </div>

    <div class="right-actions">
      <label class="sort-label">
        <span>{t("sort_by")}</span>
        <select value={library.albumSortBy} onchange={onSortByChange}>
          <option value="title">{t("sort_alpha")}</option>
          <option value="artist">{t("sort_artist")}</option>
          <option value="year">{t("sort_year")}</option>
          <option value="date_added">{t("sort_added")}</option>
        </select>
      </label>

      <button class="sort-order" onclick={toggleSortOrder}>
        <span>{t("sort_order")}</span>
        <span class="accent-val">{library.albumSortAsc ? t("sort_asc") : t("sort_desc")}</span>
      </button>
    </div>
  </div>

  {#if library.hasSampleTrack}
    <div class="sample-banner">
      <div class="sample-banner-text">
        <Icon name="music" size={16} />
        <span>{t("sample_banner_text")}</span>
      </div>
      <div class="sample-banner-actions">
        {#if library.folders.length === 0}
          <button class="sample-btn-accent" onclick={() => library.pickAndAddFolder()}>
            <Icon name="folder-add" size={15} />
            <span>{t("add_folder")}</span>
          </button>
        {/if}
        <button class="sample-btn" onclick={() => library.hideSampleTrack()}>
          {t("sample_hide_btn")}
        </button>
      </div>
    </div>
  {/if}

  {#if library.loaded && library.albums.length === 0}
    <div class="empty-state">
      <div class="empty-icon"><Icon name="disc" size={56} /></div>
      <h2>{t("library_empty_title")}</h2>
      <p>{t("library_empty_desc")}</p>
      <button class="primary-btn" onclick={() => library.pickAndAddFolder()}>
        <Icon name="folder-add" size={18} />
        <span>{t("add_folder_title")}</span>
      </button>
    </div>
  {:else if library.albums.length > 0}
    <div class="albums-grid">
      {#each library.albums as album (album.id)}
        <div
          class="album-card"
          role="button"
          tabindex="0"
          onclick={() => ui.openAlbum(album.id)}
          oncontextmenu={(e) => openAlbumContextMenu(e, album)}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") ui.openAlbum(album.id);
          }}
        >
          <div class="cover-wrap">
            {#if coverUrl(album.cover_path)}
              <img src={coverUrl(album.cover_path)} alt={album.title} loading="lazy" />
            {:else}
              <div class="cover-placeholder">
                <Icon name="disc" size={52} />
              </div>
            {/if}
            <button
              class="hover-play"
              style="--btn-accent: {album.accent_color || 'var(--accent)'}"
              onclick={(e) => playAlbumQuick(e, album)}
              title={t("play_album")}
              aria-label={`${t("play")} ${album.title}`}
            >
              <Icon name="play" size={24} />
            </button>
          </div>
          <div class="meta">
            <div class="title" title={album.title}>{album.title}</div>
            <div class="subtitle" title={album.artist}>
              <button
                type="button"
                class="link-text"
                onclick={(e) => {
                  e.stopPropagation();
                  ui.openArtist(album.artist);
                }}
              >
                {album.artist}
              </button>{album.year ? ` • ${album.year}` : ""}
            </div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .view-container {
    height: 100%;
    overflow-y: auto;
    padding: 0 24px 32px;
  }

  .sub-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 0 18px;
    gap: 16px;
    flex-wrap: wrap;
  }

  .left-actions,
  .right-actions {
    display: flex;
    align-items: center;
    gap: 16px;
  }

  .text-action {
    gap: 6px;
    font-size: 13.5px;
    font-weight: 500;
    color: var(--accent);
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    transition: background 140ms var(--ease-md);
  }

  .text-action:hover:not(:disabled) {
    background: var(--accent-soft);
  }

  .text-action:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .text-action.subtle {
    color: var(--text-secondary);
  }

  .text-action.subtle:hover:not(:disabled) {
    color: var(--accent);
  }

  .sort-label,
  .sort-order {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--text-secondary);
  }

  .sort-label select {
    border: none;
    background: var(--bg-subtle);
    border-radius: var(--radius-sm);
    color: var(--accent);
    font-weight: 500;
    font-size: 13px;
    cursor: pointer;
    outline: none;
    padding: 4px 8px;
  }

  .sort-label select option {
    background: var(--surface-popover);
    color: var(--text-primary);
  }

  .accent-val {
    color: var(--accent);
    font-weight: 500;
  }

  .albums-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(176px, 1fr));
    gap: 20px;
  }

  .album-card {
    background: var(--bg-elevated);
    border-radius: var(--radius-sm);
    overflow: hidden;
    box-shadow: var(--shadow-1);
    cursor: pointer;
    transition: transform 180ms var(--ease-md), box-shadow 180ms var(--ease-md);
    text-align: left;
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
    display: block;
  }

  .cover-placeholder {
    width: 100%;
    height: 100%;
    background: #3d3d42;
    color: rgba(255, 255, 255, 0.85);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .hover-play {
    position: absolute;
    right: 10px;
    bottom: 10px;
    width: 42px;
    height: 42px;
    border-radius: 50%;
    background: var(--btn-accent);
    color: #ffffff;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.35);
    opacity: 0;
    transform: translateY(6px) scale(0.92);
    transition: opacity 160ms var(--ease-md), transform 160ms var(--ease-md);
  }

  .album-card:hover .hover-play,
  .hover-play:focus-visible {
    opacity: 1;
    transform: translateY(0) scale(1);
  }

  .meta {
    padding: 11px 12px 13px;
  }

  .title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--text-primary);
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

  .empty-state {
    height: 62vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 10px;
    color: var(--text-secondary);
  }

  .empty-icon {
    color: var(--text-muted);
    margin-bottom: 4px;
  }

  .empty-state h2 {
    margin: 0;
    font-size: 20px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .empty-state p {
    margin: 0 0 12px;
    max-width: 420px;
    color: var(--text-secondary);
  }

  .primary-btn {
    gap: 8px;
    padding: 10px 20px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--text-on-accent);
    font-weight: 500;
    box-shadow: var(--shadow-1);
    transition: filter 140ms var(--ease-md), transform 100ms var(--ease-md);
  }

  .primary-btn:hover {
    filter: brightness(1.06);
  }

  .sample-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    margin-bottom: 16px;
    border-radius: var(--radius-md);
    background: var(--bg-subtle);
    border: 1px solid var(--border);
  }

  .sample-banner-text {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--text-secondary);
  }

  .sample-banner-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .sample-btn,
  .sample-btn-accent {
    gap: 6px;
    height: 30px;
    padding: 0 12px;
    border-radius: var(--radius-pill);
    font-size: 12.5px;
    font-weight: 500;
  }

  .sample-btn {
    background: var(--bg-elevated);
    color: var(--text-primary);
    border: 1px solid var(--border-strong);
  }

  .sample-btn:hover {
    background: var(--bg-hover);
  }

  .sample-btn-accent {
    background: var(--accent);
    color: #fff;
  }

  .sample-btn-accent:hover {
    filter: brightness(1.06);
  }
</style>
