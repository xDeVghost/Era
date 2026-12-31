<script lang="ts">
  import { t } from "../i18n.svelte";
  import { cast } from "../stores/cast.svelte";
  import { ui } from "../stores/ui.svelte";
  import Icon from "./Icon.svelte";

  let popoverEl = $state<HTMLDivElement | null>(null);

  $effect(() => {
    cast.discover();
  });

  $effect(() => {
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (!target) return;
      if (popoverEl?.contains(target)) return;
      if (target.closest('[data-popover-toggle="cast"]')) return;
      ui.castPanelOpen = false;
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  });
</script>

<div class={["cast-popover", ui.nowPlayingOpen && "dark-overlay"]} bind:this={popoverEl}>
  <div class="pop-header">
    <div class="h-left">
      <Icon name="cast" size={18} />
      <h3>{t("cast_title")}</h3>
    </div>
    <div class="h-actions">
      <button
        class="icon-btn"
        onclick={() => cast.discover()}
        disabled={cast.scanning}
        title={t("rescan")}
      >
        <Icon name="refresh" size={18} />
      </button>
      <button
        class="icon-btn"
        onclick={() => (ui.castPanelOpen = false)}
        title={t("close")}
      >
        <Icon name="close" size={18} />
      </button>
    </div>
  </div>

  <div class="pop-body">
    {#if cast.active && cast.status.device}
      <div class="active-card">
        <div class="active-top">
          <div class="active-meta">
            <div class="active-name">
              <span class="dot"></span>
              <span>{cast.status.device.name}</span>
            </div>
            <div class="active-sub">
              {cast.status.device.protocol.toUpperCase()} • {t("cast_connected")}
            </div>
          </div>
          <button class="btn-soft" onclick={() => cast.disconnect()}>
            {t("cast_disconnect")}
          </button>
        </div>

        <div class="active-track">
          {#if cast.status.track}
            <div class="at-title">{cast.status.track.title}</div>
            <div class="at-artist">{cast.status.track.artist}</div>
          {:else}
            <div class="at-artist">{t("cast_no_track")}</div>
          {/if}
        </div>

        <div class="active-ctrl">
          <button
            class="play-btn"
            onclick={() => cast.togglePlayPause()}
            title={cast.isPlaying ? t("pause") : t("play")}
          >
            <Icon name={cast.isPlaying ? "pause" : "play"} size={18} />
          </button>
          <Icon name={cast.status.volume < 0.01 ? "volume-mute" : "volume"} size={17} />
          <input
            type="range"
            class="md-slider"
            min="0"
            max="1"
            step="0.01"
            value={cast.status.volume}
            oninput={(e) => cast.setVolume(Number((e.target as HTMLInputElement).value))}
          />
        </div>

        {#if cast.status.last_error}
          <div class="err-box">{cast.status.last_error}</div>
        {/if}
      </div>
    {/if}

    {#if cast.error}
      <div class="err-box">{cast.error}</div>
    {/if}

    {#if cast.scanning && cast.devices.length === 0}
      <div class="state-box">{t("cast_scanning")}</div>
    {:else if cast.devices.length === 0}
      <div class="state-box">
        <div class="sb-title">{t("cast_empty")}</div>
        <div class="sb-hint">{t("cast_empty_hint")}</div>
      </div>
    {:else}
      <div class="dev-list">
        {#each cast.devices as dev (dev.id)}
          <button
            class={["dev-row", cast.active && cast.status.device?.id === dev.id && "current"]}
            disabled={cast.connectingId === dev.id || (cast.active && cast.status.device?.id === dev.id)}
            onclick={() => cast.connect(dev)}
          >
            <div class="dev-icon">
              <Icon name="cast" size={18} />
            </div>
            <div class="dev-meta">
              <div class="dev-name">{dev.name}</div>
              <div class="dev-sub">
                {dev.model ? `${dev.model} • ` : ""}{dev.host}
              </div>
            </div>
            <span class="proto-badge">
              {cast.connectingId === dev.id ? "..." : dev.protocol === "chromecast" ? "CAST" : "DLNA"}
            </span>
          </button>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .cast-popover {
    position: fixed;
    right: 16px;
    bottom: calc(var(--miniplayer-h) + 12px);
    width: 356px;
    max-height: calc(100vh - var(--titlebar-h) - var(--miniplayer-h) - 28px);
    background: var(--surface-popover);
    color: var(--text-primary);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-3);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    z-index: 55;
    animation: popIn 160ms var(--ease-md);
  }

  .cast-popover.dark-overlay {
    background: rgba(24, 26, 32, 0.94);
    backdrop-filter: blur(18px);
    color: #f3f4f6;
    border-color: rgba(255, 255, 255, 0.14);
    --text-primary: #f3f4f6;
    --text-secondary: #b1b6c2;
    --text-muted: #7f8794;
    --bg-subtle: rgba(255, 255, 255, 0.08);
    --bg-hover: rgba(255, 255, 255, 0.12);
    --border: rgba(255, 255, 255, 0.12);
    bottom: 92px;
    max-height: calc(100vh - 116px);
  }

  @keyframes popIn {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.98);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .pop-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 13px 12px 12px 16px;
    border-bottom: 1px solid var(--border);
  }

  .h-left {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .h-left h3 {
    margin: 0;
    font-size: 15.5px;
    font-weight: 600;
  }

  .h-actions {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .pop-body {
    overflow-y: auto;
    padding: 12px 14px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .active-card {
    padding: 12px;
    border-radius: var(--radius-md);
    background: var(--accent-soft);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .active-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .active-meta {
    min-width: 0;
  }

  .active-name {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--accent);
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    flex-shrink: 0;
  }

  .active-sub {
    font-size: 11px;
    color: var(--text-secondary);
  }

  .active-track {
    min-width: 0;
  }

  .at-title {
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .at-artist {
    font-size: 12px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .active-ctrl {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .play-btn {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--accent);
    color: #fff;
    flex-shrink: 0;
  }

  .active-ctrl .md-slider {
    flex: 1;
  }

  .btn-soft {
    height: 28px;
    padding: 0 11px;
    border-radius: var(--radius-pill);
    background: var(--bg-subtle);
    color: var(--text-primary);
    font-size: 12px;
    flex-shrink: 0;
  }

  .dev-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .dev-row {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 10px;
    padding: 9px 10px;
    border-radius: var(--radius-sm);
    background: transparent;
    text-align: left;
    transition: background 120ms;
  }

  .dev-row:hover {
    background: var(--bg-hover);
  }

  .dev-row.current {
    background: var(--bg-subtle);
  }

  .dev-icon {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--bg-subtle);
    color: var(--text-secondary);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .dev-meta {
    flex: 1;
    min-width: 0;
  }

  .dev-name {
    font-size: 13.5px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dev-sub {
    font-size: 11.5px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .proto-badge {
    font-family: var(--font-mono);
    font-size: 10px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    background: var(--bg-subtle);
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .state-box {
    padding: 18px 8px;
    text-align: center;
    color: var(--text-secondary);
    font-size: 13px;
  }

  .sb-title {
    font-weight: 500;
    color: var(--text-primary);
    margin-bottom: 4px;
  }

  .sb-hint {
    font-size: 11.5px;
    color: var(--text-secondary);
    line-height: 1.4;
  }

  .err-box {
    font-size: 12px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: rgba(229, 57, 53, 0.14);
    color: #e53935;
  }
</style>
