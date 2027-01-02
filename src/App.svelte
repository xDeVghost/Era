<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import AddToPlaylistModal from "./lib/components/AddToPlaylistModal.svelte";
  import AlbumDetail from "./lib/components/AlbumDetail.svelte";
  import AlbumsGrid from "./lib/components/AlbumsGrid.svelte";
  import ArtistDetail from "./lib/components/ArtistDetail.svelte";
  import AudioPanel from "./lib/components/AudioPanel.svelte";
  import CastPopover from "./lib/components/CastPopover.svelte";
  import ContextMenu from "./lib/components/ContextMenu.svelte";
  import MiniPlayer from "./lib/components/MiniPlayer.svelte";
  import NowPlayingView from "./lib/components/NowPlayingView.svelte";
  import PlaylistDetail from "./lib/components/PlaylistDetail.svelte";
  import PlaylistsView from "./lib/components/PlaylistsView.svelte";
  import QueueDrawer from "./lib/components/QueueDrawer.svelte";
  import ServerView from "./lib/components/ServerView.svelte";
  import SettingsModal from "./lib/components/SettingsModal.svelte";
  import TagEditorModal from "./lib/components/TagEditorModal.svelte";
  import TitleBar from "./lib/components/TitleBar.svelte";
  import TopNav from "./lib/components/TopNav.svelte";
  import TracksList from "./lib/components/TracksList.svelte";
  import { cast } from "./lib/stores/cast.svelte";
  import { t } from "./lib/i18n.svelte";
  import { library } from "./lib/stores/library.svelte";
  import { player } from "./lib/stores/player.svelte";
  import { ui } from "./lib/stores/ui.svelte";

  function onGlobalContextMenu(e: MouseEvent) {
    if (e.defaultPrevented) return;
    const target = e.target as HTMLElement | null;
    if (
      target?.closest('input, textarea, [contenteditable="true"]')
    ) {
      return;
    }
    e.preventDefault();
    ui.openContextMenu(e.clientX, e.clientY, [
      {
        label: t("ctx_refresh"),
        icon: "refresh",
        shortcut: "Ctrl+R",
        action: async () => {
          await library.rescan();
          await library.refreshAll();
        },
      },
      { kind: "separator" },
      {
        label: t("ctx_sync_covers"),
        icon: "image",
        disabled: library.coverSync.syncing,
        action: async () => {
          await library.syncMissingCovers();
        },
      },
    ]);
  }

  async function onKeyDown(e: KeyboardEvent) {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;

    if ((e.ctrlKey && e.code === "KeyR") || e.code === "F5") {
      e.preventDefault();
      await library.rescan();
      await library.refreshAll();
      return;
    }

    if (e.code === "Space") {
      e.preventDefault();
      await player.togglePlayPause();
    } else if (e.code === "ArrowRight" && e.ctrlKey) {
      e.preventDefault();
      await player.next();
    } else if (e.code === "ArrowLeft" && e.ctrlKey) {
      e.preventDefault();
      await player.prev();
    } else if (e.code === "ArrowRight") {
      e.preventDefault();
      await player.seekTo(player.currentPositionMs + 5000);
    } else if (e.code === "ArrowLeft") {
      e.preventDefault();
      await player.seekTo(player.currentPositionMs - 5000);
    } else if (e.code === "ArrowUp") {
      e.preventDefault();
      await player.setVolume(player.volume + 0.05);
    } else if (e.code === "ArrowDown") {
      e.preventDefault();
      await player.setVolume(player.volume - 0.05);
    } else if (e.key === "q" || e.key === "Q" || e.key === "й" || e.key === "Й") {
      ui.queueOpen = !ui.queueOpen;
      if (ui.queueOpen) {
        ui.audioPanelOpen = false;
        ui.castPanelOpen = false;
      }
    } else if (e.key === "l" || e.key === "L" || e.key === "д" || e.key === "Д") {
      if (ui.nowPlayingOpen) ui.lyricsOpen = !ui.lyricsOpen;
    } else if (e.key === "f" || e.key === "F" || e.key === "а" || e.key === "А") {
      await ui.toggleFullscreen();
    } else if (e.key === "Escape") {
      if (ui.contextMenu) ui.closeContextMenu();
      else if (ui.settingsOpen) ui.settingsOpen = false;
      else if (ui.tagEditorTrack) ui.tagEditorTrack = null;
      else if (ui.addToPlaylistTracks) ui.addToPlaylistTracks = null;
      else if (ui.audioPanelOpen) ui.audioPanelOpen = false;
      else if (ui.castPanelOpen) ui.castPanelOpen = false;
      else if (ui.queueOpen) ui.queueOpen = false;
      else if (ui.isFullscreen) await ui.toggleFullscreen();
      else if (ui.nowPlayingOpen) ui.nowPlayingOpen = false;
      else if (ui.route.kind !== "library") ui.goBack();
    }
  }

  onMount(() => {
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("contextmenu", onGlobalContextMenu);
    (async () => {
      await ui.init();
      library.syncSortFromSettings(ui.settings);
      await Promise.all([library.init(), player.init(), cast.init()]);
    })();
  });

  onDestroy(() => {
    player.destroy();
    window.removeEventListener("keydown", onKeyDown);
    window.removeEventListener("contextmenu", onGlobalContextMenu);
  });
