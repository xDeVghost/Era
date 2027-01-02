<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { biomeLabel, t } from "../i18n.svelte";
  import { library } from "../stores/library.svelte";
  import { BIOME_LIST, ui } from "../stores/ui.svelte";
  import type { LastFmStatus, ListenBrainzStatus } from "../types";
  import Icon from "./Icon.svelte";

  let tab = $state<"library" | "appearance" | "background" | "providers">("library");
  let whDraft = $state("");

  // Subsonic drafts
  let subUrl = $state(ui.settings.subsonic_url ?? "");
  let subLabel = $state(ui.settings.subsonic_label || t("tab_server"));
  let subUser = $state(ui.settings.subsonic_username ?? "");
  let subPass = $state("");
  let subStatus = $state<string | null>(null);
  let subError = $state<string | null>(null);
  let subBusy = $state(false);
  let subEditing = $state(false);
  const subConfigured = $derived(
    !!ui.settings.subsonic_url.trim() && !!ui.settings.subsonic_username.trim()
  );

  // Last.fm drafts
  let lfmApiKey = $state(ui.settings.lastfm_api_key ?? "");
  let lfmApiSecret = $state("");
  let lfmUser = $state(ui.settings.lastfm_username ?? "");
  let lfmPass = $state("");
  let lfmStatus = $state<LastFmStatus | null>(null);
  let lfmError = $state<string | null>(null);
  let lfmBusy = $state(false);

  // ListenBrainz drafts
  let lbToken = $state("");
  let lbStatus = $state<ListenBrainzStatus | null>(null);
  let lbError = $state<string | null>(null);
  let lbBusy = $state(false);

  $effect(() => {
    if (tab === "providers") {
      invoke<LastFmStatus>("lastfm_status")
        .then((res) => (lfmStatus = res))
        .catch(() => {});
      invoke<ListenBrainzStatus>("listenbrainz_status")
        .then((res) => (lbStatus = res))
        .catch(() => {});
    }
  });

  async function saveSubsonic() {
    subBusy = true;
    subError = null;
    subStatus = null;
    try {
      const info = await invoke<string>("subsonic_test_and_save", {
        url: subUrl,
        username: subUser,
        password: subPass,
        label: subLabel,
      });
      const trimmedUrl = subUrl.trim().replace(/\/+$/, "");
      const cleanUrl =
        trimmedUrl && !/^https?:\/\//i.test(trimmedUrl)
          ? `https://${trimmedUrl}`
          : trimmedUrl;
      subUrl = cleanUrl;
      subStatus = info;
      subPass = "";
      subEditing = false;
      await ui.updateSettings({
        subsonic_enabled: true,
        subsonic_url: cleanUrl,
        subsonic_username: subUser.trim(),
        subsonic_label: subLabel.trim() || t("tab_server"),
      });
      ui.showToast(`${t("src_subsonic_saved")}: ${info}`);
    } catch (e) {
      subError = String(e);
    } finally {
      subBusy = false;
    }
  }

  async function disconnectSubsonic() {
    await invoke("subsonic_disconnect");
    subUrl = "";
    subUser = "";
    subPass = "";
    subStatus = null;
    subError = null;
    subEditing = false;
    await ui.updateSettings({
      subsonic_enabled: false,
      subsonic_url: "",
      subsonic_username: "",
    });
    ui.showToast(t("src_subsonic_disconnected"));
  }

  async function toggleDiscord() {
    const next = !ui.settings.discord_enabled;
    await invoke("discord_update_config", {
      enabled: next,
      clientId: ui.settings.discord_client_id ?? "",
    });
    await ui.updateSettings({ discord_enabled: next });
  }

  async function loginLastFm() {
    lfmBusy = true;
    lfmError = null;
    try {
      const res = await invoke<LastFmStatus>("lastfm_login", {
        apiKey: lfmApiKey,
        apiSecret: lfmApiSecret,
        username: lfmUser,
        password: lfmPass,
      });
      lfmStatus = res;
      lfmPass = "";
      await ui.updateSettings({
        lastfm_enabled: true,
        lastfm_api_key: res.api_key,
        lastfm_username: res.username,
      });
      ui.showToast(`${t("src_lastfm_connected")}: ${res.username}`);
    } catch (e) {
      lfmError = String(e);
    } finally {
      lfmBusy = false;
    }
  }

  async function logoutLastFm() {
    await invoke("lastfm_logout");
    lfmStatus = { connected: false, username: "", api_key: lfmApiKey };
    await ui.updateSettings({ lastfm_enabled: false, lastfm_username: "" });
  }

  async function connectListenBrainz() {
    lbBusy = true;
    lbError = null;
    try {
      const res = await invoke<ListenBrainzStatus>("listenbrainz_connect", {
        token: lbToken,
      });
      lbStatus = res;
      lbToken = "";
      await ui.updateSettings({
        listenbrainz_enabled: true,
        listenbrainz_username: res.username,
      });
      ui.showToast(`${t("src_lb_connected")}: ${res.username}`);
    } catch (e) {
      lbError = String(e);
    } finally {
      lbBusy = false;
    }
  }

  async function refreshListenBrainzStatus() {
    try {
      lbStatus = await invoke<ListenBrainzStatus>("listenbrainz_status");
    } catch {}
  }

  async function disconnectListenBrainz() {
    await invoke("listenbrainz_disconnect");
    lbStatus = {
      connected: false,
      username: "",
      scrobble_count: 0,
      last_scrobble: null,
      last_now_playing: null,
      last_error: null,
    };
    lbError = null;
    await ui.updateSettings({
      listenbrainz_enabled: false,
      listenbrainz_username: "",
    });
    ui.showToast(t("src_lb_disconnected"));
  }

  async function submitWallhavenTag() {
    if (!whDraft.trim()) {
      await ui.loadWallhaven(ui.settings.wallhaven_query);
      return;
    }
    const q = whDraft;
    whDraft = "";
    await ui.addWallhavenTag(q);
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
</script>

<div class="modal-backdrop" role="presentation" onclick={() => (ui.settingsOpen = false)}>
  <div class="modal" role="dialog" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
    <div class="m-header">
      <h2>{t("settings_title")}</h2>
      <button class="icon-btn" onclick={() => (ui.settingsOpen = false)} title={t("close")}>
        <Icon name="close" size={20} />
      </button>
    </div>

    <div class="m-tabs">
      <button class={tab === "library" ? "active" : ""} onclick={() => (tab = "library")}>{t("stab_library")}</button>
      <button class={tab === "appearance" ? "active" : ""} onclick={() => (tab = "appearance")}>
        {t("stab_appearance")}
        {#if ui.updateInfo?.update_available}
          <span class="tab-update-dot" aria-hidden="true"></span>
        {/if}
      </button>
      <button class={tab === "background" ? "active" : ""} onclick={() => (tab = "background")}>{t("stab_background")}</button>
      <button class={tab === "providers" ? "active" : ""} onclick={() => (tab = "providers")}>{t("stab_providers")}</button>
    </div>

    <div class="m-body">
      {#if tab === "library"}
        <div class="row-head">
          <span>{t("music_folders")}</span>
          <div style="display:flex;gap:8px;">
            <button class="btn-soft" onclick={() => library.rescan()}>
              <Icon name="refresh" size={16} />
              <span>{t("rescan")}</span>
            </button>
            <button class="btn-accent" onclick={() => library.pickAndAddFolder()}>
              <Icon name="folder-add" size={16} />
              <span>{t("add_folder")}</span>
            </button>
          </div>
        </div>

        {#if library.folders.length === 0}
          <p class="muted-note">{t("folders_empty")}</p>
        {:else}
          <div class="folder-list">
            {#each library.folders as folder (folder)}
              <div class="folder-item">
                <span class="f-path">{folder}</span>
                <button class="icon-btn" onclick={() => library.removeFolder(folder)} title={t("delete")}>
                  <Icon name="trash" size={17} />
                </button>
              </div>
            {/each}
          </div>
        {/if}

        <div class="setting-row" style="margin-top:8px;padding-top:12px;border-top:1px solid var(--border);">
          <div>
            <div class="s-title">{t("cover_sync_title")}</div>
            <div class="s-sub">{t("cover_sync_sub")}</div>
          </div>
          <button
            class="btn-soft"
            disabled={library.coverSync.syncing}
            onclick={() => library.syncMissingCovers()}
          >
            <Icon name="image" size={16} />
            <span>
              {#if library.coverSync.syncing}
                {library.coverSync.processed} / {library.coverSync.total}
              {:else}
                {t("cover_sync_btn")}
              {/if}
            </span>
          </button>
        </div>

        <div class="setting-row" style="margin-top:8px;padding-top:12px;border-top:1px solid var(--border);">
          <div>
            <div class="s-title">{t("sample_track_title")}</div>
            <div class="s-sub">{t("sample_track_sub")}</div>
          </div>
          {#if library.hasSampleTrack}
            <button class="btn-soft" onclick={() => library.hideSampleTrack()}>
              {t("sample_hide_btn")}
            </button>
          {:else}
            <button class="btn-soft" onclick={() => library.restoreSampleTrack()}>
              {t("sample_restore_btn")}
            </button>
          {/if}
        </div>

      {:else if tab === "appearance"}
        <div class="setting-row">
          <div>
            <div class="s-title">{t("theme_title")}</div>
            <div class="s-sub">{t("theme_sub")}</div>
          </div>
          <div class="seg">
            {#each [
              { id: "light", label: t("theme_light") },
              { id: "dark", label: t("theme_dark") },
              { id: "system", label: t("theme_system") },
            ] as opt}
              <button
                class={ui.settings.theme === opt.id ? "active" : ""}
                onclick={() => ui.updateSettings({ theme: opt.id as "light" | "dark" | "system" })}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        </div>

        <div class="setting-row">
          <div>
            <div class="s-title">{t("lang_title")}</div>
            <div class="s-sub">{t("lang_sub")}</div>
          </div>
          <div class="seg two">
            <button
              class={ui.settings.language === "ru" ? "active" : ""}
              onclick={() => ui.updateSettings({ language: "ru" })}
            >
              Русский
            </button>
            <button
              class={ui.settings.language === "en" ? "active" : ""}
              onclick={() => ui.updateSettings({ language: "en" })}
            >
              English
            </button>
          </div>
        </div>

        <div class="setting-row">
          <div>
            <div class="s-title">{t("restore_last_track_title")}</div>
            <div class="s-sub">{t("restore_last_track_sub")}</div>
          </div>
          <button
            class="md-switch"
            data-checked={ui.settings.restore_last_track}
            onclick={() =>
              ui.updateSettings({
                restore_last_track: !ui.settings.restore_last_track,
              })}
            aria-label={t("restore_last_track_title")}
          ></button>
        </div>

        <div class="setting-row">
          <div>
            <div class="s-title">{t("tray_title")}</div>
            <div class="s-sub">{t("tray_sub")}</div>
          </div>
          <button
            class="md-switch"
            data-checked={ui.settings.minimize_to_tray}
            onclick={() =>
              ui.updateSettings({
                minimize_to_tray: !ui.settings.minimize_to_tray,
              })}
            aria-label={t("tray_title")}
          ></button>
        </div>

        <div class="setting-row">
          <div>
            <div class="s-title">{t("prevent_sleep_title")}</div>
            <div class="s-sub">{t("prevent_sleep_sub")}</div>
          </div>
          <button
            class="md-switch"
            data-checked={ui.settings.prevent_sleep}
            onclick={() =>
              ui.updateSettings({
                prevent_sleep: !ui.settings.prevent_sleep,
              })}
            aria-label={t("prevent_sleep_title")}
          ></button>
        </div>

        <div class="setting-row">
          <div>
            <div class="s-title">{t("online_lyrics_title")}</div>
            <div class="s-sub">{t("online_lyrics_sub")}</div>
          </div>
          <button
            class="md-switch"
            data-checked={ui.settings.online_lyrics}
            onclick={() =>
              ui.updateSettings({
                online_lyrics: !ui.settings.online_lyrics,
              })}
            aria-label={t("online_lyrics_title")}
          ></button>
        </div>

        <div class="setting-row">
          <div>
            <div class="s-title">{t("tint_title")}</div>
            <div class="s-sub">{t("tint_sub")}</div>
          </div>
          <button
            class="md-switch"
            data-checked={ui.settings.dynamic_mini_player_tint}
            onclick={() =>
              ui.updateSettings({
                dynamic_mini_player_tint: !ui.settings.dynamic_mini_player_tint,
              })}
            aria-label={t("tint_title")}
          ></button>
        </div>

        <div class="prov-card update-card">
          <div class="prov-top">
            <span class="prov-name">{t("about_updates")}</span>
            <span class={["prov-badge", ui.updateInfo?.update_available ? "accent-solid" : "active"]}>
              Era v{ui.appVersion}{#if ui.updateInfo?.update_available && ui.updateInfo.latest_version} → v{ui.updateInfo.latest_version}{/if}
            </span>
          </div>

          <div class="prov-desc">
            {#if ui.updateChecking}
              {t("update_checking")}
            {:else if ui.updateInfo?.update_available && ui.updateInfo.latest_version}
              <span class="ok-note">
                {t("update_available")}: v{ui.updateInfo.latest_version}{#if ui.updateInfo.asset_size} ({formatBytes(ui.updateInfo.asset_size)}){/if}
              </span>
            {:else if ui.updateInfo?.no_releases_yet}
              {t("update_no_releases")}
            {:else if ui.updateInfo && !ui.updateInfo.update_available}
              <span class="ok-note">● {t("update_up_to_date")}</span>
            {:else}
              {t("update_repo_hint")}
            {/if}
          </div>

          {#if ui.updateInfo?.update_available && ui.updateInfo.release_notes}
            <div class="release-notes">{ui.updateInfo.release_notes}</div>
          {/if}

          {#if ui.updateProgress && ui.updateInstalling}
            <div class="update-progress">
              <div class="update-progress-meta">
                <span>
                  {#if ui.updateProgress.stage === "verifying"}
                    {t("update_stage_verifying")}
                  {:else if ui.updateProgress.stage === "installing"}
                    {t("update_stage_installing")}
                  {:else}
                    {t("update_stage_downloading")}
                  {/if}
                </span>
                <span>
                  {Math.round(ui.updateProgress.percent)}%
                  {#if ui.updateProgress.total_bytes}
                    ({formatBytes(ui.updateProgress.downloaded_bytes)} / {formatBytes(ui.updateProgress.total_bytes)})
                  {:else if ui.updateProgress.downloaded_bytes > 0}
                    ({formatBytes(ui.updateProgress.downloaded_bytes)})
                  {/if}
                </span>
              </div>
              <div class="update-progress-track">
                <div
                  class="update-progress-fill"
                  style="width: {Math.max(2, Math.min(100, ui.updateProgress.percent))}%"
                ></div>
              </div>
            </div>
          {/if}

          {#if ui.updateInstallNote}
            <div class="ok-note" style="margin-top:8px;">{ui.updateInstallNote}</div>
          {/if}

          {#if ui.updateError}
            <div class="err-note" style="margin-top:8px;">{ui.updateError}</div>
          {/if}

          <div class="update-actions">
            <button
              class="btn-soft"
              onclick={() => ui.checkForUpdates(false)}
              disabled={ui.updateChecking || ui.updateInstalling}
            >
              <Icon name="refresh" size={15} />
              <span>{ui.updateChecking ? t("update_checking") : t("update_check_btn")}</span>
            </button>

            {#if ui.updateInfo?.update_available && ui.updateInfo.can_install_in_app}
              <button
                class="btn-accent"
                onclick={() => ui.installUpdate()}
                disabled={ui.updateInstalling}
              >
                <Icon name="download" size={15} />
                <span>{ui.updateInstalling ? t("update_installing") : t("update_install_btn")}</span>
              </button>
            {/if}

            <button class="btn-soft" onclick={() => ui.openReleasePage()}>
              <Icon name="external-link" size={15} />
              <span>{t("update_open_github")}</span>
            </button>
          </div>
        </div>

      {:else if tab === "background"}
        <div class="setting-row col">
          <div class="s-title">{t("bg_mode_title")}</div>
          <div class="seg four">
            {#each [
              { id: "pixelart", label: t("bg_pixelart") },
              { id: "cover-blur", label: t("bg_cover") },
              { id: "custom", label: t("bg_custom") },
              { id: "wallhaven", label: t("bg_wallhaven") },
            ] as opt}
              <button
                class={ui.settings.background_mode === opt.id ? "active" : ""}
                onclick={() => {
                  const mode = opt.id as "pixelart" | "cover-blur" | "custom" | "wallhaven";
                  ui.updateSettings({ background_mode: mode });
                  if (mode === "wallhaven" && ui.wallhavenItems.length === 0) {
                    ui.loadWallhaven();
                  }
                }}
              >
                {opt.label}
              </button>
            {/each}
          </div>
        </div>

        {#if ui.settings.background_mode === "pixelart"}
          <div class="setting-row">
            <div>
              <div class="s-title">{t("biome_title")}</div>
              <div class="s-sub">{t("biome_sub")}</div>
            </div>
            <select
              value={ui.settings.pixelart_biome}
              onchange={(e) =>
                ui.updateSettings({
                  pixelart_biome: (e.target as HTMLSelectElement).value as typeof ui.settings.pixelart_biome,
                })}
            >
              <option value="auto">{t("biome_auto")}</option>
              {#each BIOME_LIST as b}
                <option value={b.id}>{biomeLabel(b.id)}</option>
              {/each}
            </select>
          </div>

          <div class="setting-row">
            <div>
              <div class="s-title">{t("tint_cover_title")}</div>
              <div class="s-sub">{t("tint_cover_sub")}</div>
            </div>
            <button
              class="md-switch"
              data-checked={ui.settings.pixelart_tint_to_cover}
              onclick={() =>
                ui.updateSettings({
                  pixelart_tint_to_cover: !ui.settings.pixelart_tint_to_cover,
                })}
              aria-label={t("tint_cover_title")}
            ></button>
          </div>

          <div class="setting-row">
            <div>
              <div class="s-title">{t("audio_react_title")}</div>
              <div class="s-sub">{t("audio_react_sub")}</div>
            </div>
            <button
              class="md-switch"
              data-checked={ui.settings.pixelart_audio_reactive}
              onclick={() =>
                ui.updateSettings({
                  pixelart_audio_reactive: !ui.settings.pixelart_audio_reactive,
                })}
              aria-label={t("audio_react_title")}
            ></button>
          </div>

        {:else if ui.settings.background_mode === "custom"}
          <div class="setting-row">
            <div>
              <div class="s-title">{t("custom_img_title")}</div>
              <div class="s-sub">{ui.settings.custom_background_path ?? t("custom_img_none")}</div>
            </div>
            <button class="btn-accent" onclick={() => ui.pickCustomBackground()}>
              <Icon name="image" size={16} />
              <span>{t("choose")}</span>
            </button>
          </div>

        {:else if ui.settings.background_mode === "wallhaven"}
          <div class="p-box">
            <div class="s-title">{t("wallhaven_title")}</div>
            <p class="s-sub" style="margin:4px 0 10px;">
              {t("wallhaven_sub")}
            </p>
            <form
              style="display:flex;gap:8px;"
              onsubmit={(e) => {
                e.preventDefault();
                submitWallhavenTag();
              }}
            >
              <input
                type="text"
                bind:value={whDraft}
                placeholder={t("wallhaven_placeholder")}
                class="text-input"
              />
              <button type="submit" class="btn-accent" disabled={ui.wallhavenLoading}>
                {ui.wallhavenLoading ? "..." : t("wallhaven_search")}
              </button>
              <button
                type="button"
                class="btn-soft"
                disabled={ui.wallhavenLoading}
                onclick={() => ui.loadWallhaven(ui.settings.wallhaven_query, "random")}
              >
                {t("wallhaven_random")}
              </button>
            </form>

            <div class="board-tags">
              {#each ui.settings.wallhaven_tags as tag (tag)}
                <div class={["board-tag", ui.settings.wallhaven_query === tag && "active"]}>
                  <button
                    type="button"
                    class="tag-pick"
                    onclick={() => ui.loadWallhaven(tag)}
                  >
                    #{tag}
                  </button>
                  {#if ui.settings.wallhaven_tags.length > 1}
                    <button
                      type="button"
                      class="tag-rm"
                      aria-label={tag}
                      onclick={() => ui.removeWallhavenTag(tag)}
                    >
                      ×
                    </button>
                  {/if}
                </div>
              {/each}
            </div>

            {#if ui.wallhavenError}
              <div class="err-note">{ui.wallhavenError}</div>
            {:else if ui.wallhavenLoading && ui.wallhavenItems.length === 0}
              <p class="muted-note" style="margin:12px 0 0;">{t("scanning")}</p>
            {:else if ui.wallhavenItems.length === 0}
              <p class="muted-note" style="margin:12px 0 0;">{t("wallhaven_empty")}</p>
            {:else}
              <div class="wh-grid">
                {#each ui.wallhavenItems.slice(0, 8) as item, idx (item.id)}
                  <button
                    type="button"
                    class={["wh-thumb", ui.wallhavenIndex === idx && "active"]}
                    onclick={() => (ui.wallhavenIndex = idx)}
                    title={item.resolution}
                  >
                    <img src={item.thumb_url} alt="" loading="lazy" />
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/if}

      {:else if tab === "providers"}
        <div class="provider-list">
          <!-- Local library -->
          <div class="prov-card">
            <div class="prov-top">
              <span class="prov-name">{t("src_local_title")}</span>
              <span class="prov-badge active">{t("active")}</span>
            </div>
            <div class="prov-desc">{t("src_local_desc")}</div>
          </div>

          <!-- Subsonic / OpenSubsonic -->
          <div class="prov-card">
            <div class="prov-top">
              <span class="prov-name">{t("src_subsonic_title")}</span>
              <button
                class="md-switch"
                data-checked={ui.settings.subsonic_enabled}
                onclick={() =>
                  ui.updateSettings({ subsonic_enabled: !ui.settings.subsonic_enabled })}
                aria-label="Subsonic"
              ></button>
            </div>
            <div class="prov-desc">{t("src_subsonic_desc")}</div>

            {#if ui.settings.subsonic_enabled}
              {#if subConfigured && !subEditing}
                <div class="connected-box">
                  <div class="connected-meta">
                    <span class="ok-note">● {t("src_subsonic_saved")}{subStatus ? ` • ${subStatus}` : ""}</span>
                    <span class="s-sub">{ui.settings.subsonic_url} • {ui.settings.subsonic_username}</span>
                  </div>
                  <div class="connected-actions">
                    <button
                      class="btn-soft"
                      onclick={() => {
                        subUrl = ui.settings.subsonic_url;
                        subUser = ui.settings.subsonic_username;
                        subLabel = ui.settings.subsonic_label || t("tab_server");
                        subError = null;
                        subEditing = true;
                      }}
                    >
                      {t("edit")}
                    </button>
                    <button class="btn-soft" onclick={disconnectSubsonic}>{t("disconnect")}</button>
                  </div>
                </div>
              {:else}
                <div class="prov-form">
                  <div class="form-row-2">
                    <input type="text" class="text-input" bind:value={subUrl} placeholder="{t('src_subsonic_url')} (https://...)" />
                    <input type="text" class="text-input" bind:value={subLabel} placeholder={t("src_subsonic_label")} />
                  </div>
                  <div class="form-row-2">
                    <input type="text" class="text-input" bind:value={subUser} placeholder={t("src_subsonic_user")} />
                    <input
                      type="password"
                      class="text-input"
                      bind:value={subPass}
                      placeholder={subConfigured ? t("src_subsonic_pass_keep") : t("src_subsonic_pass")}
                    />
                  </div>
                  <div class="form-actions">
                    <button class="btn-accent" onclick={saveSubsonic} disabled={subBusy}>
                      {subBusy ? "..." : t("src_subsonic_test")}
                    </button>
                    {#if subEditing && subConfigured}
                      <button
                        class="btn-soft"
                        onclick={() => {
                          subEditing = false;
                          subError = null;
                          subPass = "";
                        }}
                      >
                        {t("cancel")}
                      </button>
                    {/if}
                    {#if subError}<span class="err-note" style="margin:0;">{subError}</span>{/if}
                  </div>
                </div>
              {/if}
            {/if}
          </div>

          <!-- Discord Rich Presence -->
          <div class="prov-card">
            <div class="prov-top">
              <span class="prov-name">{t("src_discord_title")}</span>
              <button
                class="md-switch"
                data-checked={ui.settings.discord_enabled}
                onclick={toggleDiscord}
                aria-label="Discord"
              ></button>
            </div>
            <div class="prov-desc">{t("src_discord_desc")}</div>
          </div>

          <!-- ListenBrainz -->
          <div class="prov-card">
            <div class="prov-top">
              <span class="prov-name">{t("src_lb_title")}</span>
              {#if lbStatus?.connected}
                <span class="prov-badge active">{lbStatus.username}</span>
              {:else}
                <button
                  class="md-switch"
                  data-checked={ui.settings.listenbrainz_enabled}
                  onclick={() =>
                    ui.updateSettings({
                      listenbrainz_enabled: !ui.settings.listenbrainz_enabled,
                    })}
                  aria-label="ListenBrainz"
                ></button>
              {/if}
            </div>
            <div class="prov-desc">{t("src_lb_desc")}</div>

            {#if lbStatus?.connected}
              <div class="connected-box">
                <div class="connected-meta">
                  <span class="ok-note">● {t("src_lb_connected")}: {lbStatus.username}</span>
                  <span class="s-sub">
                    {#if lbStatus.scrobble_count > 0}
                      {t("src_lb_sent")}: {lbStatus.scrobble_count}{lbStatus.last_scrobble ? ` • ${lbStatus.last_scrobble}` : ""}
                    {:else if lbStatus.last_now_playing}
                      {t("src_lb_now")}: {lbStatus.last_now_playing}
                    {:else}
                      {t("src_lb_waiting")}
                    {/if}
                  </span>
                  {#if lbStatus.last_error}
                    <span class="err-note" style="margin:2px 0 0;">{lbStatus.last_error}</span>
                  {/if}
                </div>
                <div class="connected-actions">
                  <button
                    class="icon-btn"
                    onclick={refreshListenBrainzStatus}
                    title={t("rescan")}
                  >
                    <Icon name="refresh" size={16} />
                  </button>
                  <button class="btn-soft" onclick={disconnectListenBrainz}>
                    {t("disconnect")}
                  </button>
                </div>
              </div>
            {:else if ui.settings.listenbrainz_enabled}
              <div class="prov-form">
                <div style="display:flex;gap:8px;">
                  <input
                    type="password"
                    class="text-input"
                    bind:value={lbToken}
                    placeholder={t("src_lb_token")}
                  />
                  <button class="btn-accent" onclick={connectListenBrainz} disabled={lbBusy}>
                    {lbBusy ? "..." : t("connect")}
                  </button>
                </div>
                {#if lbError}<span class="err-note" style="margin:0;">{lbError}</span>{/if}
              </div>
            {/if}
          </div>

          <!-- Last.fm Scrobbler -->
          <div class="prov-card">
            <div class="prov-top">
              <span class="prov-name">{t("src_lastfm_title")}</span>
              {#if lfmStatus?.connected}
                <span class="prov-badge active">{lfmStatus.username}</span>
              {:else}
                <button
                  class="md-switch"
                  data-checked={ui.settings.lastfm_enabled}
                  onclick={() => ui.updateSettings({ lastfm_enabled: !ui.settings.lastfm_enabled })}
                  aria-label="Last.fm"
                ></button>
              {/if}
            </div>
            <div class="prov-desc">{t("src_lastfm_desc")}</div>

            {#if lfmStatus?.connected}
              <div class="prov-form">
                <div class="form-actions">
                  <span class="ok-note">{t("src_lastfm_connected")}: {lfmStatus.username}</span>
                  <button class="btn-soft" onclick={logoutLastFm}>{t("src_lastfm_logout")}</button>
                </div>
              </div>
            {:else if ui.settings.lastfm_enabled}
              <div class="prov-form">
                <div class="form-row-2">
                  <input type="text" class="text-input" bind:value={lfmApiKey} placeholder={t("src_lastfm_api_key")} />
                  <input type="password" class="text-input" bind:value={lfmApiSecret} placeholder={t("src_lastfm_api_secret")} />
                </div>
                <div class="form-row-2">
                  <input type="text" class="text-input" bind:value={lfmUser} placeholder={t("src_lastfm_user")} />
                  <input type="password" class="text-input" bind:value={lfmPass} placeholder={t("src_lastfm_pass")} />
                </div>
                <div class="form-actions">
                  <button class="btn-accent" onclick={loginLastFm} disabled={lfmBusy}>
                    {lfmBusy ? "..." : t("src_lastfm_login")}
                  </button>
                  {#if lfmError}<span class="err-note" style="margin:0;">{lfmError}</span>{/if}
                </div>
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.48);
    backdrop-filter: blur(4px);
    z-index: 80;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .modal {
    width: 620px;
    max-width: 100%;
    max-height: 88vh;
    background: var(--surface-popover);
    color: var(--text-primary);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-3);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .m-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 16px 20px 12px 24px;
  }

  .m-header h2 {
    margin: 0;
    font-size: 19px;
    font-weight: 600;
  }

  .m-tabs {
    display: flex;
    gap: 20px;
    padding: 0 24px;
    border-bottom: 1px solid var(--border);
  }

  .m-tabs button {
    padding: 8px 0 10px;
    font-size: 13.5px;
    color: var(--text-secondary);
    border-bottom: 2px solid transparent;
  }

  .m-tabs button.active {
    color: var(--accent);
    font-weight: 600;
    border-bottom-color: var(--accent);
  }

  .m-body {
    padding: 18px 24px 20px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .row-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-weight: 500;
  }

  .btn-accent {
    gap: 6px;
    height: 34px;
    padding: 0 14px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: #fff;
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .btn-soft {
    gap: 6px;
    height: 34px;
    padding: 0 14px;
    border-radius: var(--radius-pill);
    background: var(--bg-subtle);
    color: var(--text-primary);
    font-size: 13px;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .folder-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .folder-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 9px 13px;
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    gap: 10px;
  }

  .f-path {
    font-family: var(--font-mono);
    font-size: 12.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 1px 0;
  }

  .setting-row.col {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }

  .setting-row select {
    height: 34px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-subtle);
    color: var(--text-primary);
    font-size: 13px;
  }

  .setting-row select option {
    background: var(--surface-popover);
    color: var(--text-primary);
  }

  .s-title {
    font-size: 13.5px;
    font-weight: 500;
  }

  .s-sub {
    font-size: 12px;
    color: var(--text-secondary);
    margin-top: 2px;
    line-height: 1.35;
  }

  .seg {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    background: var(--bg-subtle);
    padding: 3px;
    border-radius: var(--radius-sm);
    gap: 2px;
  }

  .seg.two {
    grid-template-columns: repeat(2, 1fr);
  }

  .seg.four {
    grid-template-columns: repeat(4, 1fr);
  }

  .seg button {
    height: 30px;
    padding: 0 10px;
    border-radius: 3px;
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .seg button.active {
    background: var(--accent);
    color: #fff;
    font-weight: 500;
  }

  .text-input {
    flex: 1;
    height: 34px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-strong);
    background: var(--bg-subtle);
    font-size: 13px;
  }

  .err-note {
    margin-top: 8px;
    font-size: 12px;
    color: #e53935;
  }

  .board-tags {
    margin-top: 12px;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .board-tag {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 3px 8px;
    border-radius: var(--radius-pill);
    background: var(--bg-subtle);
    color: var(--text-secondary);
    font-size: 12.5px;
  }

  .board-tag.active {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .tag-pick {
    color: inherit;
    font: inherit;
    padding: 2px 3px;
  }

  .tag-rm {
    color: inherit;
    opacity: 0.65;
    font-size: 14px;
    line-height: 1;
    padding: 0 2px;
  }

  .tag-rm:hover {
    opacity: 1;
  }

  .wh-grid {
    margin-top: 12px;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }

  .wh-thumb {
    aspect-ratio: 16 / 9;
    padding: 0;
    border-radius: var(--radius-sm);
    overflow: hidden;
    border: 2px solid transparent;
    background: var(--bg-subtle);
  }

  .wh-thumb.active {
    border-color: var(--accent);
  }

  .wh-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .muted-note {
    font-size: 13px;
    color: var(--text-secondary);
  }

  .provider-list {
    display: flex;
    flex-direction: column;
    gap: 11px;
  }

  .prov-card {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .prov-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .prov-name {
    font-weight: 600;
    font-size: 13.5px;
  }

  .prov-badge {
    font-size: 11px;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    color: var(--text-secondary);
    font-weight: 600;
  }

  .prov-badge.active {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .prov-desc {
    font-size: 12px;
    color: var(--text-secondary);
    margin-top: 4px;
  }

  .prov-form {
    margin-top: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .form-row-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  .form-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .ok-note {
    font-size: 12px;
    color: #2e9e5b;
    font-weight: 500;
  }

  .connected-box {
    margin-top: 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 9px 12px;
    border-radius: var(--radius-sm);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
  }

  .connected-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .connected-meta .s-sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .connected-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .tab-update-dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    margin-left: 5px;
    vertical-align: middle;
  }

  .prov-badge.accent-solid {
    background: var(--accent);
    color: #fff;
  }

  .update-card {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .release-notes {
    margin-top: 8px;
    max-height: 110px;
    overflow-y: auto;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-secondary);
    white-space: pre-wrap;
  }

  .update-progress {
    margin-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .update-progress-meta {
    display: flex;
    justify-content: space-between;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .update-progress-track {
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-active);
    overflow: hidden;
  }

  .update-progress-fill {
    height: 100%;
    border-radius: var(--radius-pill);
    background: var(--accent);
    transition: width 120ms linear;
  }

  .update-actions {
    margin-top: 10px;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
