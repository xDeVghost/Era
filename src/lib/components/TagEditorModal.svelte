<script lang="ts">
  import { t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { ui } from "../stores/ui.svelte";
  import type { Track } from "../types";
  import Icon from "./Icon.svelte";

  interface Props {
    track: Track;
  }
  let { track }: Props = $props();

  let title = $state("");
  let artist = $state("");
  let album = $state("");
  let albumArtist = $state("");
  let genre = $state("");
  let year = $state("");
  let trackNumber = $state("");
  let discNumber = $state("");
  let saving = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    title = track.title;
    artist = track.artist;
    album = track.album;
    albumArtist = track.album_artist;
    genre = track.genre;
    year = track.year ? String(track.year) : "";
    trackNumber = track.track_number ? String(track.track_number) : "";
    discNumber = track.disc_number ? String(track.disc_number) : "";
  });

  function parsePositiveInt(raw: string): number | null {
    const s = String(raw ?? "").trim();
    if (!s) return null;
    const n = Number(s);
    if (!Number.isFinite(n) || n <= 0) return null;
    return Math.floor(n);
  }

  async function save(e: Event) {
    e.preventDefault();
    saving = true;
    error = null;
    try {
      await library.saveTags({
        track_id: track.id,
        title: title.trim(),
        artist: artist.trim(),
        album: album.trim(),
        album_artist: albumArtist.trim(),
        genre: genre.trim(),
        year: parsePositiveInt(year),
        track_number: parsePositiveInt(trackNumber),
        disc_number: parsePositiveInt(discNumber),
      });
      ui.showToast(t("tags_saved"));
      ui.tagEditorTrack = null;
    } catch (err) {
      error = String(err);
    } finally {
      saving = false;
    }
  }
</script>

<div class="backdrop" role="presentation" onclick={() => (ui.tagEditorTrack = null)}>
  <div class="dialog" role="dialog" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
    <form onsubmit={save}>
    <div class="d-head">
      <h3>{t("tag_editor")}</h3>
      <button type="button" class="icon-btn" onclick={() => (ui.tagEditorTrack = null)}>
        <Icon name="close" size={18} />
      </button>
    </div>

    <div class="d-body">
      <div class="path-note">{track.path}</div>
      <label><span>{t("tag_title")}</span><input type="text" bind:value={title} /></label>
      <label><span>{t("tag_artist")}</span><input type="text" bind:value={artist} /></label>
      <label><span>{t("tag_album")}</span><input type="text" bind:value={album} /></label>
      <label><span>{t("tag_album_artist")}</span><input type="text" bind:value={albumArtist} /></label>
      <div class="grid-3">
        <label><span>{t("tag_genre")}</span><input type="text" bind:value={genre} /></label>
        <label><span>{t("tag_year")}</span><input type="number" min="1" step="1" bind:value={year} /></label>
        <label><span>{t("tag_num")}</span><input type="number" min="1" step="1" bind:value={trackNumber} /></label>
      </div>
      {#if error}
        <div class="err">{error}</div>
      {/if}
    </div>

    <div class="d-foot">
      <button type="button" class="btn-ghost" onclick={() => (ui.tagEditorTrack = null)}>{t("cancel")}</button>
      <button type="submit" class="btn-accent" disabled={saving}>
        {saving ? t("saving") : t("save")}
      </button>
    </div>
    </form>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    z-index: 85;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .dialog {
    width: 460px;
    max-width: 100%;
    background: var(--surface-popover);
    color: var(--text-primary);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-3);
    overflow: hidden;
  }

  .d-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 16px 12px 20px;
    border-bottom: 1px solid var(--border);
  }

  .d-head h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }

  .d-body {
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .path-note {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    word-break: break-all;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  input {
    height: 34px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-subtle);
    font-size: 13.5px;
    color: var(--text-primary);
  }

  .grid-3 {
    display: grid;
    grid-template-columns: 1.5fr 1fr 0.9fr;
    gap: 10px;
  }

  .err {
    font-size: 12px;
    color: #e53935;
  }

  .d-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 20px 16px;
    border-top: 1px solid var(--border);
  }

  .btn-ghost {
    height: 34px;
    padding: 0 14px;
    border-radius: var(--radius-pill);
    color: var(--text-secondary);
  }

  .btn-accent {
    height: 34px;
    padding: 0 18px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: #fff;
    font-weight: 500;
  }
</style>
