<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="Era" width="88" />

# Era

<p>A fast, lightweight Hi-Fi music player for Windows &amp; Linux — built for pure sound.</p>

<p>
  <a href="#era"><img src="https://img.shields.io/badge/-English-1f2937?style=flat" alt="English" /></a>
  <a href="https://github.com/xDeVghost/Era"><img src="https://img.shields.io/badge/-%D0%A0%D1%83%D1%81%D1%81%D0%BA%D0%B8%D0%B9-6b7280?style=flat" alt="Русский" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/xDeVghost/Era/releases/latest"><img src="https://img.shields.io/github/v/release/xDeVghost/Era?style=flat&color=f57c00&labelColor=27272a&label=release" alt="Latest release" /></a>
  <a href="https://github.com/xDeVghost/Era/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/xDeVghost/Era/ci.yml?branch=main&style=flat&labelColor=27272a&label=CI" alt="CI status" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-374151?style=flat&labelColor=27272a" alt="MIT License" /></a>
  <a href="#features"><img src="https://img.shields.io/badge/-Rust%20%C2%B7%20Tauri%20%C2%B7%20Svelte-27272a?style=flat" alt="Stack: Rust, Tauri, Svelte" /></a>
</p>

<p>
  <a href="https://github.com/xDeVghost/Era/releases/latest/download/Era-windows-x64-setup.exe"><img src="https://img.shields.io/badge/Download%20for%20Windows-x64%20Setup-f57c00?style=for-the-badge&labelColor=27272a" alt="Download for Windows" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/xDeVghost/Era/releases/latest/download/Era-linux-amd64.AppImage"><img src="https://img.shields.io/badge/Download%20for%20Linux-AppImage-374151?style=for-the-badge&labelColor=27272a" alt="Download for Linux" /></a>
</p>

<img src="docs/player.png" alt="Era — Now Playing" width="100%" />

</div>

---

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Pure Hi-Fi Audio</h3>
      <ul>
        <li><b>WASAPI Exclusive &amp; Bit-Perfect</b> direct DAC output on Windows</li>
        <li><b>PipeWire / ALSA</b> native audio backend on Linux</li>
        <li>10-band equalizer, ReplayGain, Gapless playback, and smooth Crossfade</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>Atmospheric Now Playing</h3>
      <ul>
        <li>Audio-reactive animated pixel-art scenes</li>
        <li>Wallhaven HD wallpapers matched by tags</li>
        <li>Synced lyrics with click-to-seek and true full-window mode</li>
      </ul>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Fast &amp; Clean Library</h3>
      <ul>
        <li>Lightweight native app (<b>~10 MB</b> Windows installer)</li>
        <li>Light &amp; dark themes, instant search, and artist pages</li>
        <li>Drag-and-drop playlists, built-in tag editor, English &amp; Russian UI</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>Network &amp; Integrations</h3>
      <ul>
        <li>Dedicated <b>Navidrome / Jellyfin / Subsonic</b> tab</li>
        <li><b>DLNA &amp; Chromecast</b> casting to speakers and TVs</li>
        <li>Discord Rich Presence, ListenBrainz &amp; Last.fm scrobbling, MPRIS2, and Windows tray/taskbar controls</li>
      </ul>
    </td>
  </tr>
</table>

---

## Library

<div align="center">

<!-- Can be upgraded to a <picture> dark/light theme switcher once populated library screenshots are captured -->
<img src="docs/main.png" alt="Era — Library" width="100%" />

</div>

---

## Supported Formats

| Type | Formats | Notes |
| :--- | :--- | :--- |
| **Lossless** | `FLAC`, `ALAC`, `WAV`, `AIFF` | Hi-Res audio, uncompressed PCM, and FLAC streaming from Navidrome / Subsonic |
| **Lossy** | `MP3`, `Ogg Vorbis`, `AAC / M4A` | Embedded tags, cover art, synced lyrics, and ReplayGain |

---

## Installation & Updates

| Platform | Package | Install / Run |
| :--- | :--- | :--- |
| **Windows** | [`Era-windows-x64-setup.exe`](https://github.com/xDeVghost/Era/releases/latest/download/Era-windows-x64-setup.exe) | Recommended NSIS installer (EN / RU) |
| **Windows** | [`Era-windows-x64.msi`](https://github.com/xDeVghost/Era/releases/latest/download/Era-windows-x64.msi) | Alternative MSI package |
| **Linux** | [`Era-linux-amd64.AppImage`](https://github.com/xDeVghost/Era/releases/latest/download/Era-linux-amd64.AppImage) | `chmod +x Era-linux-amd64.AppImage && ./Era-linux-amd64.AppImage` |
| **Linux** | [`Era-linux-amd64.deb`](https://github.com/xDeVghost/Era/releases/latest/download/Era-linux-amd64.deb) | `sudo apt install ./Era-linux-amd64.deb` |

Era checks for and installs updates directly from GitHub Releases with SHA-256 verification: **Settings → Appearance → Version & Updates**.

> [!NOTE]
> - **Windows SmartScreen:** installers are not yet signed with a paid code-signing certificate, so Windows may display a SmartScreen prompt — click **More info → Run anyway** (integrity can be verified against `SHA256SUMS.txt`).
> - **Windows Firewall (DLNA / Chromecast):** when casting for the first time, allow `era.exe` access to **Private networks**.

---

<a id="build-from-source"></a>
<details>
<summary><strong>Build from Source</strong></summary>

<br/>

**Prerequisites:** Node.js 20+ and Rust / Cargo.

```bash
git clone https://github.com/xDeVghost/Era.git
cd Era
npm install
npm run tauri build
```

**System packages required on Ubuntu / Debian:**

```bash
sudo apt-get update && sudo apt-get install -y \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev patchelf libasound2-dev libdbus-1-dev libssl-dev \
  libgtk-3-dev pkg-config build-essential libxdo-dev
```

</details>

---

## License

Licensed under the [MIT License](LICENSE).
