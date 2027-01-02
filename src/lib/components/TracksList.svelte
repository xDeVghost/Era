<script lang="ts">
  import { coverUrl, formatBadgeSpec, formatDuration, makeAlbumId } from "../format";
  import { t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { player } from "../stores/player.svelte";
  import { ui } from "../stores/ui.svelte";
  import type { Track } from "../types";
  import Icon from "./Icon.svelte";

  const displayed = $derived(library.searchResults ?? library.tracks);
  let hoveredId = $state<string | null>(null);

  async function onSortByChange(e: Event) {
    const next = (e.target as HTMLSelectElement).value as typeof library.trackSortBy;
    library.trackSortBy = next;
    await ui.updateSettings({ track_sort_by: next });
    await library.refreshTracks();
  }

  async function toggleSortOrder() {
    const next = !library.trackSortAsc;
    library.trackSortAsc = next;
    await ui.updateSettings({ track_sort_asc: next });
    await library.refreshTracks();
  }

  async function playFrom(idx: number) {
    const t = displayed[idx];
    if (t && player.currentTrack?.id === t.id) {
      await player.togglePlayPause();
    } else {
      await player.playTracks(displayed, idx);
    }
  }
</script>

<div class="tracks-page">
  <div class="sub-toolbar">
    <div class="left-actions">
      <button
        class="text-action"
        onclick={() => player.playTracks(displayed, 0)}
        disabled={!displayed.length}
      >
        <Icon name="play" size={18} />
        <span>{t("play_all")} ({displayed.length})</span>
      </button>
      {#if library.searchResults !== null}
        <span class="search-tag">{t("search_results")}: «{library.searchQuery}»</span>
      {:else if library.hasSampleTrack}
        <button class="sample-hide-chip" onclick={() => library.hideSampleTrack()}>
          <Icon name="close" size={14} />
          <span>{t("sample_hide_btn")}</span>
        </button>
      {/if}
    </div>

    <div class="right-actions">
      <label class="sort-label">
        <span>{t("sort_by")}</span>
        <select value={library.trackSortBy} onchange={onSortByChange}>
          <option value="title">{t("sort_title")}</option>
          <option value="artist">{t("sort_artist")}</option>
          <option value="album">{t("sort_album")}</option>
          <option value="year">{t("sort_year")}</option>
          <option value="duration">{t("sort_duration")}</option>
          <option value="date_added">{t("sort_added")}</option>
        </select>
      </label>
      <button class="sort-order" onclick={toggleSortOrder}>
        <span class="accent-val">{library.trackSortAsc ? t("sort_asc") : t("sort_desc")}</span>
      </button>
    </div>
  </div>

  {#if (library.loaded || library.searchResults !== null) && displayed.length === 0}
    <div class="empty">
      <Icon name="music" size={44} />
      <p>{library.searchResults !== null ? t("nothing_found") : t("no_tracks")}</p>
    </div>
  {:else if displayed.length > 0}
    <div class="list-head">
      <div></div>
      <div>{t("col_track")}</div>
      <div>{t("col_album")}</div>
      <div>{t("col_format")}</div>
      <div style="text-align:right;padding-right:8px;">{t("col_time")}</div>
      <div></div>
    </div>

    <div class="list-body">
      {#each displayed as track, idx (track.id)}
        <div
          class={["row", player.currentTrack?.id === track.id && "active"]}
          role="button"
          tabindex="0"
          onmouseenter={() => (hoveredId = track.id)}
          onmouseleave={() => (hoveredId = null)}
          onclick={() => playFrom(idx)}
          oncontextmenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            ui.closeContextMenu();
          }}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") playFrom(idx);
          }}
        >
          <div class="thumb">
            {#if coverUrl(track.cover_path)}
              <img src={coverUrl(track.cover_path)} alt="" loading="lazy" />
            {:else}
              <div class="thumb-empty"><Icon name="music" size={16} /></div>
            {/if}
            {#if hoveredId === track.id || player.currentTrack?.id === track.id}
              <div class="thumb-overlay">
                {#if hoveredId === track.id}
                  <Icon name={player.currentTrack?.id === track.id && player.isPlaying ? "pause" : "play"} size={18} />
                {:else}
                  <span class={["eq-bars", !player.isPlaying && "paused"]}>
                    <span></span><span></span><span></span>
                  </span>
                {/if}
              </div>
            {/if}
          </div>

          <div class="info">
            <div class="title">{track.title}</div>
            <div class="artist">
              <button
                type="button"
                class="link-text"
                onclick={(e) => {
                  e.stopPropagation();
                  ui.openArtist(track.artist);
                }}
              >
                {track.artist}
              </button>
            </div>
          </div>

          <div class="album-col">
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

          <div><span class="fmt">{formatBadgeSpec(track)}</span></div>

          <div class="dur">{formatDuration(track.duration_ms)}</div>

          <div class="row-actions">
            <button
              class="mini-btn"
              onclick={(e) => {
                e.stopPropagation();
                player.addToQueue([track]);
                ui.showToast(`«${track.title}» — ${t("added_track_to_queue")}`);
              }}
              title={t("add_to_queue")}
            >
              <Icon name="plus" size={16} />
            </button>
            <button
              class="mini-btn"
              onclick={(e) => {
                e.stopPropagation();
                ui.addToPlaylistTracks = [track];
              }}
              title={t("add_to_playlist")}
            >
              <Icon name="playlist-add" size={16} />
            </button>
            <button
              class="mini-btn"
              onclick={(e) => {
                e.stopPropagation();
                ui.tagEditorTrack = track;
              }}
              title={t("edit_tags")}
            >
              <Icon name="edit" size={15} />
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .tracks-page {
    height: 100%;
    overflow-y: auto;
    padding: 0 24px 32px;
  }

  .sub-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 0 12px;
    gap: 12px;
    flex-wrap: wrap;
  }

  .left-actions,
  .right-actions {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .text-action {
    gap: 6px;
    font-size: 13.5px;
    font-weight: 500;
    color: var(--accent);
    padding: 6px 8px;
    border-radius: var(--radius-sm);
  }

  .text-action:hover:not(:disabled) {
    background: var(--accent-soft);
  }

  .search-tag {
    font-size: 12.5px;
    color: var(--text-secondary);
    background: var(--bg-subtle);
    padding: 4px 10px;
    border-radius: var(--radius-pill);
  }

  .sort-label {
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
    font-size: 13px;
    color: var(--accent);
    font-weight: 500;
  }

  .list-head,
  .row {
    display: grid;
    grid-template-columns: 48px minmax(180px, 1.4fr) minmax(140px, 1fr) 104px 66px 96px;
    align-items: center;
    gap: 10px;
    padding: 6px 12px;
  }

  .list-head {
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
    border-bottom: 1px solid var(--border);
    padding-bottom: 8px;
    margin-bottom: 4px;
  }

  .row {
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition: background 120ms var(--ease-md);
  }

  .row:hover {
    background: var(--bg-hover);
  }

  .row.active {
    background: var(--accent-soft);
  }

  .thumb {
    width: 40px;
    height: 40px;
    border-radius: 4px;
    overflow: hidden;
    position: relative;
    background: var(--bg-subtle);
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .thumb-empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .thumb-overlay {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    color: #fff;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .info {
    min-width: 0;
  }

  .title {
    font-size: 13.5px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .row.active .title {
    color: var(--accent);
    font-weight: 600;
  }

  .artist,
  .album-col {
    font-size: 12.5px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fmt {
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 4px;
    background: var(--bg-subtle);
    color: var(--text-secondary);
  }

  .dur {
    font-size: 12.5px;
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
    text-align: right;
    padding-right: 8px;
  }

  .row-actions {
    display: flex;
    justify-content: flex-end;
    gap: 2px;
    opacity: 0;
    transition: opacity 120ms var(--ease-md);
  }

  .row:hover .row-actions {
    opacity: 1;
  }

  .mini-btn {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    color: var(--text-secondary);
  }

  .mini-btn:hover {
    background: var(--bg-active);
    color: var(--text-primary);
  }

  .empty {
    height: 50vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--text-muted);
  }

  .sample-hide-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 28px;
    padding: 0 11px;
    border-radius: var(--radius-pill);
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 500;
  }

  .sample-hide-chip:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
</style>
