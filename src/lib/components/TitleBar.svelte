<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { t } from "../i18n.svelte";
  import Icon from "./Icon.svelte";
  import iconImg from "../../../src-tauri/icons/32x32.png";

  const appWindow = getCurrentWindow();

  async function minimize() {
    await invoke("minimize_window");
  }

  async function toggleMaximize() {
    await appWindow.toggleMaximize();
  }

  async function close() {
    await appWindow.close();
  }
</script>

<header class="titlebar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    <img src={iconImg} alt="Era" class="brand-icon" data-tauri-drag-region />
    <span class="brand-title" data-tauri-drag-region>Era</span>
  </div>

  <div class="win-controls">
    <button class="win-btn" onclick={minimize} title={t("minimize")} aria-label={t("minimize")}>
      <Icon name="minimize" size={14} />
    </button>
    <button class="win-btn" onclick={toggleMaximize} title={t("maximize")} aria-label={t("maximize")}>
      <Icon name="maximize" size={12} />
    </button>
    <button class="win-btn close" onclick={close} title={t("close")} aria-label={t("close")}>
      <Icon name="close" size={15} />
    </button>
  </div>
</header>

<style>
  .titlebar {
    height: var(--titlebar-h);
    display: flex;
    align-items: center;
    justify-content: space-between;
    background: var(--bg-elevated);
    border-bottom: 1px solid var(--border);
    padding-left: 12px;
    flex-shrink: 0;
    z-index: 60;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 100%;
    flex: 1;
  }

  .brand-icon {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    object-fit: cover;
  }

  .brand-title {
    font-size: 12.5px;
    font-weight: 600;
    letter-spacing: 0.02em;
    color: var(--text-primary);
  }

  .win-controls {
    display: flex;
    height: 100%;
  }

  .win-btn {
    width: 44px;
    height: 100%;
    color: var(--text-secondary);
    transition: background 120ms var(--ease-md), color 120ms var(--ease-md);
  }

  .win-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .win-btn.close:hover {
    background: #e53935;
    color: #ffffff;
  }
</style>
