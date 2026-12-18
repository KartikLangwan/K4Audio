# K4 Audio Windows port audit

The reference is the supplied `K4Audio-main (1).zip`, SHA-256 `b680aa784b6f37f9237ce3c7ea40908a0d4941384315fffe6854435b7b39a091`, version 2.14.27. It contains 86 Windows Kotlin source and test files. All 86 match the extracted reference used for this audit. The companion Kotlin tree in the working checkout differs from the archive in 19 of those files. The Rust/Tauri desktop app is the target of the changes below.

## Findings addressed

| Finding | Effect | Change |
| --- | --- | --- |
| Filtered search stopped after one page | Results available in Kotlin were missing from the port. Background video lookups also consumed requests during song searches. | Songs, Videos, Albums, Artists and Playlists fetch their own page and continuation token. Load more requests the next page, keeps existing results after a failure and de-duplicates results. Each category retains up to 500 results for the current query. |
| Fast search responses could be painted into the previous screen | Keyboard searches could remain on “Searching…” after the response arrived. A pending typing timer could also interrupt navigation. | Requests start after the results host mounts. Query revisions reject stale results. The timer checks the active route before updating it. |
| Player state events copied full queues even when playback did not edit the queue | Pause, buffering and position-adjacent state changes did unnecessary work. Two concurrent state events could also leave the UI briefly showing an older queue. | Event snapshot and send are serialized. The queue is copied only for a new queue version. Timeline, Discord and media-key checks use lightweight status snapshots. |
| A cold-start link could be read before the backend published it | Launching K4 Audio with a link could open the app without opening the link. | Record the argument before creating the UI and let its one-shot read wait for saved-queue restoration. |
| A settings save could fail silently and file replacement could fall back to a direct copy | The UI could report a saved preference while disk still had old data. A failed copy could damage the active file. | Serialize writers, keep the last committed snapshot readable during I/O, report failed settings saves and replace data only from a synced temporary sibling. |
| Local rescans reread every file and repeatedly searched the whole song table | Verification work grew with both scan and library size. | Reuse size and modification-time signatures within the process, index existing rows once per batch and skip the disk write for an unchanged result. A failed metadata lookup marks its folder incomplete for pruning. |
| Kotlin appearance settings could change meaning when reopened | Theme enum case, older imported schemes and motion preferences could be lost or ignored. | Use Kotlin theme enum values on disk, read them case-insensitively in Tauri, adopt legacy imported themes, honor the micro-animation toggle and mirror common appearance aliases on Rust saves. |
| Dark theme inherited black text in several surfaces | Home shortcuts, titles and parts of the player were hard to read. | Set theme text explicitly on the affected surfaces. Home also has a locally bundled 12,950-byte WebP banner while retaining the four existing shortcuts. |

## Feature parity

| Area | Rust port status and evidence |
| --- | --- |
| Search and discovery | Filtered and paged search, suggestions, link opening, Home feeds, Explore, artist/album/playlist pages and related songs are wired. Fixtures and browser tests cover pagination. A native check returned live results in all five tabs, with successful continuations for Songs, Videos, Albums and Playlists. The tested Artists response had no continuation. |
| Player | The port has queue management, repeat and shuffle, seek, resume, timers, A–B looping, radio, audio settings, media-session integration, tray and dock. A generated local WAV exercised the real bridge, scan, decode, seek and pause. Provider streaming, every WASAPI device and human listening remain separate checks. |
| Library | Favorites, playlists, history, downloads, local tags and covers, and old Room library import have Rust paths. The native check created a playlist, exported a backup and confirmed favorites, queue position and settings after restart. A second scan of the unchanged fixture left the library file untouched. The Room schema/DAO gate compares the companion Kotlin apps. Rust owns a JSON store and gets separate migration and persistence tests. |
| Backup and compatibility | Windows reads legacy Room data and Kotlin-shaped queue/settings files. Restore validates and stages Room v30 backups for replacement on restart. Merge remains available as an explicit action. Rust JSON bundles restore immediately. |
| Themes and accessibility | Built-in schemes, custom backgrounds and theme imports are wired. The browser suite exercises keyboard navigation, reduced motion, reduced transparency and theme persistence. Kotlin-era custom theme import is capped to eight in the Rust picker. |
| Windows integrations | The port has single-instance handling, startup registration, tray, Windows media session and taskbar buttons, Discord and an optional music dock. GPU recovery, one-launch software rendering, DWM caption colors and the Kotlin shell identity have native coverage. The Kotlin developer CLI modes remain a gap. |
| Link and transfer services | The archive uses Spotify as a playlist import source. Direct Spotify audio is outside archive parity. The Rust app resolves Spotify songs via other supported catalogues, with preview when available. QR phone transfer, signed installer execution, live provider playback and Discord require independent environment checks. |
| Packaging | The Rust build produces a portable Windows folder and a local NSIS setup. NSIS handoff and download cancellation have fixture coverage. The legacy published installer and the Rust installer use separate release paths. Signed upgrade testing remains open. |

