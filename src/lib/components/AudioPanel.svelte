<script lang="ts">
  import { t } from "../i18n.svelte";
  import { player } from "../stores/player.svelte";
  import { ui } from "../stores/ui.svelte";
  import Icon from "./Icon.svelte";

  const EQ_LABELS = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
  let eqExpanded = $state(false);
  let popoverEl = $state<HTMLDivElement | null>(null);

  const settings = $derived(player.audioSettings);
  const path = $derived(player.snapshot.audio_path);
  const supportsExclusive = $derived(
    player.devices.length > 0
      ? player.devices.some((d) => d.supports_exclusive)
      : path.output_mode !== "ALSA / PipeWire"
  );
  const bypassed = $derived(
    path.dsp_bypassed ||
      (supportsExclusive &&
        player.snapshot.state === "stopped" &&
        settings.exclusive_mode &&
        settings.bit_perfect_bypass)
  );

  $effect(() => {
    player.refreshDevices();
  });

  $effect(() => {
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (!target) return;
      if (popoverEl?.contains(target)) return;
      if (target.closest('[data-popover-toggle="audio"]')) return;
      ui.audioPanelOpen = false;
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  });

  function setEqBand(idx: number, val: number) {
    const next = [...settings.eq_bands];
    next[idx] = val;
    player.updateAudioSettings({ eq_bands: next });
  }

  function resetEq() {
    player.updateAudioSettings({ eq_bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] });
  }

  const pathLabel = $derived.by(() => {
    if (path.dsp_bypassed && path.output_sample_rate > 0) {
      return `Bit-Perfect • ${(path.output_sample_rate / 1000).toFixed(1)} kHz / ${path.output_bit_depth}-bit`;
    }
    if (supportsExclusive && player.snapshot.state === "stopped" && settings.exclusive_mode) {
      return settings.bit_perfect_bypass ? t("wasapi_exclusive_idle") : "WASAPI Direct";
    }
    if (path.output_sample_rate > 0) {
      return `${path.output_mode} • ${(path.output_sample_rate / 1000).toFixed(1)} kHz`;
    }
    return path.output_mode || (supportsExclusive ? "WASAPI Shared" : "ALSA / PipeWire");
  });
</script>

