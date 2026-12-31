<script lang="ts">
  import { onDestroy } from "svelte";
  import { coverUrl, formatDuration } from "../format";
  import { pluralTracksLoc, t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { player } from "../stores/player.svelte";
  import { ui } from "../stores/ui.svelte";
  import Icon from "./Icon.svelte";

  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);
  let justDragged = false;
  let qListEl = $state<HTMLDivElement | null>(null);
  let saving = $state(false);
  let plName = $state("");
  let cleanupDrag: (() => void) | null = null;

  onDestroy(() => {
    cleanupDrag?.();
    cleanupDrag = null;
  });

  async function saveQueueAsPlaylist() {
    if (!player.snapshot.queue.length || !plName.trim()) return;
    const localIds = player.snapshot.queue
      .filter((tr) => tr.provider_id !== "subsonic")
      .map((tr) => tr.id);
    if (!localIds.length) {
      ui.showToast(t("no_local_tracks_for_pl"));
      return;
    }
    try {
      const pl = await library.createPlaylist(plName.trim());
      await library.addToPlaylist(pl.id, localIds);
      plName = "";
      saving = false;
      ui.showToast(`${t("pl_saved_toast")}: «${pl.name}»`);
    } catch (e) {
      ui.showToast(String(e));
    }
  }

  function startDrag(e: PointerEvent, idx: number) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    dragFrom = idx;
    dragOver = idx;

    const onMove = (ev: PointerEvent) => {
      if (!qListEl) return;
      const rows = qListEl.querySelectorAll<HTMLElement>("[data-q-idx]");
      let target = dragOver ?? idx;
      for (const row of rows) {
        const rect = row.getBoundingClientRect();
        if (ev.clientY <= rect.bottom) {
          target = Number(row.dataset.qIdx);
          break;
        }
        target = Number(row.dataset.qIdx);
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
        await player.reorderQueue(from, to);
      }
    };

    cleanupDrag?.();
    cleanupDrag = removeListeners;
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  }
</script>

