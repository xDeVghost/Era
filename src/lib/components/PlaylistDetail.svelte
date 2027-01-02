<script lang="ts">
  import { onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { coverUrl, formatBadgeSpec, formatDuration } from "../format";
  import { pluralTracksLoc, t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { player } from "../stores/player.svelte";
  import { ui, type ContextMenuItem } from "../stores/ui.svelte";
  import type { Playlist, Track } from "../types";
  import Icon from "./Icon.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";

  interface Props {
    playlistId: string;
    source?: "local" | "subsonic";
    meta?: Playlist;
  }
  let { playlistId, source = "local", meta }: Props = $props();

  let tracks = $state<Track[]>([]);
  let hoveredId = $state<string | null>(null);
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);
  let justDragged = false;
  let listEl = $state<HTMLDivElement | null>(null);
  let editingName = $state(false);
  let draftName = $state("");
  let confirmDeleteOpen = $state(false);
  let cleanupDrag: (() => void) | null = null;

  onDestroy(() => {
    cleanupDrag?.();
    cleanupDrag = null;
  });

  const playlist = $derived(
    source === "subsonic"
      ? (meta ?? null)
      : (library.playlists.find((p) => p.id === playlistId) ?? meta ?? null)
  );
  const totalDuration = $derived(tracks.reduce((a, t) => a + t.duration_ms, 0));
  const detailCovers = $derived.by(() => {
    if (playlist?.cover_paths?.length) return playlist.cover_paths;
    const seen = new Set<string>();
    const out: string[] = [];
    for (const tr of tracks) {
      if (tr.cover_path && !seen.has(tr.cover_path)) {
        seen.add(tr.cover_path);
        out.push(tr.cover_path);
        if (out.length === 4) break;
      }
    }
    return out;
  });

  function openCoverContextMenu(e: MouseEvent) {
    if (source !== "local" || !playlist) return;
    e.preventDefault();
    e.stopPropagation();
    const items: ContextMenuItem[] = [
      {
        label: t("ctx_load_cover"),
        icon: "image",
        action: () => library.pickAndSetPlaylistCover(playlist.id),
      },
    ];
    if (playlist.custom_cover_path) {
      items.push({
        label: t("ctx_clear_cover"),
        icon: "close",
        action: () => library.clearPlaylistCover(playlist.id),
      });
    }
    ui.openContextMenu(e.clientX, e.clientY, items);
  }

  $effect(() => {
    const id = playlistId;
    const src = source;
    let cancelled = false;
    const loader =
      src === "subsonic"
        ? invoke<Track[]>("subsonic_get_playlist_tracks", { playlistId: id })
        : library.getPlaylistTracks(id);
    loader
      .then((list) => {
        if (!cancelled) tracks = list;
      })
      .catch((e) => {
        if (!cancelled) ui.showToast(String(e));
      });
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    if (!confirmDeleteOpen) return;
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        confirmDeleteOpen = false;
      }
    };
    window.addEventListener("keydown", onEsc, true);
    return () => window.removeEventListener("keydown", onEsc, true);
  });

  async function removeTrack(trackId: string) {
    await library.removeFromPlaylist(playlistId, trackId);
    tracks = tracks.filter((t) => t.id !== trackId);
  }

  async function deletePlaylist() {
    confirmDeleteOpen = false;
    await library.deletePlaylist(playlistId);
    ui.backToLibrary();
    ui.showToast(t("pl_deleted"));
  }

  async function saveRename() {
    if (!draftName.trim()) return;
    await library.renamePlaylist(playlistId, draftName.trim());
    editingName = false;
  }

  function startDrag(e: PointerEvent, idx: number) {
    if (source !== "local" || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    dragFrom = idx;
    dragOver = idx;

    const onMove = (ev: PointerEvent) => {
      if (!listEl) return;
      const rows = listEl.querySelectorAll<HTMLElement>("[data-row-idx]");
      let target = dragOver ?? idx;
      for (const row of rows) {
        const rect = row.getBoundingClientRect();
        if (ev.clientY >= rect.top && ev.clientY <= rect.bottom) {
          target = Number(row.dataset.rowIdx);
          break;
        }
        if (ev.clientY < rect.top) {
          target = Number(row.dataset.rowIdx);
          break;
        }
        target = Number(row.dataset.rowIdx);
      }
      dragOver = target;
    };

    const removeListeners = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      cleanupDrag = null;
    };

    const onUp = async () => {
      removeListeners();
      const from = dragFrom;
      const to = dragOver;
      dragFrom = null;
      dragOver = null;
      justDragged = true;
      setTimeout(() => (justDragged = false), 80);
      if (from !== null && to !== null && from !== to) {
        const next = [...tracks];
        const [moved] = next.splice(from, 1);
        next.splice(to, 0, moved);
        tracks = next;
        await library.reorderPlaylist(
          playlistId,
          next.map((t) => t.id)
        );
      }
    };

    cleanupDrag?.();
    cleanupDrag = removeListeners;
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  }
</script>

