import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { t } from "../i18n.svelte";
import type { Album, AppSettings, Playlist, ScanProgress, TagUpdate, Track } from "../types";
import { ui } from "./ui.svelte";

class LibraryStore {
  folders = $state<string[]>([]);
  albums = $state<Album[]>([]);
  tracks = $state<Track[]>([]);
  playlists = $state<Playlist[]>([]);
  searchQuery = $state("");
  searchResults = $state<Track[] | null>(null);
  albumSortBy = $state<"title" | "artist" | "year" | "date_added">("title");
  albumSortAsc = $state(true);
  trackSortBy = $state<"title" | "artist" | "album" | "year" | "date_added" | "duration">("title");
  trackSortAsc = $state(true);
  scanProgress = $state<ScanProgress>({
    scanning: false,
    scanned: 0,
    total: 0,
    current_file: "",
  });

  syncSortFromSettings(s: AppSettings) {
    this.albumSortBy = s.album_sort_by ?? "title";
    this.albumSortAsc = s.album_sort_asc ?? true;
    this.trackSortBy = s.track_sort_by ?? "title";
    this.trackSortAsc = s.track_sort_asc ?? true;
  }

  async init() {
    await listen<ScanProgress>("library://scan-progress", (e) => {
      this.scanProgress = e.payload;
    });
    await listen("library://updated", async () => {
      await this.refreshAll();
    });
    await this.refreshAll();
  }

  async refreshAll() {
    try {
      const [folders, albums, tracks, playlists] = await Promise.all([
        invoke<string[]>("get_music_folders"),
        invoke<Album[]>("get_albums", {
          sortBy: this.albumSortBy,
          ascending: this.albumSortAsc,
        }),
        invoke<Track[]>("get_tracks", {
          sortBy: this.trackSortBy,
          ascending: this.trackSortAsc,
        }),
        invoke<Playlist[]>("get_playlists"),
      ]);
      this.folders = folders;
      this.albums = albums;
      this.tracks = tracks;
      this.playlists = playlists;
    } catch (e) {
      console.error("Library refresh error:", e);
    }
  }

  async refreshAlbums() {
    this.albums = await invoke<Album[]>("get_albums", {
      sortBy: this.albumSortBy,
      ascending: this.albumSortAsc,
    });
  }

  async refreshTracks() {
    this.tracks = await invoke<Track[]>("get_tracks", {
      sortBy: this.trackSortBy,
      ascending: this.trackSortAsc,
    });
  }

  async refreshPlaylists() {
    this.playlists = await invoke<Playlist[]>("get_playlists");
  }

  async pickAndAddFolder() {
    const selected = await open({
      directory: true,
      multiple: false,
      title: t("add_folder_title"),
    });
    if (typeof selected === "string" && selected.length > 0) {
      await invoke("add_music_folder", { path: selected });
      this.folders = await invoke<string[]>("get_music_folders");
    }
  }

  async removeFolder(path: string) {
    await invoke("remove_music_folder", { path });
    this.folders = await invoke<string[]>("get_music_folders");
  }

  get hasSampleTrack(): boolean {
    return this.tracks.some((t) => t.provider_id === "sample");
  }

  async rescan() {
    await invoke("scan_library");
  }

  async hideSampleTrack() {
    await invoke("hide_sample_track");
    ui.settings = { ...ui.settings, sample_track_hidden: true };
    await Promise.all([this.refreshAlbums(), this.refreshTracks(), this.refreshPlaylists()]);
    const route = ui.route;
    if (
      route.kind === "album" &&
      route.source === "local" &&
      !this.albums.some((a) => a.id === route.id)
    ) {
      ui.backToLibrary();
    } else if (route.kind === "artist" && this.tracks.length === 0) {
      ui.backToLibrary();
    }
    ui.showToast(t("sample_hidden_toast"));
  }

  async restoreSampleTrack() {
    await invoke("restore_sample_track");
    ui.settings = { ...ui.settings, sample_track_hidden: false };
    await Promise.all([this.refreshAlbums(), this.refreshTracks()]);
  }

  async setSearch(q: string) {
    this.searchQuery = q;
    if (!q.trim()) {
      this.searchResults = null;
      return;
    }
    this.searchResults = await invoke<Track[]>("search_library", { query: q });
  }

  async getAlbumTracks(albumId: string): Promise<Track[]> {
    return invoke<Track[]>("get_album_tracks", { albumId });
  }

  async createPlaylist(name: string): Promise<Playlist> {
    const pl = await invoke<Playlist>("create_playlist", { name });
    await this.refreshPlaylists();
    return pl;
  }

  async renamePlaylist(id: string, name: string) {
    await invoke("rename_playlist", { id, name });
    await this.refreshPlaylists();
  }

  async deletePlaylist(id: string) {
    await invoke("delete_playlist", { id });
    await this.refreshPlaylists();
  }

  async getPlaylistTracks(playlistId: string): Promise<Track[]> {
    return invoke<Track[]>("get_playlist_tracks", { playlistId });
  }

  async addToPlaylist(playlistId: string, trackIds: string[]) {
    await invoke("add_to_playlist", { playlistId, trackIds });
    await this.refreshPlaylists();
  }

  async removeFromPlaylist(playlistId: string, trackId: string) {
    await invoke("remove_from_playlist", { playlistId, trackId });
    await this.refreshPlaylists();
  }

  async reorderPlaylist(playlistId: string, trackIds: string[]) {
    await invoke("reorder_playlist", { playlistId, trackIds });
  }

  async saveTags(update: TagUpdate): Promise<Track> {
    const updated = await invoke<Track>("update_track_tags", { update });
    await this.refreshAll();
    return updated;
  }
}

export const library = new LibraryStore();
