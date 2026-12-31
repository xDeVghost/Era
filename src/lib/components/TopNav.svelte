<script lang="ts">
  import { t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { ui } from "../stores/ui.svelte";
  import Icon from "./Icon.svelte";

  const tabs = $derived<{ id: "albums" | "tracks" | "playlists" | "server"; label: string }[]>([
    { id: "albums", label: t("tab_albums") },
    { id: "tracks", label: t("tab_tracks") },
    { id: "playlists", label: t("tab_playlists") },
    ...(ui.settings.subsonic_enabled
      ? [{ id: "server" as const, label: ui.settings.subsonic_label.trim() || t("tab_server") }]
      : []),
  ]);

  let searchTimeout: number | null = null;

  function onSearchInput(e: Event) {
    const val = (e.target as HTMLInputElement).value;
    if (searchTimeout) window.clearTimeout(searchTimeout);
    searchTimeout = window.setTimeout(() => {
      if (val.trim() && ui.activeTab === "server") {
        ui.activeTab = "tracks";
      }
      library.setSearch(val);
    }, 90);
  }

  function clearSearch() {
    library.setSearch("");
  }

  function onTabClick(tabId: "albums" | "tracks" | "playlists" | "server") {
    if (library.searchQuery) {
      library.setSearch("");
    }
    ui.switchTab(tabId);
  }
</script>

<nav class="topnav">
  <div class="tabs">
    {#each tabs as tab}
      <button
        class={["tab-btn", ui.activeTab === tab.id && !ui.selectedAlbumId && !ui.selectedPlaylistId && "active"]}
        onclick={() => onTabClick(tab.id)}
      >
        {tab.label}
      </button>
    {/each}
  </div>

  <div class="actions">
    {#if library.scanProgress.scanning}
      <div class="scan-pill" title={library.scanProgress.current_file}>
        <span class="scan-dot"></span>
        <span>
          {library.scanProgress.total > 0
            ? `${library.scanProgress.scanned}/${library.scanProgress.total}`
            : t("scanning")}
        </span>
      </div>
    {/if}

    <div class="search-box">
      <input
        type="text"
        placeholder={t("search_placeholder")}
        value={library.searchQuery}
        oninput={onSearchInput}
        aria-label={t("search_placeholder")}
      />
      {#if library.searchQuery}
        <button class="search-clear" onclick={clearSearch} aria-label={t("close")}>
          <Icon name="close" size={16} />
        </button>
      {:else}
        <span class="search-icon"><Icon name="search" size={18} /></span>
      {/if}
    </div>

    <button
      class="icon-btn"
      onclick={() => library.pickAndAddFolder()}
      title={t("add_folder_title")}
      aria-label={t("add_folder_title")}
    >
      <Icon name="folder-add" size={20} />
    </button>

    <button
      class="icon-btn"
      onclick={() => ui.toggleThemeQuick()}
      title={ui.resolvedTheme === "dark" ? t("light_theme") : t("dark_theme")}
      aria-label={t("theme_title")}
    >
      <Icon name={ui.resolvedTheme === "dark" ? "sun" : "moon"} size={19} />
    </button>

    <button
      class="icon-btn settings-btn"
      onclick={() => (ui.settingsOpen = true)}
      title={t("settings")}
      aria-label={t("settings")}
    >
      <Icon name="settings" size={20} />
      {#if ui.updateInfo?.update_available}
        <span class="settings-update-dot" aria-hidden="true"></span>
      {/if}
    </button>
  </div>
</nav>

<style>
  .topnav {
    height: var(--topnav-h);
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 20px 0 24px;
    background: var(--bg-elevated);
    box-shadow: var(--shadow-1);
    position: relative;
    z-index: 20;
    flex-shrink: 0;
    gap: 16px;
  }

  .tabs {
    display: flex;
    align-items: center;
    gap: 22px;
  }

  .tab-btn {
    font-size: 21px;
    font-weight: 300;
    color: var(--text-secondary);
    letter-spacing: -0.015em;
    padding: 6px 2px;
    position: relative;
    transition: color 150ms var(--ease-md);
  }

  .tab-btn:hover {
    color: var(--text-primary);
  }

  .tab-btn.active {
    font-weight: 600;
    color: var(--text-primary);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .scan-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: var(--radius-pill);
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
    font-weight: 600;
    margin-right: 4px;
  }

  .scan-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    animation: pulseDot 1s ease-in-out infinite alternate;
  }

  @keyframes pulseDot {
    from {
      opacity: 0.35;
    }
    to {
      opacity: 1;
    }
  }

  .search-box {
    position: relative;
    display: flex;
    align-items: center;
    width: 260px;
    height: 36px;
    background: var(--bg-subtle);
    border-radius: var(--radius-sm);
    padding: 0 10px;
    margin-right: 6px;
    transition: box-shadow 150ms var(--ease-md), background 150ms var(--ease-md);
  }

  .search-box:focus-within {
    background: var(--bg-elevated);
    box-shadow: 0 0 0 2px var(--accent-soft), var(--shadow-1);
  }

  .search-box input {
    width: 100%;
    border: none;
    background: transparent;
    font-size: 13.5px;
    color: var(--text-primary);
    outline: none;
    padding-right: 26px;
  }

  .search-box input::placeholder {
    color: var(--text-muted);
  }

  .search-icon {
    position: absolute;
    right: 9px;
    color: var(--text-secondary);
    pointer-events: none;
  }

  .search-clear {
    position: absolute;
    right: 5px;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    color: var(--text-secondary);
  }

  .search-clear:hover {
    background: var(--bg-hover);
  }

  .settings-btn {
    position: relative;
  }

  .settings-update-dot {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 2px var(--bg-elevated);
  }
</style>