The portable folder is 162,648,878 bytes, including a 120,969,728-byte `libmpv-2.dll`. The executable is 8,285,184 bytes. Runtime improvements reduce work during search, queue updates and local scanning. Package size is dominated by the bundled media engine.

## Verification results

- Rust desktop suite passed 128 tests with one live stream test ignored. The shared Rust core passed all 105 tests, including optional features. Desktop Clippy passed with warnings denied.
- The production UI passed 100 browser smoke checks. The bridge contract matched 98 commands and the palette audit passed 13 themes. Home was rendered and inspected in dark mode at 1280×800 and light mode at 900×600.
- The original Kotlin suite ran 59 tests. It passed 52 and skipped five. The archived visual probe generated static screen captures before its synthetic player failed with a null coroutine scope during the Home playback click. The Authenticode test failed because none of its candidate binaries returned a signer in this environment.
- The optimized Windows executable was rebuilt and exercised from its final portable folder. Five artifact hashes and all 143 bundled native files matched. MinGW reported its existing warning about merging multiple resource manifests.

## Image asset

The Home banner was generated with built-in ImageGen and encoded as WebP. Prompt summary: wide editorial photograph of matte graphite studio headphones, violet and cobalt side lighting, dark graphite space on the left for overlaid text, no branding or typography.

## Follow-up Windows fixes

- Queue and playlist drag handles use pointer capture and support keyboard reordering. Repeat modes have explicit choices, and the dock exposes seek, volume and mute together.
- Song sharing previews the outgoing text or provider link. Sharing a local track omits the file path. Settings includes two generated photo backgrounds and a custom image picker.
- Home and About include Kartik Langwan’s SK anime avatar, portfolio and GitHub profile. Listening activity refreshes after a qualifying play and after clearing history. Recommendations update when their seed changes.
- An isolated native Windows build verified queue drag, explicit repeat switching, automatic track advance, local sharing, dock volume and mute, and a completed mpv listen appearing on Home and disappearing after history was cleared. A local Discord protocol fixture verified retry after a rejected Activity update and the updated portfolio link. The desktop suite passed 129 tests with one live test ignored, and the production UI passed 113 browser checks.

## SQLite restore follow-up

The Rust Settings confirmation promised replacement even though its SQLite path merged. Restore now validates a read-only, transactionally consistent snapshot, stages the data, and lets the user restart or cancel. At startup the owning process publishes the replacement after saving the prior library and placing its restored lyrics. The library selects the matching lyrics file, so interruption before publication leaves the old library and lyrics intact. The old stored library and its lyrics remain available for recovery.

A fixture generated from the archived Room v30 schema passed staging, cancellation, actual Windows app restart, recovery-file comparison and additive merge. The restored data included two playlists with identical names, a liked song, history and saved lyrics. A Rust regression also exercised committed WAL contents, a failed recovery-file write, rejection of an unsupported schema and replay after an interrupted cleanup. The port converts the fields its Windows library uses. Room-only tables and metadata such as the Piped session, queued media blobs and playlist thumbnails remain outside the conversion.

## Graphics startup recovery

The archived Kotlin app falls back to software graphics after an unfinished GPU startup. The Rust app now records GPU startup only after winning the single-instance lock and clears the marker once the main UI renders or the app exits cleanly. A leftover marker makes the next launch use software graphics, turn off the saved acceleration preference and show a notice. The `--software` flag forces software rendering for one launch.

Native tests seeded the startup marker in an isolated profile and verified the notice, the saved preference, marker removal and the actual WebView2 browser arguments. Separate runs verified the manual flag preserved the preference and a normal launch still allowed GPU acceleration. The simulated interruption covered the recovery path without inducing a driver crash.

## Open verification and port gaps

| Area | What still needs evidence or implementation |
| --- | --- |
| Distribution and updates | The updater now selects the matching NSIS x64 asset for a registered installation, supports download cancellation and hands off through clean shutdown. A signed release upgrade, actual relaunch and uninstall still need end-to-end verification. |
| Desktop shell | The process and the installed Start menu and desktop shortcuts now use the Kotlin AppUserModelID. Silent install, update and uninstall passed with an isolated installer identity. Verify existing taskbar pins in Explorer and the interactive installer finish page. |
| Data and features | JSON backups carry saved lyrics and the Rust app can export a Room v30 backup accepted by the original Windows Kotlin app. Restore rolls back failed writes and has startup recovery. Live changes remain in each app’s own library. Older Room backups, Room-only fields and running both desktop versions on the same profile remain migration gaps. |
| External integrations | Live Discord presence, provider audio, and Android-to-Windows QR transfer need end-to-end evidence. The local Discord protocol fixture and provider parser fixtures cover only their isolated paths. |

## Windows update handoff

The updater now matches the displayed version to the published NSIS x64 filename and its exact GitHub release URL. Portable copies and Kotlin-only releases route to the release page. Downloads check the published size and SHA-256 before moving out of staging. Windows signature validation rejects invalid signatures. A signed installation still requires a matching signer. The user can cancel an in-progress download without leaving a partial file.

