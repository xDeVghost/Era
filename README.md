<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="Era" width="88" />

# Era

<p>Лёгкий и быстрый Hi-Fi музыкальный плеер для Windows и Linux — для чистого звука.</p>

<p>
  <a href="README.en.md"><img src="https://img.shields.io/badge/-English-6b7280?style=flat" alt="English" /></a>
  <a href="#era"><img src="https://img.shields.io/badge/-%D0%A0%D1%83%D1%81%D1%81%D0%BA%D0%B8%D0%B9-1f2937?style=flat" alt="Русский" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/xDeVghost/Era/releases/latest"><img src="https://img.shields.io/github/v/release/xDeVghost/Era?style=flat&color=f57c00&labelColor=27272a&label=release" alt="Актуальный релиз" /></a>
  <a href="https://github.com/xDeVghost/Era/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/xDeVghost/Era/ci.yml?branch=main&style=flat&labelColor=27272a&label=CI" alt="Статус CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-374151?style=flat&labelColor=27272a" alt="MIT License" /></a>
  <a href="#возможности"><img src="https://img.shields.io/badge/-Rust%20%C2%B7%20Tauri%20%C2%B7%20Svelte-27272a?style=flat" alt="Стек: Rust, Tauri, Svelte" /></a>
</p>

<p>
  <a href="https://github.com/xDeVghost/Era/releases/latest/download/Era-windows-x64-setup.exe"><img src="https://img.shields.io/badge/%D0%A1%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C%20%D0%B4%D0%BB%D1%8F%20Windows-x64%20Setup-f57c00?style=for-the-badge&labelColor=27272a" alt="Скачать для Windows" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/xDeVghost/Era/releases/latest/download/Era-linux-amd64.AppImage"><img src="https://img.shields.io/badge/%D0%A1%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C%20%D0%B4%D0%BB%D1%8F%20Linux-AppImage-374151?style=for-the-badge&labelColor=27272a" alt="Скачать для Linux" /></a>
</p>

<img src="docs/player.png" alt="Era — плеер" width="100%" />

</div>

---

## Возможности

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Чистый Hi-Fi звук</h3>
      <ul>
        <li><b>WASAPI Exclusive и Bit-Perfect</b> прямой вывод на ЦАП в Windows</li>
        <li><b>PipeWire / ALSA</b> нативный аудиовывод в Linux</li>
        <li>10-полосный эквалайзер, ReplayGain, воспроизведение без пауз (Gapless) и плавный Crossfade</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>Атмосферный плеер</h3>
      <ul>
        <li>Анимированный пиксель-арт с реакцией на музыку</li>
        <li>HD-фоны из Wallhaven по тегам</li>
        <li>Синхронизированные тексты с перемоткой по клику и полноэкранный режим</li>
      </ul>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Удобная библиотека</h3>
      <ul>
        <li>Лёгкое нативное приложение (<b>~10 МБ</b> установщик для Windows)</li>
        <li>Светлая и тёмная темы, быстрый поиск и страницы исполнителей</li>
        <li>Плейлисты с перетаскиванием, встроенный редактор тегов, русский и английский язык</li>
      </ul>
    </td>
    <td width="50%" valign="top">
      <h3>Сеть и интеграции</h3>
      <ul>
        <li>Отдельная вкладка <b>Navidrome / Jellyfin / Subsonic</b></li>
        <li>Трансляция <b>DLNA и Chromecast</b> на колонки и телевизоры</li>
        <li>Статус в Discord, скробблинг ListenBrainz и Last.fm, MPRIS2 и управление из трея/панели задач Windows</li>
      </ul>
    </td>
  </tr>
</table>

---

## Библиотека

<div align="center">

<!-- После съёмки заполненной библиотеки можно заменить на <picture> с переключением светлой/тёмной темы GitHub -->
<img src="docs/main.png" alt="Era — главное окно" width="100%" />

</div>

---

## Поддерживаемые форматы

| Тип | Форматы | Особенности |
| :--- | :--- | :--- |
| **Lossless** | `FLAC`, `ALAC`, `WAV`, `AIFF` | Hi-Res аудио, несжатый PCM и потоковое FLAC с Navidrome / Subsonic |
| **Lossy** | `MP3`, `Ogg Vorbis`, `AAC / M4A` | Встроенные теги, обложки, синхронизированные тексты и ReplayGain |

---

## Установка и обновления

| Платформа | Пакет | Установка / запуск |
| :--- | :--- | :--- |
| **Windows** | [`Era-windows-x64-setup.exe`](https://github.com/xDeVghost/Era/releases/latest/download/Era-windows-x64-setup.exe) | Рекомендуемый установщик NSIS (RU / EN) |
| **Windows** | [`Era-windows-x64.msi`](https://github.com/xDeVghost/Era/releases/latest/download/Era-windows-x64.msi) | Альтернативный MSI-пакет |
| **Linux** | [`Era-linux-amd64.AppImage`](https://github.com/xDeVghost/Era/releases/latest/download/Era-linux-amd64.AppImage) | `chmod +x Era-linux-amd64.AppImage && ./Era-linux-amd64.AppImage` |
| **Linux** | [`Era-linux-amd64.deb`](https://github.com/xDeVghost/Era/releases/latest/download/Era-linux-amd64.deb) | `sudo apt install ./Era-linux-amd64.deb` |

Era проверяет и устанавливает обновления напрямую из GitHub Releases с проверкой `SHA-256`: **Настройки → Оформление → Версия и обновления**.

> [!NOTE]
> - **Windows SmartScreen:** установщики пока не подписаны платным сертификатом подписи кода, поэтому при запуске Windows может показать предупреждение — нажмите **Подробнее → Выполнить в любом случае** (целостность файлов проверяется по `SHA256SUMS.txt`).
> - **Брандмауэр Windows (DLNA / Chromecast):** при первом запуске трансляции разрешите `era.exe` доступ к **Частным сетям**.

---

<a id="build-from-source"></a>
<details>
<summary><strong>Сборка из исходников</strong></summary>

<br/>

**Требования:** Node.js 20+ и Rust / Cargo.

```bash
git clone https://github.com/xDeVghost/Era.git
cd Era
npm install
npm run tauri build
```

**Системные пакеты для сборки на Ubuntu / Debian:**

```bash
sudo apt-get update && sudo apt-get install -y \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev patchelf libasound2-dev libdbus-1-dev libssl-dev \
  libgtk-3-dev pkg-config build-essential libxdo-dev
```

</details>

---

## Лицензия

Проект распространяется под лицензией [MIT License](LICENSE).
