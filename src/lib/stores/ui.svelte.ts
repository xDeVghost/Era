import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { t } from "../i18n.svelte";
import type {
  Album,
  AppSettings,
  BiomeId,
  Playlist,
  ProviderInfo,
  Track,
  UpdateCheckResult,
  UpdateInstallResult,
  UpdateProgress,
  WallhavenWallpaper,
} from "../types";

export const BIOME_LIST: { id: Exclude<BiomeId, "auto">; label: string }[] = [
  { id: "sunset-ocean", label: "Красный закат" },
  { id: "night-lantern", label: "Ночной фонарь" },
  { id: "moonlit-coast", label: "Лунный берег" },
  { id: "golden-meadow", label: "Пшеничное поле" },
  { id: "summer-tree", label: "Летний пирс" },
  { id: "night-canal", label: "Ночной канал" },
];

const DEFAULT_WALLHAVEN_TAGS = [
  "pixel art",
  "lofi",
  "cyberpunk",
  "night city",
  "anime landscape",
  "synthwave",
];

const defaultAppSettings: AppSettings = {
  language: "ru",
  minimize_to_tray: false,
  prevent_sleep: true,
  online_lyrics: true,
  sample_track_hidden: false,
  restore_last_track: false,
  theme: "light",
  dynamic_mini_player_tint: true,
  background_mode: "pixelart",
  pixelart_biome: "auto",
  pixelart_tint_to_cover: false,
  pixelart_audio_reactive: true,
  custom_background_path: null,
  wallhaven_query: "pixel art",
  wallhaven_tags: [...DEFAULT_WALLHAVEN_TAGS],
  album_sort_by: "title",
  album_sort_asc: true,
  track_sort_by: "title",
  track_sort_asc: true,
  subsonic_enabled: false,
  subsonic_url: "",
  subsonic_username: "",
  subsonic_label: "Сервер",
  discord_enabled: false,
  discord_client_id: "",
  lastfm_enabled: false,
  lastfm_api_key: "",
  lastfm_username: "",
  listenbrainz_enabled: false,
  listenbrainz_username: "",
};

export type ViewRoute =
  | { kind: "library" }
  | { kind: "album"; id: string; source: "local" | "subsonic"; meta?: Album }
  | { kind: "playlist"; id: string; source: "local" | "subsonic"; meta?: Playlist }
  | { kind: "artist"; name: string };

export type ContextMenuItem =
  | { kind: "separator" }
  | {
      kind?: "action";
      label: string;
      icon?: string;
      shortcut?: string;
      disabled?: boolean;
      danger?: boolean;
      action: () => void | Promise<void>;
    };

export interface ContextMenuState {
  x: number;
  y: number;
  items: ContextMenuItem[];
}

class UiStore {
  activeTab = $state<"albums" | "tracks" | "playlists" | "server">("albums");
  route = $state<ViewRoute>({ kind: "library" });
  private history: ViewRoute[] = [];

  get selectedAlbumId(): string | null {
    return this.route.kind === "album" ? this.route.id : null;
  }

  get selectedPlaylistId(): string | null {
    return this.route.kind === "playlist" ? this.route.id : null;
  }

  get selectedArtistName(): string | null {
    return this.route.kind === "artist" ? this.route.name : null;
  }

  nowPlayingOpen = $state(false);
  queueOpen = $state(false);
  audioPanelOpen = $state(false);
  castPanelOpen = $state(false);
  settingsOpen = $state(false);
  lyricsOpen = $state(false);

  tagEditorTrack = $state<Track | null>(null);
  addToPlaylistTracks = $state<Track[] | null>(null);
  contextMenu = $state<ContextMenuState | null>(null);

  openContextMenu(x: number, y: number, items: ContextMenuItem[]) {
    this.contextMenu = { x, y, items };
  }

  closeContextMenu() {
    this.contextMenu = null;
  }

  settings = $state<AppSettings>(defaultAppSettings);
  providers = $state<ProviderInfo[]>([]);

  sceneOffset = $state(0);

  wallhavenItems = $state<WallhavenWallpaper[]>([]);
  wallhavenIndex = $state(0);
  wallhavenLoading = $state(false);
  wallhavenError = $state<string | null>(null);
  wallhavenLoadedQuery = $state<string | null>(null);

  isFullscreen = $state(false);

  appVersion = $state("0.3.2");
  updateInfo = $state<UpdateCheckResult | null>(null);
  updateChecking = $state(false);
  updateInstalling = $state(false);
  updateProgress = $state<UpdateProgress | null>(null);
  updateError = $state<string | null>(null);
  updateInstallNote = $state<string | null>(null);
  private unlistenUpdateProgress: UnlistenFn | null = null;