The app requests normal shutdown after starting NSIS in update mode. The installer waits for that process to exit before checking for running apps or replacing files. A native NSIS fixture exercised the wait with a running process and with one that had already exited. [Tauri NSIS update mode](https://v2.tauri.app/release/tauri-bundler/v2.0.1-beta.15/) · [Microsoft Authenticode signature status](https://learn.microsoft.com/en-us/dotnet/api/system.management.automation.signaturestatus)

## Windows shell identity and appearance

The process adopts the original Kotlin `KartikLangwan.K4Audio` shell identity before the main window opens. The installer repairs Start menu and desktop shortcuts whose targets match its own executable. The Tauri identifier still identifies private app data and single-instance state. A shell property read after an isolated install, and again after updating a fixture with the former shortcut identity, verified both shortcut IDs and both executable targets. The finish-page callback also created a correctly identified desktop shortcut when called from a separate fixture. The fixture uninstaller removed its executable, shortcuts and registration. [Microsoft AppUserModelID guidance](https://learn.microsoft.com/en-us/windows/desktop/shell/appids)

The native caption follows the same colors as the app. A Windows run verified that DWM accepted the border, caption and text colors for all 13 built-in palettes and a real imported `color.ini`. An emulated forced-colors change reset all three native overrides. Dark and light modes were also read back from the window. [Microsoft DWM window attributes](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute)

## Independent review follow-up and tray

`REVIEWAGENT.md` is a separate read-only review. Native fixtures confirmed both P0 findings at the time of review. A playlist created after the first Room import appeared in Rust while the Room database stayed byte-for-byte unchanged. A JSON export included a fixture song while its edited lyrics remained only in the local lyrics store. JSON now includes those lyrics and the SQLite export supports moving library changes back to Kotlin. The review’s native tooling, CI coverage and signing issues remain open.

A Windows test reproduced the reported tray behavior with a saved opt-out. Fresh profiles now default to closing to the system tray, and Settings clearly names the option and explains Quit. Existing explicit choices remain in effect. K4 Audio hides on close or hidden startup only if the tray icon exists. In a disposable profile the close event hid the window while mpv playback continued, the same instance reopened, and explicitly disabling the setting made Close exit.

JSON restore now journals the previous settings and publishes both stores under their writer locks. A library commit ID disambiguates interrupted writes at startup. Windows fault injection verified that a blocked settings destination preserves the old library and that a blocked library recovery copy restores settings byte for byte. Successful restore immediately reapplied the saved dock preference and retained the previous library as a recovery copy.

## Portable saved lyrics

New Windows JSON backups include plain and synchronized lyrics keyed by track ID. The format stays at version 1 with an additive field. An older backup without that field preserves local lyrics. A present map replaces saved lyrics, including when the map is empty. Restore stages the new lyrics in a separate file, selects it in the same library commit as the other data, and keeps the previous version available through the recovery copy.

A native test exported a song with both lyric versions, restored it to a different test profile, and verified the texts after reopening Windows K4 Audio. It also verified compatibility with missing lyrics, replacement with explicitly empty lyrics, failure rollback and refusal to overwrite a recovery snapshot. Room v30 staging, cancellation, restart and additive merge passed again.

## Export to the original Kotlin app

**Settings → Backup & restore → Export for Kotlin** creates a standalone Room v30 SQLite backup. The exporter builds the checked-in Room schema in a single transaction and publishes the file only after the write succeeds. Paths in the active Kotlin profile and any target with an SQLite journal are protected. The manual path field selects SQLite by the `.db` extension and also accepts Windows JSON backup paths.

The archived Windows Kotlin app passed full Room schema validation and its normal replacement procedure on an export from the actual Rust Settings screen. DAO reads verified playlist order, track metadata, likes, listening history, artist and album relationships, and both lyric formats. A Rust regression verified that invalid data cannot replace an existing export. The portable JSON regression passed again. Android shares this schema, but a physical Android restore was outside this verification.

Use a backup when moving changes between versions. SQLite carries the common library data. Device files, settings and Room-only fields such as search queries, provider sessions and playback queue data are outside the transfer.

## Rust and UI CI coverage

The GitHub workflow now defines checks for the shared Rust core and the Windows port. The Windows job builds the production UI, audits the command bridge and palettes, runs the Edge smoke suite, and runs library tests and Clippy. The CI configuration omits the native bundle resources during Rust unit tests. Local checks passed. The hosted workflow and native release inputs remain separate verification items.

## Shared Windows preferences

The original Windows Kotlin settings writer preserves unfamiliar fields in the shared JSON file. Both spellings of glass, reduced motion, EQ preset, scheme and accent could therefore survive a Kotlin edit with different values. Rust now refreshes those five choices from valid legacy keys at startup and keeps both spellings aligned on save. A single backup patch containing both spellings uses the explicitly supplied Rust value. The default scheme and accent stay compatible with Kotlin.

An archived Kotlin test used its actual settings writer to produce conflicting aliases. Rust read those changes and displayed the light theme with glass off and reduced motion on. A color scheme picked in Rust was written with both field names. Imported theme collections and app-specific backgrounds still have separate compatibility limits.
