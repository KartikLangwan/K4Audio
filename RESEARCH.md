# Desktop stack comparison

Snapshot date: 2026-12-14. This compares the current Windows Compose app with Rust + Tauri and Go + Wails for a small desktop music player. Published framework figures describe minimal or typical apps, not K4 Audio, and should not be treated as an apples-to-apples benchmark.

## What this checkout lets us measure

| Measurement | Result | Limits |
| --- | --- | --- |
| Existing build artifact | `windows/build/libs/K4Audio-2.14.27.jar`: **4,131,278 bytes (3.94 MiB)** | This is a JAR, not the installed app or its self-contained runtime. |
| Installed image / installer | **Not measured** | The expected app image and installer output are absent. The project also lacks its pinned `libmpv-2.dll`, yt-dlp archive, QuickJS executable, and portable Inno Setup compiler, so this checkout cannot produce the normal installer as-is. |
| Startup | **Not measured here** | The build script records an approximate window-open time of **2.4 s before and 1.9 s after** baking a CDS archive. It does not record the measurement method or conditions, and I did not reproduce it. See [`windows/build.gradle.kts`](windows/build.gradle.kts#L227). |
| Idle RAM | **Not measured** | No K4 process was running. The launcher config sets `-Xms16m`, `-Xmx384m`, `MaxMetaspaceSize=160m`, and `ReservedCodeCacheSize=48m`; these are JVM settings, not process working-set measurements. Native graphics and libmpv memory are outside those limits. See [`windows/build.gradle.kts`](windows/build.gradle.kts#L160). |

The Compose distribution is configured as a self-contained Windows MSI using `jpackage`/`jlink`, plus a separate Inno Setup installer task. JetBrains documents that this distribution includes a Java runtime trimmed to selected modules; therefore the JAR size is not a useful estimate of the final install size. [JetBrains native distribution guide](https://kotlinlang.org/docs/multiplatform/compose-native-distribution.html)

## Comparison

### Runtime, distribution size, and memory

| Option | What ships on Windows | Size evidence | Idle memory and startup evidence |
| --- | --- | --- | --- |
| **Rust + Tauri** | Rust app plus frontend assets; uses the installed WebView2 runtime by default. Windows 10 (1803+) and Windows 11 generally include WebView2. | Tauri says a *minimal* app can be under **600 KB**. Its Windows installer can add about **1.8 MB** for an embedded bootstrapper, **127 MB** for an offline WebView2 installer, or **180 MB** for a fixed WebView2 runtime. Those numbers exclude K4's UI, artwork, libmpv, yt-dlp, and QuickJS. [Tauri size claim](https://tauri.app/start/), [Tauri Windows installer options](https://v2.tauri.app/distribute/windows-installer/) | No directly comparable Tauri idle-RAM or startup number was found in the official docs. Tauri uses a core process and separate WebView process(es), so measuring only the Rust executable would omit UI memory. [Tauri process model](https://v2.tauri.app/concept/process-model/) |
| **Go + Wails** | Go executable with embedded frontend; uses the system WebView2 runtime. | Wails v3's FAQ says a typical binary is around **10 MB**, while its architecture page describes a sample output around **15 MB**. Treat both as framework-level estimates; neither measures K4's media assets or a release build of this app. [Wails FAQ](https://v3.wails.io/faq/), [Wails architecture](https://v3.wails.io/concepts/architecture/) | Wails' architecture guide publishes rough simple-app estimates of **~10 MB memory** and **<0.5 s startup**, without a benchmark method or clear process-accounting scope. The WebView is a material part of runtime cost, so these figures are not a K4 prediction. [Wails architecture](https://v3.wails.io/concepts/architecture/) |
| **Compose Desktop (current)** | JVM application plus a `jlink` runtime image, native K4 tools, and the app's resources. The configured installer is MSI, with a separate Inno Setup packaging step. | Only the JAR was measurable here (**3.94 MiB**). The runtime image and installer were absent. Full output size depends on the selected JDK modules and the native tool binaries. [JetBrains native distribution guide](https://kotlinlang.org/docs/multiplatform/compose-native-distribution.html) | No current process measurement. The JVM heap and metaspace caps in the launcher are not RAM usage figures. The only local startup reference is the unverified-in-this-run 2.4 s → 1.9 s CDS comment above. |

Wails' published binary estimates differ across its own FAQ and architecture page. Tauri's sub-600-KB figure is explicitly for a minimal app. Neither predicts this app's complete installer: every option needs the UI and artwork, and a port that keeps K4's current media stack also keeps the size of libmpv, yt-dlp, and QuickJS.

### Playback and Windows controls

| Capability | Compose Desktop today | Tauri / Wails port |
| --- | --- | --- |
| **libmpv** | Already embedded through JNA and a staged `libmpv-2.dll`; yt-dlp and QuickJS are staged beside it. | Feasible through the libmpv C API (Rust FFI or Go cgo). mpv recommends libmpv when it is used as another app's playback backend. The DLL and its native dependencies still need packaging and lifecycle handling; neither UI framework supplies a K4-ready player. [mpv manual](https://mpv.io/manual/stable/), [Rust FFI reference](https://doc.rust-lang.org/reference/items/external-blocks.html), [Go cgo docs](https://pkg.go.dev/cmd/cgo) |
| **Windows SMTC** | `Smtc.kt` implements WinRT System Media Transport Controls through JNA, including metadata, timeline, and button events. | Requires a Windows API bridge or a suitable maintained plugin. SMTC is a Windows API; Tauri or Wails does not make this current JNA implementation portable. Microsoft documents the app's responsibilities for enabling controls, receiving button events, and updating playback state. [Microsoft SMTC guide](https://learn.microsoft.com/en-us/windows/apps/develop/media-playback/system-media-transport-controls) |
| **Global media keys** | `Taskbar.kt` registers media-key hotkeys with Win32 and routes them to playback. It yields while SMTC is active and unregisters after a pause timeout. | Requires implementing the Windows integration and its ownership/cleanup rules. `RegisterHotKey` is system-wide and posts messages to a thread or window; it can fail when another app owns the same key. [Microsoft `RegisterHotKey`](https://learn.microsoft.com/en-us/windows/desktop/api/winuser/nf-winuser-registerhotkey) |

The current Compose code has working OS-specific integrations to preserve. A Tauri or Wails rewrite must budget for retesting the same SMTC, hotkey, tray, taskbar, and libmpv behavior; smaller framework binaries do not remove that work.

### Build and maintenance complexity

| Option | Windows build requirements and trade-offs |
| --- | --- |
| **Rust + Tauri** | Rust MSVC toolchain, Microsoft C++ Build Tools, and WebView2 are required for Windows development. A JavaScript/TypeScript frontend also needs its frontend toolchain (commonly Node/Vite). MSI packaging uses WiX and may require Windows' optional VBScript feature. Tauri's default WebView2 installer downloads a bootstrapper when needed; offline packaging is much larger. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [Tauri frontend setup](https://v2.tauri.app/start/frontend/), [Tauri Windows installer](https://v2.tauri.app/distribute/windows-installer/) |
| **Go + Wails** | Current Wails v3 docs specify Go 1.26+ and WebView2 on Windows. Node/npm is optional to Wails itself but needed by the usual frontend templates. `wails3 build` compiles Go and the frontend into an executable. Go lowers the need for Rust, but OS-specific libmpv/SMTC integration and installer policy remain project work. [Wails installation](https://v3.wails.io/getting-started/installation/), [Wails first app](https://v3.wails.io/quick-start/first-app/) |
| **Compose Desktop** | The repository already has Gradle, a JDK toolchain, Compose `jpackage`/`jlink`, custom runtime signing/CDS tasks, native-tool hash verification, and Inno Setup packaging. This is the lowest migration cost because it preserves the existing UI and integrations, but it carries a bundled JVM runtime and a more involved packaging chain. [JetBrains native distribution guide](https://kotlinlang.org/docs/multiplatform/compose-native-distribution.html) |

Tauri and Wails both use WebView2 on Windows and can keep the web engine out of the installer when the system runtime is present. Their build chains trade the current Gradle/JDK/jlink path for Rust or Go plus a web frontend pipeline and explicit native Windows bridges. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [Wails FAQ](https://v3.wails.io/faq/)

## Android and a shared Rust resolver

K4's Android app still needs its Kotlin/Java Android host and framework integration for its current UI, lifecycle, permissions, media session, and platform APIs. Android packages native libraries as ABI-specific `.so` files under `/lib/<abi>/` in APKs; Kotlin calls them through JNI. [Android NDK overview](https://developer.android.com/ndk/guides), [Android ABI packaging](https://developer.android.com/ndk/guides/abis)

UniFFI can generate Kotlin bindings for a Rust library, but it does **not** compile that library for Android or package the bindings and native libraries into an AAR. Those cross-compilation and packaging steps still need to be built and maintained. [UniFFI Android FAQ](https://mozilla.github.io/application-services/book/android-faqs.html), [UniFFI limitations](https://mozilla.github.io/uniffi-rs/latest/Motivation.html). Go's `gomobile bind` can produce an Android AAR containing Java API stubs and compiled native libraries, but it is still a library integrated into the Android app, not a replacement for K4's Kotlin Android host. [Go gomobile](https://pkg.go.dev/golang.org/x/mobile/cmd/gomobile)

**Recommendation:** A Rust core is not worth adding solely to share today's resolver. The Windows build already reuses Kotlin provider and playlist-matching sources from Android, including Spotify/JioSaavn API code; the desktop resolver mostly coordinates those clients with desktop settings, downloads, libmpv, and native process management. A Rust port would duplicate or replace that existing Kotlin path and add Android ABI, JNI/UniFFI, cancellation, and error-mapping work. Revisit it if both apps deliberately adopt one maintained, platform-neutral resolver state machine and the Android and Windows teams commit to its boundary. UniFFI makes the bridge practical; it does not make that migration free.

## Conclusions

1. **No defensible RAM winner from current evidence.** There is no K4 idle-RAM measurement, and framework estimates either are absent (Tauri), have unclear accounting (Wails), or are unavailable for the current build (Compose). Compare future candidates on the same Windows machine, after the same idle period, summing the app process and its WebView2 children.
2. **Tauri has the strongest small-installer potential**, provided the system WebView2 runtime is accepted and K4's native tools are treated as part of the app. Its minimum-app size is not the finished music player size.
3. **Wails is a reasonable Go alternative**, but its official size estimates are not consistent, and it still needs WebView2 plus custom media/native integrations.
4. **Compose is the lowest-risk path for preserving current Windows behavior.** Its full package includes a trimmed JVM runtime, but the actual K4 install size and RAM were not measured here, so the relative package-size difference is unknown.
5. **Do not build a Rust JNI/UniFFI layer just for the resolver yet.** The existing Kotlin sharing already covers provider APIs and matching. Reconsider when there is a clear cross-platform core with owners on both Android and desktop.