<div class={["audio-popover", ui.nowPlayingOpen && "dark-overlay"]} bind:this={popoverEl}>
  <div class="pop-header">
    <div>
      <h3>{t("audio_panel_title")}</h3>
      <div class={["path-pill", (path.dsp_bypassed || (supportsExclusive && player.snapshot.state === "stopped" && settings.exclusive_mode && settings.bit_perfect_bypass)) && "direct"]}>
        <span class="dot"></span>
        <span>{pathLabel}</span>
      </div>
    </div>
    <button class="icon-btn" onclick={() => (ui.audioPanelOpen = false)} title={t("close")}>
      <Icon name="close" size={18} />
    </button>
  </div>

  <div class="pop-body">
    <!-- Output section -->
    <section class="section">
      <div class="sec-title">{t("output_section")}</div>

      <label class="field">
        <span>{t("device")}</span>
        <select
          value={settings.device_id ?? ""}
          onchange={(e) => {
            const v = (e.target as HTMLSelectElement).value;
            player.updateAudioSettings({ device_id: v || null });
          }}
        >
          <option value="">{t("default_device")}</option>
          {#each player.devices as dev (dev.id)}
            <option value={dev.id}>{dev.name}{dev.is_default ? " ★" : ""}</option>
          {/each}
        </select>
      </label>

      {#if supportsExclusive}
        <div class="toggle-row">
          <div>
            <div class="t-label">{t("wasapi_exclusive")}</div>
            <div class="t-sub">{t("wasapi_exclusive_sub")}</div>
          </div>
          <button
            class="md-switch"
            data-checked={settings.exclusive_mode}
            onclick={() => player.updateAudioSettings({ exclusive_mode: !settings.exclusive_mode })}
            aria-label="WASAPI Exclusive"
          ></button>
        </div>

        {#if settings.exclusive_mode}
          <div class="toggle-row">
            <div>
              <div class="t-label">{t("strict_bypass")}</div>
              <div class="t-sub">{t("strict_bypass_sub")}</div>
            </div>
            <button
              class="md-switch"
              data-checked={settings.bit_perfect_bypass}
              onclick={() =>
                player.updateAudioSettings({ bit_perfect_bypass: !settings.bit_perfect_bypass })}
              aria-label="Strict Bit-Perfect Bypass"
            ></button>
          </div>
        {/if}
      {/if}

      {#if path.fallback_reason}
        <div class="notice">{path.fallback_reason}</div>
      {/if}
    </section>

    <!-- DSP section -->
    <section class={["section", bypassed && "dimmed"]}>
      <div class="sec-head">
        <span class="sec-title">{t("dsp_section")}</span>
        {#if bypassed}
          <span class="bypass-tag">Bypass</span>
        {/if}
      </div>

      <div class="field">
        <span>ReplayGain</span>
        <div class="seg">
          {#each [
            { id: "off", label: t("off") },
            { id: "track", label: t("rg_track") },
            { id: "album", label: t("rg_album") },
          ] as opt}
            <button
              class={settings.replaygain_mode === opt.id ? "active" : ""}
              disabled={bypassed}
              onclick={() =>
                player.updateAudioSettings({
                  replaygain_mode: opt.id as "off" | "track" | "album",
                })}
            >
              {opt.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="slider-row">
        <div class="sr-top">
          <span>{t("preamp")}</span>
          <span class="mono">{settings.preamp_db > 0 ? "+" : ""}{settings.preamp_db.toFixed(1)} dB</span>
        </div>
        <input
          type="range"
          class="md-slider"
          min="-12"
          max="12"
          step="0.5"
          disabled={bypassed || settings.replaygain_mode === "off"}
          value={settings.preamp_db}
          oninput={(e) =>
            player.updateAudioSettings({ preamp_db: Number((e.target as HTMLInputElement).value) })}
        />
      </div>

      <div class="toggle-row compact">
        <span>{t("crossfade")} ({settings.crossfade_secs.toFixed(0)}s)</span>
        <button
          class="md-switch"
          disabled={bypassed}
          data-checked={settings.crossfade_enabled}
          onclick={() =>
            player.updateAudioSettings({ crossfade_enabled: !settings.crossfade_enabled })}
          aria-label={t("crossfade")}
        ></button>
      </div>

      {#if settings.crossfade_enabled}
        <input
          type="range"
          class="md-slider"
          min="1"
          max="12"
          step="1"
          disabled={bypassed}
          value={settings.crossfade_secs}
          oninput={(e) =>
            player.updateAudioSettings({
              crossfade_secs: Number((e.target as HTMLInputElement).value),
            })}
        />
      {/if}

      <div class="slider-row">
        <div class="sr-top">
          <span>{t("speed")}</span>
          <button
            class="reset-val"
            disabled={bypassed}
            onclick={() => player.updateAudioSettings({ speed: 1 })}
            title="1.00×"
          >
            {settings.speed.toFixed(2)}×
          </button>
        </div>
        <input
          type="range"
          class="md-slider"
          min="0.5"
          max="2"
          step="0.05"
          disabled={bypassed}
          value={settings.speed}
          oninput={(e) =>
            player.updateAudioSettings({ speed: Number((e.target as HTMLInputElement).value) })}
        />
      </div>

      <div class="slider-row">
        <div class="sr-top">
          <span>{t("pitch")}</span>
          <button
            class="reset-val"
            disabled={bypassed}
            onclick={() => player.updateAudioSettings({ pitch: 1 })}
            title="1.00×"
          >
            {settings.pitch.toFixed(2)}×
          </button>
        </div>
        <input
          type="range"
          class="md-slider"
          min="0.75"
          max="1.25"
          step="0.01"
          disabled={bypassed}
          value={settings.pitch}
          oninput={(e) =>
            player.updateAudioSettings({ pitch: Number((e.target as HTMLInputElement).value) })}
        />
      </div>

      <!-- Collapsible 10-band EQ -->
      <div class="eq-header">
        <button class="eq-expand" onclick={() => (eqExpanded = !eqExpanded)}>
          <Icon name={eqExpanded ? "chevron-down" : "chevron-right"} size={16} />
          <span>{t("eq_10")}</span>
        </button>
        <div style="display:flex;align-items:center;gap:8px;">
          {#if eqExpanded}
            <button class="reset-val" disabled={bypassed} onclick={resetEq}>{t("reset")}</button>
          {/if}
          <button
            class="md-switch"
            disabled={bypassed}
            data-checked={settings.eq_enabled}
            onclick={() => player.updateAudioSettings({ eq_enabled: !settings.eq_enabled })}
            aria-label={t("eq_10")}
          ></button>
        </div>
      </div>

      {#if eqExpanded}
        <div class="eq-grid">
          {#each EQ_LABELS as label, idx}
            <div class="eq-col">
              <span class="eq-val">{settings.eq_bands[idx] > 0 ? "+" : ""}{settings.eq_bands[idx]}</span>
              <input
                type="range"
                class="eq-slider"
                min="-12"
                max="12"
                step="1"
                disabled={bypassed || !settings.eq_enabled}
                value={settings.eq_bands[idx]}
                oninput={(e) => setEqBand(idx, Number((e.target as HTMLInputElement).value))}
              />
              <span class="eq-lbl">{label}</span>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  </div>
</div>

<style>
  .audio-popover {
    position: fixed;
    right: 16px;
    bottom: calc(var(--miniplayer-h) + 12px);
    width: 368px;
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

  .audio-popover.dark-overlay {
    background: rgba(24, 26, 32, 0.94);
    backdrop-filter: blur(18px);
    color: #f3f4f6;
    border-color: rgba(255, 255, 255, 0.14);
    --surface-popover: #1b1d24;
    --text-primary: #f3f4f6;
    --text-secondary: #b1b6c2;
    --bg-subtle: rgba(255, 255, 255, 0.08);
    --border: rgba(255, 255, 255, 0.12);
    --border-strong: rgba(255, 255, 255, 0.22);
    color-scheme: dark;
    bottom: 92px;
    max-height: calc(100vh - 116px);
  }

  .audio-popover.dark-overlay .field select,
  .audio-popover.dark-overlay .field select option {
    background-color: #1b1d24;
    color: #f3f4f6;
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
    align-items: flex-start;
    justify-content: space-between;
    padding: 16px 16px 12px 18px;
    border-bottom: 1px solid var(--border);
  }

  .pop-header h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }

  .path-pill {
    margin-top: 6px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-family: var(--font-mono);
    font-size: 11px;
    padding: 3px 9px;
    border-radius: var(--radius-pill);
    background: var(--bg-subtle);
    color: var(--text-secondary);
  }

  .path-pill .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--text-muted);
  }

  .path-pill.direct {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .path-pill.direct .dot {
    background: var(--accent);
  }

  .pop-body {
    overflow-y: auto;
    padding: 12px 18px 18px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: 11px;
  }

  .section + .section {
    padding-top: 14px;
    border-top: 1px solid var(--border);
  }

  .section.dimmed {
    opacity: 0.56;
  }

  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .sec-title {
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-secondary);
  }

  .bypass-tag {
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 4px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .field select {
    height: 34px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-subtle);
    font-size: 13px;
    color: var(--text-primary);
  }

  .field select option {
    background: var(--surface-popover);
    color: var(--text-primary);
  }

  .toggle-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .toggle-row.compact {
    font-size: 13px;
  }

  .t-label {
    font-size: 13px;
    font-weight: 500;
  }

  .t-sub {
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .notice {
    font-size: 11.5px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: rgba(235, 110, 65, 0.14);
    color: #eb8441;
  }

  .seg {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    background: var(--bg-subtle);
    border-radius: var(--radius-sm);
    padding: 3px;
    gap: 2px;
  }

  .seg button {
    height: 28px;
    border-radius: 3px;
    font-size: 12.5px;
    color: var(--text-secondary);
    transition: background 120ms, color 120ms;
  }

  .seg button.active {
    background: var(--accent);
    color: #fff;
    font-weight: 500;
  }

  .slider-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .sr-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12.5px;
  }

  .mono,
  .reset-val {
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--accent);
  }

  .reset-val:hover:not(:disabled) {
    text-decoration: underline;
  }

  .eq-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-top: 4px;
  }

  .eq-expand {
    gap: 4px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .eq-grid {
    display: grid;
    grid-template-columns: repeat(10, 1fr);
    gap: 2px;
    padding-top: 8px;
  }

  .eq-col {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .eq-val {
    font-family: var(--font-mono);
    font-size: 9.5px;
    color: var(--text-secondary);
  }

  .eq-slider {
    -webkit-appearance: none;
    appearance: none;
    width: 82px;
    height: 4px;
    background: var(--border-strong);
    border-radius: 999px;
    transform: rotate(-90deg);
    margin: 38px -30px;
    cursor: pointer;
  }

  .eq-slider::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 11px;
    height: 11px;
    border-radius: 50%;
    background: var(--accent);
  }

  .eq-lbl {
    font-size: 9.5px;
    color: var(--text-secondary);
  }
</style>