<div class="pl-detail">
  <div class="header">
    <button class="icon-btn" onclick={() => ui.goBack()} title={t("back")}>
      <Icon name="back" size={22} />
    </button>

    <div
      class={["pl-cover", source === "local" && "editable"]}
      role="presentation"
      oncontextmenu={openCoverContextMenu}
    >
      <PlaylistCover
        customCover={playlist?.custom_cover_path}
        covers={detailCovers}
        alt={playlist?.name ?? ""}
        iconSize={26}
      />
    </div>

    <div class="title-block">
      {#if editingName}
        <form
          onsubmit={(e) => {
            e.preventDefault();
            saveRename();
          }}
          style="display:flex;gap:8px;align-items:center;"
        >
          <input class="rename-input" type="text" bind:value={draftName} />
          <button type="submit" class="btn-solid">{t("save")}</button>
        </form>
      {:else}
        <h1>{playlist?.name ?? ""}</h1>
      {/if}
      <div class="meta">{pluralTracksLoc(tracks.length)} • {formatDuration(totalDuration)}</div>
    </div>

    <div class="head-actions">
      <button
        class="btn-solid"
        disabled={!tracks.length}
        onclick={() => player.playTracks(tracks, 0)}
      >
        <Icon name="play" size={18} />
        <span>{t("pl_play")}</span>
      </button>
      {#if source === "local"}
        <button
          class="icon-btn"
          title={t("rename")}
          onclick={() => {
            draftName = playlist?.name ?? "";
            editingName = true;
          }}
        >
          <Icon name="edit" size={18} />
        </button>
        <button
          class="icon-btn"
          title={t("delete")}
          onclick={() => (confirmDeleteOpen = true)}
        >
          <Icon name="trash" size={19} />
        </button>
      {/if}
    </div>
  </div>

  {#if tracks.length === 0}
    <div class="empty">{t("pl_no_tracks")}</div>
  {:else}
    <div class="list" bind:this={listEl}>
      {#each tracks as track, idx (track.id)}
        <div
          data-row-idx={idx}
          class={[
            "row",
            source !== "local" && "no-drag",
            player.currentTrack?.id === track.id && "active",
            dragFrom === idx && "dragging",
            dragFrom !== null && dragOver === idx && dragFrom > idx && "drop-before",
            dragFrom !== null && dragOver === idx && dragFrom < idx && "drop-after",
          ]}
          onmouseenter={() => (hoveredId = track.id)}
          onmouseleave={() => (hoveredId = null)}
          role="button"
          tabindex="0"
          onclick={() => {
            if (!justDragged) player.playTracks(tracks, idx);
          }}
          oncontextmenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            ui.closeContextMenu();
          }}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") player.playTracks(tracks, idx);
          }}
        >
          {#if source === "local"}
            <div
              class="drag-col"
              role="presentation"
              title={t("drag_tip")}
              onpointerdown={(e) => startDrag(e, idx)}
              onclick={(e) => e.stopPropagation()}
            >
              <Icon name="drag" size={15} />
            </div>
          {/if}
          <div class="thumb">
            {#if track.cover_path}
              <img src={coverUrl(track.cover_path)} alt="" />
            {/if}
            {#if hoveredId === track.id}
              <div class="ov"><Icon name="play" size={16} /></div>
            {/if}
          </div>
          <div class="info">
            <div class="t">{track.title}</div>
            <div class="a">{track.artist}</div>
          </div>
          <span class="fmt">{formatBadgeSpec(track)}</span>
          <div class="dur">{formatDuration(track.duration_ms)}</div>
          {#if source === "local"}
            <button
              class="rm-btn"
              onclick={(e) => {
                e.stopPropagation();
                removeTrack(track.id);
              }}
              title={t("pl_remove_track")}
            >
              <Icon name="close" size={16} />
            </button>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

{#if confirmDeleteOpen}
  <div
    class="confirm-backdrop"
    role="presentation"
    onclick={() => (confirmDeleteOpen = false)}
  >
    <div
      class="confirm-modal"
      role="dialog"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => {
        if (e.key === "Escape") confirmDeleteOpen = false;
      }}
    >
      <h3>{t("pl_delete_confirm_title")}</h3>
      <p>
        «{playlist?.name ?? ""}» — {t("pl_delete_confirm_desc")}
      </p>
      <div class="confirm-actions">
        <button class="btn-soft" onclick={() => (confirmDeleteOpen = false)}>
          {t("cancel")}
        </button>
        <button class="btn-danger" onclick={deletePlaylist}>
          {t("delete")}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .pl-detail {
    height: 100%;
    overflow-y: auto;
    padding: 16px 24px 36px;
  }

  .header {
    display: flex;
    align-items: center;
    gap: 14px;
    padding-bottom: 18px;
    border-bottom: 1px solid var(--border);
    margin-bottom: 12px;
  }

  .pl-cover {
    width: 60px;
    height: 60px;
    flex-shrink: 0;
    border-radius: var(--radius-sm);
    overflow: hidden;
    box-shadow: var(--shadow-1);
    background: var(--bg-subtle);
  }

  .pl-cover.editable {
    cursor: context-menu;
  }

  .title-block {
    flex: 1;
    min-width: 0;
  }

  .title-block h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 600;
  }

  .meta {
    font-size: 12.5px;
    color: var(--text-secondary);
    margin-top: 2px;
  }

  .rename-input {
    height: 34px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-elevated);
    font-size: 15px;
  }

  .head-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .btn-solid {
    gap: 6px;
    height: 36px;
    padding: 0 16px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: #fff;
    font-weight: 500;
    font-size: 13.5px;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .row {
    display: grid;
    grid-template-columns: 24px 42px 1fr 96px 60px 32px;
    align-items: center;
    gap: 10px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    position: relative;
    user-select: none;
  }

  .row.no-drag {
    grid-template-columns: 42px 1fr 96px 60px;
  }

  .row:hover {
    background: var(--bg-hover);
  }

  .row.active {
    background: var(--accent-soft);
  }

  .row.dragging {
    opacity: 0.48;
    background: var(--bg-active);
  }

  .row.drop-before {
    box-shadow: inset 0 2px 0 var(--accent);
  }

  .row.drop-after {
    box-shadow: inset 0 -2px 0 var(--accent);
  }

  .drag-col {
    color: var(--text-muted);
    cursor: grab;
    touch-action: none;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px 0;
  }

  .drag-col:active {
    cursor: grabbing;
  }

  .thumb {
    width: 38px;
    height: 38px;
    border-radius: 4px;
    overflow: hidden;
    background: var(--bg-subtle);
    position: relative;
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .ov {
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

  .t {
    font-size: 13.5px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .a {
    font-size: 12px;
    color: var(--text-secondary);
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

  .rm-btn {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    color: var(--text-muted);
    opacity: 0;
  }

  .row:hover .rm-btn {
    opacity: 1;
  }

  .rm-btn:hover {
    background: var(--bg-active);
    color: var(--text-primary);
  }

  .empty {
    padding: 60px 0;
    text-align: center;
    color: var(--text-muted);
  }

  .confirm-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.46);
    backdrop-filter: blur(4px);
    z-index: 85;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .confirm-modal {
    width: 390px;
    max-width: 100%;
    padding: 20px 22px 18px;
    background: var(--surface-popover);
    color: var(--text-primary);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-3);
  }

  .confirm-modal h3 {
    margin: 0 0 8px;
    font-size: 17px;
    font-weight: 600;
  }

  .confirm-modal p {
    margin: 0 0 18px;
    font-size: 13.5px;
    color: var(--text-secondary);
    line-height: 1.45;
  }

  .confirm-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }

  .btn-soft {
    height: 34px;
    padding: 0 14px;
    border-radius: var(--radius-pill);
    background: var(--bg-subtle);
    color: var(--text-primary);
    font-size: 13px;
  }

  .btn-danger {
    height: 34px;
    padding: 0 16px;
    border-radius: var(--radius-pill);
    background: #e53935;
    color: #fff;
    font-size: 13px;
    font-weight: 500;
  }
</style>
