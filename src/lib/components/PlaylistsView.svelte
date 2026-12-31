<script lang="ts">
  import { coverUrl } from "../format";
  import { pluralTracksLoc, t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { ui } from "../stores/ui.svelte";
  import Icon from "./Icon.svelte";

  let newName = $state("");
  let creating = $state(false);

  async function create() {
    if (!newName.trim()) return;
    await library.createPlaylist(newName.trim());
    newName = "";
    creating = false;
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

  {#if library.playlists.length === 0}
    <div class="empty">
      <Icon name="queue" size={50} />
      <h3>{t("pl_empty_title")}</h3>
      <p>{t("pl_empty_desc")}</p>
    </div>
  {:else}
    <div class="grid">
      {#each library.playlists as pl (pl.id)}
        <div
          class="card"
          role="button"
          tabindex="0"
          onclick={() => ui.openPlaylist(pl.id)}
          onkeydown={(e) => {
            if (e.key === "Enter" || e.key === " ") ui.openPlaylist(pl.id);
          }}
        >
          <div class="mosaic">
            {#if pl.cover_paths.length === 0}
              <div class="mosaic-empty"><Icon name="queue" size={44} /></div>
            {:else if pl.cover_paths.length < 4}
              <img src={coverUrl(pl.cover_paths[0])} alt={pl.name} />
            {:else}
              <div class="mosaic-grid">
                {#each pl.cover_paths.slice(0, 4) as cp}
                  <img src={coverUrl(cp)} alt="" />
                {/each}
              </div>
            {/if}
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

  .mosaic > img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .mosaic-grid {
    width: 100%;
    height: 100%;
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr 1fr;
  }

  .mosaic-grid img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .mosaic-empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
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
</style>
