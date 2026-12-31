<script lang="ts">
  import { pluralTracksLoc, t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { ui } from "../stores/ui.svelte";
  import type { Track } from "../types";
  import Icon from "./Icon.svelte";

  interface Props {
    tracks: Track[];
  }
  let { tracks }: Props = $props();

  let newName = $state("");

  async function addTo(playlistId: string, playlistName: string) {
    await library.addToPlaylist(
      playlistId,
      tracks.map((t) => t.id)
    );
    ui.showToast(`${t("added_to_pl_toast")} «${playlistName}»`);
    ui.addToPlaylistTracks = null;
  }

  async function createAndAdd(e: Event) {
    e.preventDefault();
    if (!newName.trim()) return;
    const pl = await library.createPlaylist(newName.trim());
    await addTo(pl.id, pl.name);
  }
</script>

<div class="backdrop" role="presentation" onclick={() => (ui.addToPlaylistTracks = null)}>
  <div class="dialog" role="dialog" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
    <div class="head">
      <h3>{t("pl_add_modal")} ({pluralTracksLoc(tracks.length)})</h3>
      <button class="icon-btn" onclick={() => (ui.addToPlaylistTracks = null)}>
        <Icon name="close" size={18} />
      </button>
    </div>

    <form class="create" onsubmit={createAndAdd}>
      <input type="text" placeholder={t("pl_create_new")} bind:value={newName} />
      <button type="submit" disabled={!newName.trim()}>{t("create")}</button>
    </form>

    <div class="list">
      {#each library.playlists as pl (pl.id)}
        <button class="item" onclick={() => addTo(pl.id, pl.name)}>
          <Icon name="queue" size={18} />
          <span class="name">{pl.name}</span>
          <span class="cnt">{pl.track_count}</span>
        </button>
      {:else}
        <div class="empty">{t("pl_empty_title")}</div>
      {/each}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.48);
    z-index: 85;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .dialog {
    width: 380px;
    background: var(--surface-popover);
    color: var(--text-primary);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-3);
    overflow: hidden;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 14px 10px 18px;
    border-bottom: 1px solid var(--border);
  }

  .head h3 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }

  .create {
    display: flex;
    gap: 8px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border);
  }

  .create input {
    flex: 1;
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-subtle);
    font-size: 13px;
  }

  .create button {
    padding: 0 12px;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: #fff;
    font-size: 12.5px;
    font-weight: 500;
  }

  .create button:disabled {
    opacity: 0.4;
  }

  .list {
    max-height: 260px;
    overflow-y: auto;
    padding: 6px;
  }

  .item {
    width: 100%;
    justify-content: flex-start;
    gap: 10px;
    padding: 9px 12px;
    border-radius: var(--radius-sm);
    font-size: 13.5px;
  }

  .item:hover {
    background: var(--bg-hover);
  }

  .name {
    flex: 1;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cnt {
    font-size: 12px;
    color: var(--text-muted);
  }

  .empty {
    padding: 20px;
    text-align: center;
    color: var(--text-muted);
    font-size: 13px;
  }
</style>