  toast = $state<string | null>(null);
  private toastTimer: number | null = null;

  get resolvedTheme(): "light" | "dark" {
    if (this.settings.theme === "system") {
      return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
    }
    return this.settings.theme;
  }

  async init() {
    try {
      const [s, p, v] = await Promise.all([
        invoke<AppSettings>("get_app_settings"),
        invoke<ProviderInfo[]>("list_providers"),
        invoke<string>("get_app_version").catch(() => "0.3.2"),
      ]);
      this.appVersion = v;
      this.settings = {
        ...defaultAppSettings,
        ...s,
        wallhaven_tags:
          Array.isArray(s.wallhaven_tags) && s.wallhaven_tags.length > 0
            ? s.wallhaven_tags
            : [...DEFAULT_WALLHAVEN_TAGS],
        wallhaven_query: s.wallhaven_query?.trim() || "pixel art",
      };
      if ((this.settings.background_mode as string) === "pinterest") {
        this.settings.background_mode = "wallhaven";
      }
      this.providers = p;
    } catch (e) {
      console.error("UiStore init failed:", e);
    }
    this.applyTheme();

    window
      .matchMedia("(prefers-color-scheme: dark)")
      .addEventListener("change", () => {
        if (this.settings.theme === "system") this.applyTheme();
      });

    try {
      this.isFullscreen = await getCurrentWindow().isFullscreen();
    } catch {
      // ignore
    }

    if (!this.unlistenUpdateProgress) {
      try {
        this.unlistenUpdateProgress = await listen<UpdateProgress>(
          "updater://progress",
          (event) => {
            this.updateProgress = event.payload;
          }
        );
      } catch {
        // ignore
      }
    }

    if (this.settings.background_mode === "wallhaven") {
      this.loadWallhaven().catch(() => {});
    }

    this.checkForUpdates(true).catch(() => {});
  }

  async checkForUpdates(silent = false) {
    if (this.updateChecking || this.updateInstalling) return;
    this.updateChecking = true;
    if (!silent) {
      this.updateError = null;
      this.updateInstallNote = null;
    }
    try {
      const res = await invoke<UpdateCheckResult>("check_for_updates");
      this.updateInfo = res;
      this.appVersion = res.current_version;
      this.updateError = null;
    } catch (e) {
      if (!silent) {
        this.updateError = String(e);
      }
    } finally {
      this.updateChecking = false;
    }
  }

  async installUpdate() {
    const info = this.updateInfo;
    if (!info || !info.update_available || !info.asset_url || !info.asset_name) return;
    if (this.updateInstalling) return;

    this.updateInstalling = true;
    this.updateError = null;
    this.updateInstallNote = null;
    this.updateProgress = {
      stage: "downloading",
      downloaded_bytes: 0,
      total_bytes: info.asset_size ?? null,
      percent: 0,
      message: null,
    };
    try {
      const res = await invoke<UpdateInstallResult>("install_update", {
        assetUrl: info.asset_url,
        assetName: info.asset_name,
        checksumUrl: info.checksum_url,
      });
      this.updateInstallNote = res.launched
        ? t("update_launched")
        : `${t("update_saved")} ${res.saved_path}`;
    } catch (e) {
      this.updateProgress = null;
      this.updateError = String(e);
    } finally {
      this.updateInstalling = false;
    }
  }

  async openReleasePage() {
    const url = this.updateInfo?.release_url || "https://github.com/xDeVghost/Era/releases";
    try {
      await invoke("open_release_url", { url });
    } catch (e) {
      this.updateError = String(e);
    }
  }

  async toggleFullscreen() {
    const win = getCurrentWindow();
    const cur = await win.isFullscreen();
    const next = !cur;
    await win.setFullscreen(next);
    this.isFullscreen = next;
  }

  applyTheme() {
    document.documentElement.setAttribute("data-theme", this.resolvedTheme);
  }

  async updateSettings(partial: Partial<AppSettings>) {
    this.settings = { ...this.settings, ...partial };
    this.applyTheme();
    if (partial.subsonic_enabled === false && this.activeTab === "server") {
      this.activeTab = "albums";
      this.route = { kind: "library" };
      this.history = [];
    }
    try {
      await invoke("update_app_settings", { settings: this.settings });
    } catch (e) {
      console.error("Failed to save settings:", e);
    }
  }

  async toggleThemeQuick() {
    const next = this.resolvedTheme === "dark" ? "light" : "dark";
    await this.updateSettings({ theme: next });
  }

