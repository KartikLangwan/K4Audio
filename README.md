<div align="center">
    <img src="./app/src/main/ic_launcher-playstore.png" width="128" height="128" alt="K4 Audio icon"/>
    <h1>K4 Audio</h1>
    <p><b>Your music. Every screen.</b><br/>A free, ad-free music player for Android and Windows by Kartik Langwan</p>

<a href="https://k4audio.vercel.app/download"><img src="https://img.shields.io/badge/Android-Download%20APK-555555?style=for-the-badge&logo=android&logoColor=white" alt="Download for Android"/></a>
<a href="https://k4audio.vercel.app/download/windows"><img src="https://img.shields.io/badge/Windows-Download%20installer-555555?style=for-the-badge&logo=windows&logoColor=white" alt="Download for Windows"/></a>
<a href="https://github.com/KartikLangwan/K4Audio/releases"><img src="https://img.shields.io/badge/All%20releases-555?style=for-the-badge&logo=github" alt="All releases"/></a>

<p>
<img src="https://img.shields.io/badge/Android-7.0%2B-3DDC84?logo=android&logoColor=white" alt="Android 7.0+"/>
<img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20(64--bit)-0078D4?logo=windows&logoColor=white" alt="Windows 10 and 11"/>
<img src="https://img.shields.io/badge/Kotlin-Compose-7F52FF?logo=kotlin&logoColor=white" alt="Kotlin, Compose"/>
<img src="https://img.shields.io/badge/ads-none-success" alt="No ads"/>
</p>

<p><a href="https://k4audio.vercel.app">k4audio.vercel.app</a> · <a href="https://www.instagram.com/K4RTIK.nvm/">Instagram: K4RTIK.nvm</a> · <a href="https://kartiklangwan.vercel.app">kartiklangwan.vercel.app</a></p>
</div>

---

## Download

Published downloads are in this repository's [**Releases**](https://github.com/KartikLangwan/K4Audio/releases) and on [k4audio.vercel.app](https://k4audio.vercel.app). For the local Windows Rust build, see the [build guide](docs/BUILD-AND-RUN.md) and [port audit](docs/compare/TAURI-PORT-AUDIT-2026-12-15.md).

