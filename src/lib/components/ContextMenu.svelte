<script lang="ts">
  import { ui, type ContextMenuItem } from "../stores/ui.svelte";
  import Icon from "./Icon.svelte";

  let menuEl = $state<HTMLDivElement | null>(null);
  let left = $state(0);
  let top = $state(0);
  let positioned = $state(false);

  const menu = $derived(ui.contextMenu);

  $effect(() => {
    const current = menu;
    if (!current) return;
    left = current.x;
    top = current.y;
    positioned = false;

    const raf = requestAnimationFrame(() => {
      if (!menuEl) return;
      const rect = menuEl.getBoundingClientRect();
      const pad = 8;
      let nextX = current.x;
      let nextY = current.y;
      if (nextX + rect.width + pad > window.innerWidth) {
        nextX = Math.max(pad, window.innerWidth - rect.width - pad);
      }
      if (nextY + rect.height + pad > window.innerHeight) {
        nextY = Math.max(pad, window.innerHeight - rect.height - pad);
      }
      left = nextX;
      top = nextY;
      positioned = true;
    });

    const onPointerDown = (e: PointerEvent) => {
      if (menuEl?.contains(e.target as Node)) return;
      ui.closeContextMenu();
    };
    const onDismiss = () => ui.closeContextMenu();

    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("scroll", onDismiss, true);
    window.addEventListener("resize", onDismiss);
    window.addEventListener("blur", onDismiss);

    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("scroll", onDismiss, true);
      window.removeEventListener("resize", onDismiss);
      window.removeEventListener("blur", onDismiss);
    };
  });

  async function runItem(item: ContextMenuItem) {
    if (item.kind === "separator" || item.disabled) return;
    ui.closeContextMenu();
    await item.action();
  }
</script>

{#if menu}
  <div
    class={["ctx-menu", positioned && "ready"]}
    bind:this={menuEl}
    role="menu"
    tabindex="-1"
    style="left: {left}px; top: {top}px;"
    oncontextmenu={(e) => e.preventDefault()}
  >
    {#each menu.items as item, idx (idx)}
      {#if item.kind === "separator"}
        <div class="ctx-sep" role="separator"></div>
      {:else}
        <button
          type="button"
          class={["ctx-item", item.danger && "danger"]}
          role="menuitem"
          disabled={item.disabled}
          onclick={() => runItem(item)}
        >
          <span class="ctx-icon">
            {#if item.icon}
              <Icon name={item.icon} size={15} />
            {/if}
          </span>
          <span class="ctx-label">{item.label}</span>
          {#if item.shortcut}
            <span class="ctx-shortcut">{item.shortcut}</span>
          {/if}
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .ctx-menu {
    position: fixed;
    z-index: 200;
    min-width: 224px;
    max-width: 300px;
    padding: 5px;
    border-radius: 10px;
    background: var(--surface-popover);
    border: 1px solid var(--border);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.2), 0 2px 6px rgba(0, 0, 0, 0.1);
    backdrop-filter: blur(18px);
    opacity: 0;
    transform: scale(0.97);
    transform-origin: top left;
    transition: opacity 90ms var(--ease-md), transform 90ms var(--ease-md);
    user-select: none;
  }

  .ctx-menu.ready {
    opacity: 1;
    transform: scale(1);
  }

  .ctx-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border-radius: 6px;
    font-size: 13px;
    font-weight: 450;
    color: var(--text-primary);
    text-align: left;
    justify-content: flex-start;
    transition: background 90ms var(--ease-md);
  }

  .ctx-item:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .ctx-item.danger {
    color: #d93025;
  }

  .ctx-item.danger .ctx-icon {
    color: #d93025;
  }

  .ctx-item.danger:hover:not(:disabled) {
    background: rgba(217, 48, 37, 0.1);
  }

  .ctx-item:disabled {
    opacity: 0.42;
    cursor: default;
  }

  .ctx-icon {
    width: 16px;
    height: 16px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-secondary);
    flex-shrink: 0;
  }

  .ctx-label {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ctx-shortcut {
    font-size: 11.5px;
    color: var(--text-muted);
    margin-left: 14px;
    flex-shrink: 0;
  }

  .ctx-sep {
    height: 1px;
    margin: 4px 8px;
    background: var(--border);
  }
</style>