<aside class={["queue-drawer", ui.nowPlayingOpen && "dark-overlay", ui.isFullscreen && "fs"]}>
  <div class="q-header">
    <div>
      <h3>{t("queue_title")}</h3>
      <div class="q-sub">{pluralTracksLoc(player.snapshot.queue.length)}</div>
    </div>
    <div class="q-head-actions">
      <button
        class="icon-btn"
        onclick={() => (saving = !saving)}
        disabled={!player.snapshot.queue.length}
        title={t("queue_save_pl")}
      >
        <Icon name="save" size={18} />
      </button>
      <button
        class="icon-btn"
        onclick={() => player.clearQueue()}
        disabled={!player.snapshot.queue.length}
        title={t("queue_clear")}
      >
        <Icon name="trash" size={18} />
      </button>
      <button class="icon-btn" onclick={() => (ui.queueOpen = false)} title={t("close")}>
        <Icon name="close" size={18} />
      </button>
    </div>
  </div>

  {#if saving}
    <form
      class="save-bar"
      onsubmit={(e) => {
        e.preventDefault();
        saveQueueAsPlaylist();
      }}
    >
      <input type="text" placeholder={t("queue_pl_placeholder")} bind:value={plName} />
      <button type="submit">OK</button>
    </form>
  {/if}

  <div class="automix-bar">
    <div class="am-left">
      <Icon name="shuffle" size={16} />
      <span>{t("automix")}</span>
    </div>
    <button
      class="md-switch"
      data-checked={player.snapshot.automix}
      onclick={() => player.setAutomix(!player.snapshot.automix)}
      aria-label={t("automix")}
    ></button>
  </div>

  <div class="q-list" bind:this={qListEl}>
    {#if player.snapshot.queue.length === 0}
      <div class="q-empty">
        <Icon name="queue" size={40} />
        <p>{t("queue_empty")}</p>
      </div>
    {:else}
      {#each player.snapshot.queue as track, idx (`${track.id}-${idx}`)}
        <div
          data-q-idx={idx}
          class={[
            "q-row",
            idx === player.snapshot.queue_index && "active",
            dragFrom === idx && "dragging",
            dragFrom !== null && dragOver === idx && dragFrom > idx && "drop-before",
            dragFrom !== null && dragOver === idx && dragFrom < idx && "drop-after",
          ]}
          role="button"
          tabindex="0"
          onclick={() => {
            if (!justDragged) player.jumpToQueueIndex(idx);
          }}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") player.jumpToQueueIndex(idx);
          }}
        >
          <div
            class="drag-handle"
            role="presentation"
            title={t("drag_tip")}
            onpointerdown={(e) => startDrag(e, idx)}
            onclick={(e) => e.stopPropagation()}
          >
            <Icon name="drag" size={14} />
          </div>
          <div class="q-thumb">
            {#if coverUrl(track.cover_path)}
              <img src={coverUrl(track.cover_path)} alt="" loading="lazy" />
            {:else}
              <div class="q-thumb-empty"><Icon name="music" size={15} /></div>
            {/if}
            {#if idx === player.snapshot.queue_index}
              <div class="q-active-ind">
                <span class={["eq-bars", !player.isPlaying && "paused"]}>
                  <span></span><span></span><span></span>
                </span>
              </div>
            {/if}
          </div>

          <div class="q-meta">
            <div class="q-title">{track.title}</div>
            <div class="q-artist">
              {#if track.provider_id !== "subsonic"}
                <button
                  type="button"
                  class="link-text"
                  onclick={(e) => {
                    e.stopPropagation();
                    ui.queueOpen = false;
                    ui.openArtist(track.artist);
                  }}
                >
                  {track.artist}
                </button>
              {:else}
                {track.artist}
              {/if}
            </div>
          </div>

          <div class="q-dur">{formatDuration(track.duration_ms)}</div>

          <button
            class="q-rm"
            onclick={(e) => {
              e.stopPropagation();
              player.removeFromQueue(idx);
            }}
            title={t("remove_from_queue")}
          >
            <Icon name="close" size={15} />
          </button>
        </div>
      {/each}
    {/if}
  </div>
</aside>

<style>
  .queue-drawer {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: var(--miniplayer-h);
    width: 380px;
    background: var(--surface-popover);
    color: var(--text-primary);
    border-left: 1px solid var(--border);
    box-shadow: var(--shadow-3);
    display: flex;
    flex-direction: column;
    z-index: 50;
    animation: slideLeft 200ms var(--ease-md);
  }

  .queue-drawer.fs {
    top: 0;
  }

  .queue-drawer.dark-overlay {
    top: 0;
    bottom: 0;
    background: rgba(18, 20, 26, 0.86);
    backdrop-filter: blur(22px);
    color: #f3f4f6;
    border-left-color: rgba(255, 255, 255, 0.12);
    --text-primary: #f3f4f6;
    --text-secondary: #a9b0bc;
    --text-muted: #767d8a;
    --bg-hover: rgba(255, 255, 255, 0.08);
    --bg-subtle: rgba(255, 255, 255, 0.08);
    --border: rgba(255, 255, 255, 0.11);
  }

  @keyframes slideLeft {
    from {
      transform: translateX(32px);
      opacity: 0;
    }
    to {
      transform: translateX(0);
      opacity: 1;
    }
  }

  .q-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 14px 12px 18px;
    border-bottom: 1px solid var(--border);
  }

  .q-header h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }

  .q-sub {
    font-size: 12px;
    color: var(--text-secondary);
  }

  .q-head-actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .save-bar {
    display: flex;
    gap: 6px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
  }

  .save-bar input {
    flex: 1;
    height: 32px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-subtle);
    font-size: 13px;
  }

  .save-bar button {
    padding: 0 14px;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: #fff;
    font-weight: 600;
    font-size: 12.5px;
  }

  .automix-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 18px;
    border-bottom: 1px solid var(--border);
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .am-left {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .q-list {
    flex: 1;
    overflow-y: auto;
    padding: 6px 8px 16px;
  }

  .q-row {
    display: grid;
    grid-template-columns: 16px 40px 1fr 44px 28px;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition: background 110ms var(--ease-md);
  }

  .q-row:hover {
    background: var(--bg-hover);
  }

  .q-row.active {
    background: var(--accent-soft);
  }

  .q-row.dragging {
    opacity: 0.48;
  }

  .q-row.drop-before {
    box-shadow: inset 0 2px 0 var(--accent);
  }

  .q-row.drop-after {
    box-shadow: inset 0 -2px 0 var(--accent);
  }

  .drag-handle {
    color: var(--text-muted);
    cursor: grab;
    touch-action: none;
    opacity: 0;
    transition: opacity 110ms;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px 0;
  }

  .drag-handle:active {
    cursor: grabbing;
  }

  .q-row:hover .drag-handle {
    opacity: 1;
  }

  .q-thumb {
    width: 38px;
    height: 38px;
    border-radius: 4px;
    overflow: hidden;
    position: relative;
    background: var(--bg-subtle);
  }

  .q-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .q-thumb-empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
  }

  .q-active-ind {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.52);
    color: #fff;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .q-meta {
    min-width: 0;
  }

  .q-title {
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .q-row.active .q-title {
    color: var(--accent);
    font-weight: 600;
  }

  .q-artist {
    font-size: 11.5px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .q-dur {
    font-size: 11.5px;
    color: var(--text-secondary);
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .q-rm {
    width: 26px;
    height: 26px;
    border-radius: 50%;
    color: var(--text-muted);
    opacity: 0;
    transition: opacity 110ms;
  }

  .q-row:hover .q-rm {
    opacity: 1;
  }

  .q-rm:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .q-empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--text-muted);
  }
</style>
