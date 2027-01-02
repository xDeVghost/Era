<script lang="ts">
  import { pluralTracksLoc, t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { player } from "../stores/player.svelte";
  import { ui, type ContextMenuItem } from "../stores/ui.svelte";
  import type { Playlist } from "../types";
  import Icon from "./Icon.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";

  let newName = $state("");
  let creating = $state(false);
  let confirmDeletePl = $state<Playlist | null>(null);

  $effect(() => {
    if (!confirmDeletePl) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        confirmDeletePl = null;
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  async function create() {
    if (!newName.trim()) return;
    await library.createPlaylist(newName.trim());
    newName = "";
    creating = false;
  }

  async function confirmDelete() {
    if (!confirmDeletePl) return;
    const id = confirmDeletePl.id;
    confirmDeletePl = null;
    await library.deletePlaylist(id);
  }

  function openPlaylistContextMenu(e: MouseEvent, pl: Playlist) {
    e.preventDefault();
    e.stopPropagation();
    const items: ContextMenuItem[] = [
      {
        label: t("pl_play"),
        icon: "play",
        action: async () => {
          const list = await library.getPlaylistTracks(pl.id);
          if (!list.length) {
            ui.showToast(t("pl_no_tracks"));
            return;
          }
          await player.playTracks(list, 0);
        },
      },
      {
        label: t("add_to_queue"),
        icon: "plus",
        action: async () => {
          const list = await library.getPlaylistTracks(pl.id);
          if (!list.length) {
            ui.showToast(t("pl_no_tracks"));
            return;
          }
          await player.addToQueue(list);
          ui.showToast(t("added_to_queue"));
        },
      },
      { kind: "separator" },
      {
        label: t("ctx_load_cover"),
        icon: "image",
        action: () => library.pickAndSetPlaylistCover(pl.id),
      },
    ];
    if (pl.custom_cover_path) {
      items.push({
        label: t("ctx_clear_cover"),
        icon: "close",
        action: () => library.clearPlaylistCover(pl.id),
      });
    }
    items.push(
      { kind: "separator" },
      {
        label: t("delete"),
        icon: "trash",
        danger: true,
        action: () => {
          confirmDeletePl = pl;
        },
      }
    );
    ui.openContextMenu(e.clientX, e.clientY, items);
  }
</script>

<div class="playlists-page">
  <div class="toolbar">
    <h2>{t("tab_playlists")}</h2>
    {#if creating}
      <form
        class="create-form"
        onsubmit={(e) => {
          e.preventDefault();
          create();
        }}
      >
        <input
          type="text"
          bind:value={newName}
          placeholder={t("pl_placeholder")}
        />
        <button type="submit" class="btn-solid">{t("create")}</button>
        <button type="button" class="btn-ghost" onclick={() => (creating = false)}>{t("cancel")}</button>
      </form>
    {:else}
      <button class="btn-solid" onclick={() => (creating = true)}>
        <Icon name="plus" size={18} />
        <span>{t("new_playlist")}</span>
      </button>
    {/if}
  </div>

  {#if library.loaded && library.playlists.length === 0}
    <div class="empty">
      <Icon name="queue" size={50} />
      <h3>{t("pl_empty_title")}</h3>
      <p>{t("pl_empty_desc")}</p>
    </div>
  {:else if library.playlists.length > 0}
    <div class="grid">
      {#each library.playlists as pl (pl.id)}
        <div
          class="card"
          role="button"
          tabindex="0"
          onclick={() => ui.openPlaylist(pl.id)}
          oncontextmenu={(e) => openPlaylistContextMenu(e, pl)}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") ui.openPlaylist(pl.id);
          }}
        >
          <div class="mosaic">
            <PlaylistCover
              customCover={pl.custom_cover_path}
              covers={pl.cover_paths}
              alt={pl.name}
            />
          </div>
          <div class="meta">
            <div class="name">{pl.name}</div>
            <div class="count">{pluralTracksLoc(pl.track_count)}</div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

{#if confirmDeletePl}
  <div
    class="confirm-backdrop"
    role="presentation"
    onclick={() => (confirmDeletePl = null)}
  >
    <div
      class="confirm-modal"
      role="dialog"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => {
        if (e.key === "Escape") confirmDeletePl = null;
      }}
    >
      <h3>{t("pl_delete_confirm_title")}</h3>
      <p>«{confirmDeletePl.name}» — {t("pl_delete_confirm_desc")}</p>
      <div class="confirm-actions">
        <button class="btn-soft" onclick={() => (confirmDeletePl = null)}>
          {t("cancel")}
        </button>
        <button class="btn-danger" onclick={confirmDelete}>
          {t("delete")}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .playlists-page {
    height: 100%;
    overflow-y: auto;
    padding: 0 24px 32px;
  }

  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 16px 0 20px;
  }

  .toolbar h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .create-form {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .create-form input {
    height: 34px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-elevated);
    font-size: 13.5px;
  }

  .btn-solid {
    gap: 6px;
    height: 34px;
    padding: 0 14px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: #fff;
    font-size: 13px;
    font-weight: 500;
  }

  .btn-ghost {
    height: 34px;
    padding: 0 12px;
    border-radius: var(--radius-pill);
    color: var(--text-secondary);
    font-size: 13px;
  }

  .btn-ghost:hover {
    background: var(--bg-hover);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(176px, 1fr));
    gap: 20px;
  }

  .card {
    background: var(--bg-elevated);
    border-radius: var(--radius-sm);
    overflow: hidden;
    box-shadow: var(--shadow-1);
    cursor: pointer;
    transition: transform 160ms var(--ease-md), box-shadow 160ms var(--ease-md);
  }

  .card:hover {
    transform: translateY(-2px);
    box-shadow: var(--shadow-2);
  }

  .mosaic {
    width: 100%;
    aspect-ratio: 1 / 1;
    background: var(--bg-subtle);
    overflow: hidden;
  }

  .meta {
    padding: 11px 12px 13px;
  }

  .name {
    font-size: 13.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .count {
    font-size: 12px;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .empty {
    height: 54vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
    color: var(--text-muted);
  }

  .empty h3 {
    margin: 6px 0 0;
    color: var(--text-primary);
    font-weight: 500;
  }

  .empty p {
    margin: 0;
    font-size: 13.5px;
    color: var(--text-secondary);
  }

  .confirm-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.48);
    backdrop-filter: blur(4px);
    z-index: 90;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .confirm-modal {
    width: 390px;
    max-width: 100%;
    padding: 22px 24px 18px;
    border-radius: var(--radius-lg);
    background: var(--surface-popover);
    color: var(--text-primary);
    box-shadow: var(--shadow-3);
  }

  .confirm-modal h3 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }

  .confirm-modal p {
    margin: 10px 0 18px;
    font-size: 13.5px;
    line-height: 1.45;
    color: var(--text-secondary);
  }

  .confirm-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .btn-soft {
    height: 34px;
    padding: 0 16px;
    border-radius: var(--radius-pill);
    background: var(--bg-subtle);
    color: var(--text-primary);
    font-size: 13px;
  }

  .btn-soft:hover {
    background: var(--bg-hover);
  }

  .btn-danger {
    height: 34px;
    padding: 0 16px;
    border-radius: var(--radius-pill);
    background: #d93025;
    color: #fff;
    font-size: 13px;
    font-weight: 500;
  }

  .btn-danger:hover {
    filter: brightness(1.06);
  }
</style>