| | Android | Windows |
| --- | --- | --- |
| **File** | [K4Audio-v2.14.30-RELEASE.apk](https://github.com/KartikLangwan/K4Audio/releases/download/v2.14.30/K4Audio-v2.14.30-RELEASE.apk) | [K4Audio-Setup-2.14.30.exe](https://github.com/KartikLangwan/K4Audio/releases/download/v2.14.30/K4Audio-Setup-2.14.30.exe) |
| **Requires** | Android 7.0+, 64-bit ARM (arm64-v8a) | Windows 10 / 11, 64-bit, WebView2 (built into Windows 11) |
| **Size** | 27.8 MB | 54.1 MB |
| **SHA-256** | `5CEC4EA1A02851A7B5ADF1147B2ACDBF859499F625A168E21A6761A8DB409A3F` | `C26D9E26E70F499A0A789C52B311636F2AE778C07E0A0817D6FB18158C146B07` |

Android and Windows always share one version number: both are 2.14.30. Install the file over your current app; your library, likes, downloads and history stay. The Windows app is now the lighter Rust build: it installs next to the older Windows app and imports its library on first start (you can uninstall the old one afterwards). Libraries backed up from 2.14.26 need 2.14.26 or newer to restore.

**Android:** open the APK on your phone and allow *Install unknown apps* for your browser when Android asks. Updating from a build signed with a different key? Uninstall that build first.

**Windows:** run the installer (no admin rights needed). It isn't code-signed yet, so on *Windows protected your PC* click **More info → Run anyway**. Later updates: Settings → Check for updates → **Update now**, or run a newer installer; it closes K4 Audio, updates it and keeps your library.

## What's new in 2.14.30

- **A Home that feels new:** Trending now, *New for you* with this year's releases, new albums and singles, and *Jump back in* tiles for what you played last. Quick picks follow your latest song instead of old evergreen lists.
- **Hindi lyrics your way:** read Hindi lyrics as written, in Roman letters (Hinglish, worked out on the device) or as an English meaning. Lyrics button on PC; ⋯ in the lyrics on Android.
- **Search:** a *Browse all* grid (Bollywood, Punjabi, South Indian, pop, moods…), and results keep loading as you scroll.
- **Windows app rebuilt in Rust (Tauri):** about 75–90 MB of memory while it plays from the tray (was 190–220 MB) and around 170 MB with the window open. Hidden windows stop drawing and give memory back.
- **Faster song start:** the YouTube helper updates itself to the official unpacked build, so each lookup starts in ~0.5 s instead of ~2 s.
- **Lighter covers:** rows, cards and the dock load pictures at the size they are shown.
- **Fixes:** the heart is right for the song you were playing when the app reopens, Discover's top card is readable, a restored queue can't pick up an old radio, and a missing audio engine is reported at start. Android: tidier permission note.
- Your library comes across: on first start the Windows app imports the library from the older Windows app.

## 2.14.30 in numbers (Windows)

Measured on the same PC with the same songs (whole app, including its WebView), 2.14.27 → 2.14.30:

| | 2.14.27 | 2.14.30 |
| --- | --- | --- |
| Installer | 116.2 MB | **54.1 MB** |
| Memory, playing from the tray | 190–220 MB | **72–92 MB** |
| Memory, playing with the window open | 199–222 MB | **~170 MB** |
| YouTube lookup start-up | ~2.2 s | **~0.5 s** |
| Picture pixels decoded for one screen of songs | 6.07 M | **0.49 M** |
| CPU while hidden in the tray | drawing kept running | **~2 % of one core, GPU idle** |

Android 2.14.30 is 27.8 MB and installs over 2.14.27.

## Earlier: what's new in 2.14.27

- **Android:** an A-B loop in the player (tap A, tap B, tap again to clear), cover fallbacks, a steadier shutdown of the player service, notifications that alert once, and safer JioSaavn stream links.

- **Re-issued on 2026-12-10 (again):** the song menu (⋯ and right-click) and drag-to-reorder are back in the player's Up next and Recent lists, and Recently played on Home has a ⋯ menu.  this installer replaces the first 2.14.27 build under the same number. If you already have 2.14.27, run the installer again: it isn't offered as an update, and your library stays.
- **GPU drawing by default:** the app draws with the graphics card and switches to the CPU automatically if needed. To turn it off, use Settings → Appearance → Performance → Hardware acceleration, or start the app with `--software`.
- **Music island:** a capsule at the top middle of the screen. Point at it for the song, controls, progress and lyrics. It folds away when the pointer leaves.
- **Windows media session:** the volume flyout, media keys and now-playing apps show the title, artist, cover and timeline.
- **New look:** liquid-glass panels, rounded covers and a redesigned full player.
- **Colour schemes:** 11 built-in colour schemes, plus import of Spicetify `color.ini` files.
- **Your look, your way:** settings for typeface, interface size, corner roundness, glass strength, compact rows and a custom accent.
- **Keyboard shortcuts:** Left/Right seek, Up/Down volume, M mute, S shuffle, R repeat, L like, and B for A-B loop.
- **Music island fixed:** it starts reliably again, opens on hover over a larger capsule, draws once per frame instead of twice and has no memory leak.
- **Fixed:** the app no longer crashes when the audio engine fails to start, likes no longer need two clicks, and the colour no longer flashes between songs. On Windows, retrying an interrupted download starts the file again.
- **Playback no longer waits forever** when only YouTube is unreachable.
- **Partly downloaded songs** are never cached as complete.
- **Safer update check** and smaller stability fixes.

## Earlier: what's new in 2.14.26 (Android and Windows)

- **Picks up where you left off:** close the app while a song is playing and open it again: the same song carries on from the same moment. A paused song comes back paused and ready, so Play is instant. (Settings → Player on Android, Settings on PC.)
- **Waits for the connection:** when the internet drops, the player says *Waiting for connection* and carries on by itself once you're back online. Songs are no longer switched to JioSaavn just because the connection dropped.
- **Lighter on mobile data:** the phone reads two minutes ahead and saves only the start of the next song on mobile data. Next on the last song carries on with similar songs.
- **Fixed:** the app could come back on the wrong song after being closed, and changing the streaming quality could switch a song to JioSaavn.
- **Songs start much faster:** about 1 second on PC and under 2 seconds on Android in testing. Most songs no longer wait for the YouTube helper.
- **Skipping to any part of a song works:** playback picks up again in under a second, even right after a song starts. Songs no longer stop at about 0:30.
- **Downloads finish in seconds,** including a song you have played or are playing right now.
- **Long songs and mixes no longer crawl:** a 3-hour mix now seeks in under a second.
- **Songs no longer end early:** fixed a rare bug that could cut a song short.
- **Downloads shows only songs you downloaded,** and a song you have only played can now be downloaded properly.
- **Lighter again:** about 40% less memory on Android, the next song is saved ahead only on Wi-Fi, and the PC no longer fetches a song twice.
- **Shared YouTube links** now play similar songs after them instead of repeating one song.

- **Much lighter on PC:** the app now uses about 270 MB of memory instead of 470 MB (software drawing, a small garbage collector and capped caches), and the phone app starts its YouTube helper only when a song needs it. Unused code and libraries were removed.
- **Updates without hunting:** the PC app checks at start and offers the new installer (Settings has the same button); the phone shows a card on Home and a *Check for updates* button in Settings that opens the APK download.
- **Phone to PC transfer you can scan:** the QR code is shorter and larger (it was too dense for some cameras), the PC has **New QR code**, **Copy code** and **Disconnect**, and the phone has *Enter the code instead* if a camera cannot read the screen.
- **Discord status finds Discord:** if Discord opens after K4 Audio, the status starts by itself within a few seconds.
- **K4 Audio:** the app was called K4 Music. New name, new logo and a black-and-white minimal theme on phone and PC. Installing over the old app keeps your library, likes, playlists and downloads; on PC your old `K4 Music` data folder is moved to `K4 Audio` on first start.
- **A music folder you can see:** `Music\K4 Audio` on the PC is created automatically; on the phone it is `Music › K4 Audio`. Songs you drop in appear under *Library → Local*, and an **Open music folder** button is in the Local tab (and PC Settings).
- **Time-aware greeting:** Home now says Good morning / afternoon / evening / night (it said "Good evening" in the middle of the night).
- **Phone → PC transfer sends every playlist** (YouTube and Spotify imports too), not only liked songs.
- **Downloads:** fewer parallel downloads on the phone, and the PC retries YouTube with other clients when it asks if you are a bot (plus an optional browser sign-in in Settings → Player).

- **Lighter:** the Android app is a quarter smaller (28 MB) and uses far less memory for artwork; the PC app hands unused memory back to Windows while it plays in the background, and redraws much less while a song plays.
- **More reliable:** safer library backup and restore, downloads that can be cancelled and retried, saved lyrics and play counts that are never lost, and playback that resumes near where it stopped even after a crash.
- **Better sound on Android:** JioSaavn and local songs no longer play much louder than YouTube songs with loudness normalization on.
- **A tidier player on PC:** balanced controls, and like, lyrics, queue, sound output and volume right inside the full-screen player.
- **Polished screens:** clearer buttons and options in Settings, keyboard shortcuts shown as keys, helpful empty Favorites / History / Downloads pages, and a layout that fits small windows.
- **Private by default:** the Discord status is now off until you turn it on.
- **Mini player stays put (Android):** it can no longer be swiped away by accident.
- **The right lyrics:** synced lyrics now match the song that is playing instead of falling back to another song's words.
- **PC fixes:** a second launch brings the window back, Add to playlist → New playlist works, Esc closes menus first, the search box takes typing straight away, and yt-dlp keeps itself up to date every week.
- **Phone → PC transfer:** the PC shows a QR code (Settings → Phone transfer), the phone scans it (Settings → Backup & restore → Send library to PC) and your likes and playlists go straight to the PC over your Wi-Fi, encrypted, with no server in between.

Every fix and how it was verified: [AUDIT.md](docs/AUDIT.md), [AUDIT-2026-10-24.md](docs/AUDIT-2026-10-24.md) and [AUDIT-2026-11-05.md](docs/AUDIT-2026-11-05.md).

## Bring your music across

- **PC:** copy songs into `Music\K4 Audio` (or add any folder in Settings), then press *Scan*.
- **Phone from PC:** plug the phone in with USB, choose *File transfer*, copy the audio files into `Music/K4 Audio` on the phone. They show up in *Library → Local* by themselves.
- **Likes and playlists, phone → PC:** PC *Settings → Phone transfer* shows a QR code; scan it in the phone app (*Settings → Backup & restore → Send library to PC*).

## Features

- 🎵 **Two catalogues, one player:** YouTube Music first, JioSaavn as a second source and automatic fallback
- ⬇️ **Downloads** for offline listening, with streaming quality from *Data saver* to *High*
- 📥 **Playlist import** from Spotify and YouTube Music links
- 🎚️ **Real audio effects:** equalizer with presets and manual bands, bass boost, 3D/surround, wide stage, reverb, loudness normalization
- 🔁 Consistent repeat and shuffle, queue-safe *Play next*, persistent queue
- 🔍 Search songs, albums, artists, videos and playlists; discover by mood and genre
- 🎤 Lyrics, including synchronized lyrics
- 📱 Local music from your device, background playback, Android Auto
- 🎨 Dynamic theme and Material You colours, black-and-white minimal design
- 🔗 Opens YouTube / YouTube Music links (`watch`, `playlist`, `channel`, …)
- 🚫 No ads, no account needed, lightweight

### On Windows

- 🎧 Pick the audio output (Bluetooth, headphones, speakers), even mid-song
- ⌨️ Media keys and Bluetooth headphone buttons work in the background; Previous / Play-Pause / Next under the taskbar thumbnail
- 💬 Discord status: *Playing K4 Audio* with the song and cover, and an icon next to your name in voice channels
- 🪟 Resizable, hideable panels, navigation left or bottom, full screen (F11), system tray
- 🏝️ **Music island:** a capsule at the top middle of the screen. Point at it for the song, controls, progress and lyrics; it folds away when the pointer leaves
- 🎛️ **Windows media session:** the volume flyout, media keys and now-playing apps show the title, artist, cover and timeline
- 🎨 **Colour schemes:** 11 built-in schemes, or import a Spicetify `color.ini`
- ⌨️ **Keyboard shortcuts:** Left/Right seek, Up/Down volume, M mute, S shuffle, R repeat, L like, B for A-B loop
- 🖥️ **GPU drawing:** uses the graphics card by default and falls back to the CPU automatically; turn it off in Settings → Appearance → Performance → Hardware acceleration, or start with `--software`
- 🔄 In-app updates from this repository's releases

## Build from source

Needs JDK 21+ and the Android SDK.

```
gradlew :app:assembleRelease
```

Windows app (Compose Desktop). Put the native tools in `windows/downloads/` first: `mpv/libmpv-2.dll`, `yt-dlp_win.zip`, `qjs-windows-x86_64.exe` and a portable Inno Setup in `innosetup/`. Then:

```
gradlew -p windows packageInstaller
```

The installer lands in `windows/build/installer/`.

The APK lands in `app/build/outputs/apk/release/`. Production release/nightly builds require a private signing keystore. Configure `ANDROID_NIGHTLY_KEYSTORE`, `ANDROID_NIGHTLY_KEYSTORE_ALIAS` and `ANDROID_NIGHTLY_KEYSTORE_PASSWORD` (the existing CI variable names also configure release signing). For local testing, build `:app:assembleDebug`; an intentionally debug-signed release requires `-PallowDevelopmentSigning=true` and must not be distributed as a production release.

For the repeatable verification workflow, run `scripts/verify-release.ps1` with `-PythonCommand` pointing to a Python 3 interpreter and, if needed, `-GradleCommand` pointing to Gradle 9.8.0. Use `-Offline` when dependencies are already cached. The script runs regression tests and lint, builds the release, checks its signature and packaged runtimes, and exports the APK with a SHA256 checksum.

After compiling both platforms, run `python -B scripts/verify-library-parity.py` to check their shared DAO queries, generated table/index/view SQL and Room identity against the committed Android schema. This check reads generated files; run it after fresh platform builds.

## Origin

K4 Audio is a merge of two codebases: [ViTune](https://github.com/25huizengek1/ViTune)
(base: player, providers, UI) and K4 Audio (JioSaavn catalogue, taste engine,
crash-safe downloads, K4 theme). Upstream licenses and attributions are kept
in `LICENSE` and Acknowledgments below.

## Acknowledgments

- [**YouTube-Internal-Clients**](https://github.com/zerodytrash/YouTube-Internal-Clients): A Python
  script that discovers hidden YouTube API clients. Just a research project.
- [**ionicons**](https://github.com/ionic-team/ionicons): Premium hand-crafted icons built by Ionic,
  for Ionic apps and web apps everywhere.
- [**Flaticon: Ilham Fitrotul Hayat**](https://www.flaticon.com/authors/ilham-fitrotul-hayat): the
  app's logo uses a music note icon.

## Disclaimer

This project and its contents are not affiliated with, funded, authorized, endorsed by, or in any
way associated with YouTube, Google LLC or any of its affiliates and subsidiaries.

Any trademark, service mark, trade name, or other intellectual property rights used in this project
are owned by the respective owners.