  private pushRoute(next: ViewRoute) {
    if (this.route.kind !== "library") {
      this.history.push(this.route);
      if (this.history.length > 20) this.history.shift();
    } else {
      this.history = [];
    }
    this.route = next;
    this.nowPlayingOpen = false;
  }

  openAlbum(albumId: string, source: "local" | "subsonic" = "local", meta?: Album) {
    this.pushRoute({ kind: "album", id: albumId, source, meta });
  }

  openPlaylist(playlistId: string, source: "local" | "subsonic" = "local", meta?: Playlist) {
    this.pushRoute({ kind: "playlist", id: playlistId, source, meta });
  }

  openArtist(name: string) {
    const clean = name.trim();
    if (!clean) return;
    this.pushRoute({ kind: "artist", name: clean });
  }

  goBack() {
    const prev = this.history.pop();
    if (prev) {
      this.route = prev;
    } else {
      this.route = { kind: "library" };
    }
  }

  backToLibrary() {
    this.history = [];
    this.route = { kind: "library" };
  }

  switchTab(tab: "albums" | "tracks" | "playlists" | "server") {
    this.activeTab = tab;
    this.history = [];
    this.route = { kind: "library" };
  }

  showToast(message: string) {
    this.toast = message;
    if (this.toastTimer) window.clearTimeout(this.toastTimer);
    this.toastTimer = window.setTimeout(() => {
      this.toast = null;
    }, 2600);
  }

  nextScene() {
    if (this.settings.background_mode === "wallhaven" && this.wallhavenItems.length > 0) {
      this.wallhavenIndex = (this.wallhavenIndex + 1) % this.wallhavenItems.length;
    } else {
      this.sceneOffset += 1;
    }
  }

  prevScene() {
    if (this.settings.background_mode === "wallhaven" && this.wallhavenItems.length > 0) {
      this.wallhavenIndex =
        (this.wallhavenIndex - 1 + this.wallhavenItems.length) % this.wallhavenItems.length;
    } else {
      this.sceneOffset -= 1;
    }
  }

  async pickCustomBackground() {
    const selected = await open({
      multiple: false,
      title: t("pick_bg_title"),
      filters: [{ name: t("images_filter"), extensions: ["png", "jpg", "jpeg", "webp", "gif"] }],
    });
    if (typeof selected === "string" && selected) {
      await this.updateSettings({
        background_mode: "custom",
        custom_background_path: selected,
      });
    }
  }

  async loadWallhaven(
    queryOverride?: string,
    sorting: "toplist" | "random" | "favorites" | "relevance" = "toplist"
  ) {
    const q = (queryOverride ?? this.settings.wallhaven_query).trim() || "pixel art";
    this.wallhavenLoading = true;
    this.wallhavenError = null;
    try {
      const items = await invoke<WallhavenWallpaper[]>("wallhaven_search", {
        query: q,
        sorting,
      });
      this.wallhavenItems = items;
      this.wallhavenIndex = 0;
      this.wallhavenLoadedQuery = q;
      if (q !== this.settings.wallhaven_query) {
        await this.updateSettings({ wallhaven_query: q });
      }
    } catch (e) {
      this.wallhavenError = String(e);
      this.wallhavenLoadedQuery = q;
    } finally {
      this.wallhavenLoading = false;
    }
  }

  async addWallhavenTag(raw: string) {
    const tag = raw.trim().replace(/^#+/, "").trim();
    if (!tag) return;
    const exists = this.settings.wallhaven_tags.some(
      (t) => t.toLowerCase() === tag.toLowerCase()
    );
    const nextTags = exists
      ? [tag, ...this.settings.wallhaven_tags.filter((t) => t.toLowerCase() !== tag.toLowerCase())]
      : [tag, ...this.settings.wallhaven_tags].slice(0, 12);
    await this.updateSettings({ wallhaven_tags: nextTags, wallhaven_query: tag });
    await this.loadWallhaven(tag);
  }

  async removeWallhavenTag(tag: string) {
    if (this.settings.wallhaven_tags.length <= 1) return;
    const wasActive = this.settings.wallhaven_query === tag;
    const nextTags = this.settings.wallhaven_tags.filter((t) => t !== tag);
    const nextQuery = wasActive ? nextTags[0] : this.settings.wallhaven_query;
    await this.updateSettings({ wallhaven_tags: nextTags, wallhaven_query: nextQuery });
    if (wasActive) {
      await this.loadWallhaven(nextQuery);
    }
  }
}

export const ui = new UiStore();