</script>

<div class="app-shell">
  {#if !ui.nowPlayingOpen && !ui.isFullscreen}
    <TitleBar />
  {/if}

  {#if ui.route.kind === "library"}
    <TopNav />
  {/if}

  <main class="main-area">
    {#if ui.route.kind === "album"}
      <AlbumDetail albumId={ui.route.id} source={ui.route.source} meta={ui.route.meta} />
    {:else if ui.route.kind === "playlist"}
      <PlaylistDetail playlistId={ui.route.id} source={ui.route.source} meta={ui.route.meta} />
    {:else if ui.route.kind === "artist"}
      <ArtistDetail artistName={ui.route.name} />
    {:else if ui.activeTab === "server" && ui.settings.subsonic_enabled}
      <ServerView />
    {:else if library.searchResults !== null || ui.activeTab === "tracks"}
      <TracksList />
    {:else if ui.activeTab === "playlists"}
      <PlaylistsView />
    {:else}
      <AlbumsGrid />
    {/if}
  </main>

  <MiniPlayer />

  {#if ui.nowPlayingOpen}
    <NowPlayingView />
  {/if}

  {#if ui.queueOpen}
    <QueueDrawer />
  {/if}

  {#if ui.audioPanelOpen}
    <AudioPanel />
  {/if}

  {#if ui.castPanelOpen}
    <CastPopover />
  {/if}

  {#if ui.settingsOpen}
    <SettingsModal />
  {/if}

  {#if ui.tagEditorTrack}
    <TagEditorModal track={ui.tagEditorTrack} />
  {/if}

  {#if ui.addToPlaylistTracks}
    <AddToPlaylistModal tracks={ui.addToPlaylistTracks} />
  {/if}

  {#if ui.contextMenu}
    <ContextMenu />
  {/if}

  {#if ui.toast}
    <div class="toast">{ui.toast}</div>
  {/if}
</div>

<style>
  .app-shell {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    overflow: hidden;
  }

  .main-area {
    flex: 1;
    min-height: 0;
    position: relative;
    overflow: hidden;
  }

  .toast {
    position: fixed;
    left: 50%;
    bottom: calc(var(--miniplayer-h) + 18px);
    transform: translateX(-50%);
    padding: 9px 18px;
    border-radius: var(--radius-pill);
    background: #1f2228;
    color: #ffffff;
    font-size: 13px;
    box-shadow: var(--shadow-2);
    z-index: 95;
    animation: toastIn 160ms var(--ease-md);
  }

  @keyframes toastIn {
    from {
      opacity: 0;
      transform: translate(-50%, 8px);
    }
    to {
      opacity: 1;
      transform: translate(-50%, 0);
    }
  }
</style>
