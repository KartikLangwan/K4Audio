package com.k4music.desktop

import com.k4music.providers.innertube.requests.warmUpWholeSong
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isAltPressed
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.type
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Tray
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.WindowPlacement
import androidx.compose.ui.window.WindowPosition
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import coil3.compose.setSingletonImageLoaderFactory
import com.k4music.desktop.player.Mpv
import com.k4music.desktop.player.PlayerController
import com.k4music.desktop.player.QueueStore
import com.k4music.desktop.player.toTrack
import com.k4music.providers.innertube.requests.searchPage
import com.k4music.providers.innertube.utils.from
import com.k4music.desktop.prefs.Settings
import com.k4music.desktop.prefs.ThemeMode
import com.k4music.desktop.res.Res
import com.k4music.desktop.res.app_name
import com.k4music.desktop.res.desktop_output_lost
import com.k4music.desktop.res.desktop_youtube_blocked
import com.k4music.desktop.res.desktop_quit
import com.k4music.desktop.res.desktop_show_window
import com.k4music.desktop.res.desktop_now_playing
import com.k4music.desktop.res.desktop_tray_ready
import com.k4music.desktop.res.desktop_mute
import com.k4music.desktop.res.desktop_unmute
import com.k4music.desktop.res.k4_logo
import com.k4music.desktop.res.next_track
import com.k4music.desktop.res.play
import com.k4music.desktop.res.pause
import com.k4music.desktop.res.previous_track
import com.k4music.desktop.ui.K4Theme
import com.k4music.desktop.ui.LocalNavigator
import com.k4music.desktop.ui.LocalPlayer
import com.k4music.desktop.ui.MusicIslandWindow
import com.k4music.desktop.ui.Navigator
import com.k4music.desktop.ui.Screen
import com.k4music.desktop.ui.Shell
import com.k4music.desktop.ui.SidePanel
import com.k4music.desktop.ui.k4ImageLoader
import com.k4music.desktop.ui.parseHexColor
import org.jetbrains.compose.resources.painterResource
import org.jetbrains.compose.resources.stringResource
import kotlin.system.exitProcess
import kotlinx.coroutines.launch

internal fun launchBackgroundShutdown(shutdown: () -> Unit, onComplete: () -> Unit) {
    Thread({
        try {
            shutdown()
        } catch (error: Throwable) {
            AppLog.e("App", "Shutdown failed", error)
        } finally {
            javax.swing.SwingUtilities.invokeLater(onComplete)
        }
    }, "k4-shutdown").apply { isDaemon = false; start() }
}

internal fun runShutdownSteps(vararg steps: Pair<String, () -> Unit>) {
    steps.forEach { (name, close) ->
        try {
            close()
        } catch (error: Throwable) {
            AppLog.e("App", "$name shutdown failed", error)
        }
    }
}

fun main(args: Array<String>) {
    Thread.setDefaultUncaughtExceptionHandler { thread, error -> AppLog.e("Crash", "Uncaught on ${thread.name}", error) }
    // Before any window: Windows then names and groups the app as "K4 Audio" everywhere
    // (taskbar, pinned shortcut, notifications), not as the Java runtime.
    // A restart child waits before acquiring the mutex or accessing any library files.
    args.firstOrNull { it.startsWith("--wait-for-pid=") }?.substringAfter('=')?.toLongOrNull()?.let { pid ->
        try {
            ProcessHandle.of(pid).orElse(null)?.onExit()?.get(30, java.util.concurrent.TimeUnit.SECONDS)
        } catch (error: Exception) {
            System.err.println("The previous K4 Audio process did not exit: ${error.message}")
            return
        }
    }
    chooseGraphics(args)
    TitleBar.setAppId()
    com.k4music.desktop.prefs.Settings.migrateTheme()
    com.k4music.desktop.data.LocalMusic.ensureAppFolder()
    val navigator = Navigator()
    var openLink: (String) -> Unit = {}
    var requestQuit: () -> Unit = {}
    var showWindow: () -> Unit = {}
    // Links from a second launch arrive on a socket thread; handle them on the UI thread.
    // "--quit" comes from the installer: close properly (save queue and settings) before an update.
    val incoming = { lines: List<String> ->
        SingleInstance.launchRequests(lines).forEach { line ->
            javax.swing.SwingUtilities.invokeLater {
                if (line == QUIT_ARG) requestQuit() else { showWindow(); if (line.isNotEmpty()) openLink(line) }
            }
        }
    }
    val devCheck = args.any { it in setOf("--selftest", "--screenshots", "--uitest", "--dltest", "--resumetest") }
    var updateJob: kotlinx.coroutines.Job? = null
    var housekeepingThread: Thread? = null
    val stopHousekeeping = java.util.concurrent.atomic.AtomicBoolean(false)
    if (!devCheck && !SingleInstance.acquire(args, incoming)) exitProcess(0)
    // Nothing was running to close: do not start the app either.
    if (QUIT_ARG in args) exitProcess(0)
    // Only the single owning instance applies a staged restore before Room opens
    com.k4music.desktop.data.Maintenance.applyPendingRestore()
    AppLog.i("App", "K4 Audio ${System.getProperty("jpackage.app-version") ?: "dev"} starting")

    val resolver = com.k4music.desktop.player.StreamResolver()
    val player = PlayerController(Mpv(AppPaths.tools), resolver)
    com.k4music.desktop.player.Downloads.resolver = resolver
    com.k4music.desktop.player.Downloads.onCleanupError = { com.k4music.desktop.ui.AppDialogs.show(it) }
    com.k4music.desktop.data.LibraryHooks.attach(player)
    if (!devCheck) DiscordPresence.attach(player)
    player.onAudioDeviceLost = {
        kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Default).launch {
            com.k4music.desktop.ui.AppDialogs.show(org.jetbrains.compose.resources.getString(com.k4music.desktop.res.Res.string.desktop_output_lost))
        }
    }
    resolver.onBlocked = {
        kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Default).launch {
            com.k4music.desktop.ui.AppDialogs.show(org.jetbrains.compose.resources.getString(com.k4music.desktop.res.Res.string.desktop_youtube_blocked))
        }
    }
    devMode(args, player)
    val startMinimized = "--minimized" in args || ("--startup" in args && Settings.startMinimizedOnStartup)
    QueueStore.attach(player, windowShown = !startMinimized)
    // Ready before the first song needs it.
    if (!startMinimized) Thread({
        kotlinx.coroutines.runBlocking { com.k4music.providers.innertube.Innertube.run { warmUpWholeSong() } }
    }, "k4-warmup").apply { isDaemon = true }.start()
    // A few seconds after start, then every hour while running (at most every 6 hours against GitHub): offer a new version (each version is offered once).
    // A failed check (offline, GitHub down) is not counted as done, so it is tried again soon.
    if (!devCheck) updateJob = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.IO).launch {
        kotlinx.coroutines.delay(8_000)
        while (true) {
            if (System.currentTimeMillis() - Settings.updateCheckedAt >= 6 * 60 * 60 * 1000L) {
                runCatching { Updater.check() }.onSuccess { update ->
                    Settings.updateCheckedAt = System.currentTimeMillis()
                    if (update != null && update.version != Settings.updateOfferedVersion && com.k4music.desktop.ui.AppDialogs.current == null) {
                        Settings.updateOfferedVersion = update.version
                        com.k4music.desktop.ui.AppDialogs.current = com.k4music.desktop.ui.AppDialogs.Dialog.Update(update)
                    }
                }.onFailure { AppLog.w("Updater", "Update check failed: ${it.message}") }
            }
            kotlinx.coroutines.delay(60 * 60 * 1000L)
        }
    }
    // Tidy leftovers of earlier runs, and keep the YouTube tool current (it breaks whenever YouTube changes).
    if (!devCheck) housekeepingThread = Thread({
        try {
            runCatching { Updater.cleanup() }
            runCatching { com.k4music.desktop.player.Downloads.sweepPartials() }
            runCatching { com.k4music.desktop.player.StreamCache.trim() }
            Thread.sleep(60_000)
            // Not only at start: a PC that stays on must not end up with a yt-dlp YouTube has outrun.
            while (!stopHousekeeping.get()) {
                runCatching { com.k4music.desktop.data.Maintenance.updateYtDlpIfDue() }
                Thread.sleep(6 * 60 * 60 * 1000L)
            }
        } catch (_: InterruptedException) {
            // Quit owns this worker; don't keep the app alive or update files after shutdown starts.
        }
    }, "k4-housekeeping").apply { isDaemon = true; start() }
    openLink = { Links.open(it, navigator, player) }
    args.forEach { openLink(it) }

    application {
        setSingletonImageLoaderFactory(::k4ImageLoader)
        val windowState = rememberWindowState(
            size = DpSize(Settings.windowWidth.dp, Settings.windowHeight.dp),
            placement = if (Settings.windowMaximized) WindowPlacement.Maximized else WindowPlacement.Floating
        )
        val visible = remember { mutableStateOf(!startMinimized) }
        val panel = remember { mutableStateOf<SidePanel?>(null) }
        val playerOpen = remember { mutableStateOf(false) }
        val searchFocus = remember { FocusRequester() }
        // F11: borderless full screen (see Fullscreen), back to the window it was before.
        var composeWindow: androidx.compose.ui.awt.ComposeWindow? = null
        fun toggleFullscreen() { composeWindow?.let(Fullscreen::toggle) }

        var quitting = false
        fun quit() {
            if (quitting) return
            quitting = true
            // In full screen the window covers the monitor: keep the size it had before.
            if (!Fullscreen.active) {
                Settings.windowMaximized = windowState.placement == WindowPlacement.Maximized
                if (!Settings.windowMaximized) {
                    Settings.windowWidth = windowState.size.width.value.toInt()
                    Settings.windowHeight = windowState.size.height.value.toInt()
                }
            }
            updateJob?.cancel()
            stopHousekeeping.set(true)
            housekeepingThread?.interrupt()
            visible.value = false
            launchBackgroundShutdown(
                shutdown = {
                    runShutdownSteps(
                        "Discord presence" to { DiscordPresence.close() },
                        "Player" to { player.close() },
                        "Downloads" to { kotlinx.coroutines.runBlocking { com.k4music.desktop.player.Downloads.close() } },
                        "Library hooks" to { kotlinx.coroutines.runBlocking { com.k4music.desktop.data.LibraryHooks.close() } },
                        "Settings" to { Settings.flush() },
                        "Database" to { com.k4music.desktop.data.Db.close() }
                    )
                },
                onComplete = { exitApplication() }
            )
        }
        requestQuit = ::quit
        com.k4music.desktop.data.Maintenance.onRestart = {
            runCatching {
                val exe = requireNotNull(StartupManager.executablePath()) { "Restart is available in the installed app" }
                ProcessBuilder(exe, "--wait-for-pid=${ProcessHandle.current().pid()}").start()
                quit()
            }.onFailure { com.k4music.desktop.ui.AppDialogs.show(it.message ?: "Could not restart K4 Audio") }
        }

        fun bringToFront() {
            visible.value = true
            if (windowState.isMinimized) windowState.isMinimized = false
        }
        showWindow = ::bringToFront

        val playerState by player.state.collectAsState()
        val currentTrack = playerState.current
        val trayTooltip = if (currentTrack != null) {
            val title = currentTrack.title
            val artist = currentTrack.artists ?: "K4 Audio"
            "${title.take(50)} • ${artist.take(30)}\nK4 Audio"
        } else {
            stringResource(Res.string.desktop_tray_ready)
        }

        Tray(
            icon = painterResource(Res.drawable.k4_logo),
            tooltip = trayTooltip,
            onAction = ::bringToFront,
            menu = {
                if (currentTrack != null) {
                    Item(stringResource(Res.string.desktop_now_playing, currentTrack.title.take(35)), enabled = false, onClick = {})
                    currentTrack.artists?.takeIf { it.isNotBlank() }?.let { artists ->
                        Item(artists.take(35), enabled = false, onClick = {})
                    }
                    Separator()
                }
                Item(
                    stringResource(if (playerState.playing) Res.string.pause else Res.string.play),
                    onClick = { player.togglePlay() }
                )
                Item(stringResource(Res.string.next_track), onClick = { player.next() })
                Item(stringResource(Res.string.previous_track), onClick = { player.previous() })
                Separator()
                Item(
                    stringResource(if (Settings.muted) Res.string.desktop_unmute else Res.string.desktop_mute),
                    onClick = { player.setMuted(!Settings.muted) }
                )
                Separator()
                Item(stringResource(Res.string.desktop_show_window), onClick = ::bringToFront)
                Item(stringResource(Res.string.desktop_quit), onClick = ::quit)
            }
        )

        Window(
            onCloseRequest = { if (Settings.minimizeToTray) visible.value = false else quit() },
            visible = visible.value,
            state = windowState,
            title = stringResource(Res.string.app_name),
            icon = painterResource(Res.drawable.k4_logo),
            onPreviewKeyEvent = { event ->
                if (event.type != KeyEventType.KeyDown) return@Window false
                when {
                    event.isCtrlPressed && (event.key == Key.K || event.key == Key.P) -> {
                        com.k4music.desktop.ui.AppDialogs.current =
                            if (com.k4music.desktop.ui.AppDialogs.current == com.k4music.desktop.ui.AppDialogs.Dialog.CommandPalette) null
                            else com.k4music.desktop.ui.AppDialogs.Dialog.CommandPalette
                        true
                    }
                    event.isAltPressed && event.key == Key.H -> { navigator.root(Screen.Home); true }
                    event.isAltPressed && event.key == Key.D -> { navigator.root(Screen.Discover); true }
                    event.isAltPressed && event.key == Key.L -> { navigator.root(Screen.Library); true }
                    event.isCtrlPressed && event.key == Key.Comma -> { navigator.root(Screen.Settings); true }
                    event.isCtrlPressed && event.key == Key.F -> { runCatching { searchFocus.requestFocus() }; true }
                    event.isCtrlPressed && event.key == Key.B -> { Settings.sidebarCollapsed = !Settings.sidebarCollapsed; true }
                    event.isAltPressed && event.key == Key.DirectionLeft -> { navigator.back(); true }
                    event.isAltPressed && event.key == Key.DirectionRight -> { navigator.forward(); true }
                    event.key == Key.F11 -> { toggleFullscreen(); true }
                    event.key == Key.MediaPlayPause -> { player.togglePlay(); true }
                    event.key == Key.MediaNext -> { player.next(); true }
                    event.key == Key.MediaPrevious -> { player.previous(); true }
                    else -> false
                }
            },
            // These reach the window only when no text field took them, so typing a space or moving by word still works,
            // and Escape first closes an open menu or dialog.
            onKeyEvent = { event ->
                if (event.type != KeyEventType.KeyDown) false
                else when {
                    event.key == Key.Escape && Fullscreen.active && !playerOpen.value -> { toggleFullscreen(); true }
                    event.key == Key.Escape && playerOpen.value -> { playerOpen.value = false; true }
                    event.key == Key.Escape && navigator.canGoBack -> { navigator.back(); true }
                    event.key == Key.Spacebar -> { player.togglePlay(); true }
                    // Spicetify-style playback keys; they only fire when no text field is focused.
                    !event.isCtrlPressed && !event.isAltPressed && event.key == Key.DirectionLeft -> { player.seek((player.position.value - 5).coerceAtLeast(0.0)); true }
                    !event.isCtrlPressed && !event.isAltPressed && event.key == Key.DirectionRight -> { player.seek(player.position.value + 5); true }
                    !event.isCtrlPressed && !event.isAltPressed && event.key == Key.DirectionUp -> { player.setVolume(Settings.volume + 5); true }
                    !event.isCtrlPressed && !event.isAltPressed && event.key == Key.DirectionDown -> { player.setVolume(Settings.volume - 5); true }
                    !event.isCtrlPressed && !event.isAltPressed && event.key == Key.M -> { player.setMuted(!Settings.muted); true }
                    !event.isCtrlPressed && !event.isAltPressed && event.key == Key.S -> { player.setShuffle(!Settings.shuffleEnabled); true }
                    !event.isCtrlPressed && !event.isAltPressed && event.key == Key.R -> { player.cycleRepeat(); true }
                    !event.isCtrlPressed && !event.isAltPressed && event.key == Key.L -> { playerState.current?.let { com.k4music.desktop.data.LibraryHooks.toggleLike(it) }; true }
                    !event.isCtrlPressed && !event.isAltPressed && event.key == Key.B -> { player.cycleAbLoop(); true }
                    event.isCtrlPressed && event.key == Key.DirectionRight -> { player.next(); true }
                    event.isCtrlPressed && event.key == Key.DirectionLeft -> { player.previous(); true }
                    else -> false
                }
            }
        ) {
            window.minimumSize = java.awt.Dimension(900, 600)
            composeWindow = window
            // What is really drawing (the GPU, or the CPU after a fallback): shown in Settings, and eases heavy effects on the CPU.
            androidx.compose.runtime.DisposableEffect(window) {
                fun report() {
                    val api = window.renderApi
                    com.k4music.desktop.ui.Graphics.software = api == org.jetbrains.skiko.GraphicsApi.SOFTWARE_FAST || api == org.jetbrains.skiko.GraphicsApi.SOFTWARE_COMPAT
                    com.k4music.desktop.ui.Graphics.name = when (api) {
                        org.jetbrains.skiko.GraphicsApi.DIRECT3D -> "Direct3D (GPU)"
                        org.jetbrains.skiko.GraphicsApi.OPENGL -> "OpenGL (GPU)"
                        org.jetbrains.skiko.GraphicsApi.ANGLE -> "ANGLE (GPU)"
                        org.jetbrains.skiko.GraphicsApi.VULKAN -> "Vulkan (GPU)"
                        org.jetbrains.skiko.GraphicsApi.SOFTWARE_FAST, org.jetbrains.skiko.GraphicsApi.SOFTWARE_COMPAT -> "Software (CPU)"
                        else -> "Starting..."
                    }
                    AppLog.i("Graphics", "Drawing with ${com.k4music.desktop.ui.Graphics.name}")
                }
                report()
                window.onRenderApiChanged { report() }
                onDispose { }
            }
            val focused = androidx.compose.ui.platform.LocalWindowInfo.current.isWindowFocused
            androidx.compose.runtime.LaunchedEffect(focused) {
                if (focused) com.k4music.desktop.player.Downloads.reconcile()
            }
            androidx.compose.runtime.LaunchedEffect(Unit) {
                val ms = System.currentTimeMillis() - java.lang.management.ManagementFactory.getRuntimeMXBean().startTime
                AppLog.i("App", "Window ready ${ms}ms after launch")
                gpuGuard().delete() // the window opened, so the GPU path works on this PC
                com.k4music.desktop.data.Maintenance.lastRestoreError?.let { com.k4music.desktop.ui.AppDialogs.show(it) }
                graphicsNotice?.let { com.k4music.desktop.ui.AppDialogs.show(it); graphicsNotice = null }
            }
            // Keeps the Windows media session (title, artist, cover, play state, timeline) in step with playback.
            androidx.compose.runtime.LaunchedEffect(Unit) {
                player.state.collect { s ->
                    com.k4music.desktop.Smtc.update(s.current, s.playing, s.buffering, s.durationSeconds, player.position.value)
                }
            }
            // A timeline refresh now and then, so apps that follow the position (lyrics tools) stay in sync after seeks.
            androidx.compose.runtime.LaunchedEffect(Unit) {
                while (true) {
                    kotlinx.coroutines.delay(4_000)
                    val s = player.state.value
                    if (s.playing && s.current != null) com.k4music.desktop.Smtc.timeline(s.durationSeconds, player.position.value)
                }
            }
            // Previous / Play-Pause / Next under the taskbar thumbnail (Windows-native controls).
            val taskbarLabels = Taskbar.Labels(
                stringResource(Res.string.previous_track), stringResource(Res.string.play),
                stringResource(Res.string.pause), stringResource(Res.string.next_track)
            )
            androidx.compose.runtime.LaunchedEffect(Unit) {
                kotlinx.coroutines.delay(800) // the taskbar button exists once the window is shown
                // Windows media session first (flyout, media keys, apps that read "now playing"); it then owns the media keys.
                Smtc.attach(window) { button ->
                    when (button) {
                        0 -> if (!player.state.value.playing) player.togglePlay() // Play
                        1, 2 -> if (player.state.value.playing) player.togglePlay() // Pause, Stop
                        6 -> player.next()
                        7 -> player.previous()
                    }
                }
                // What is already playing when the session opens (the state effect above ran before it existed).
                player.state.value.let { s -> Smtc.update(s.current, s.playing, s.buffering, s.durationSeconds, player.position.value) }
                Taskbar.attach(window, taskbarLabels) { button ->
                    when (button) {
                        1 -> player.previous()
                        2 -> player.togglePlay()
                        3 -> player.next()
                    }
                }
                var lastError: String? = null
                player.state.collect {
                    Taskbar.setPlaying(it.playing)
                    // A song that no source could play must say so, not just stop.
                    if (it.error != lastError) { lastError = it.error; it.error?.let { e -> com.k4music.desktop.ui.AppDialogs.show(e) } }
                }
            }
            // Follows the Windows setting while it changes, only in System mode.
            val themeDark = rememberDarkTheme()
            // A colour scheme (Spicetify-style) decides light or dark by itself; otherwise the mode setting does.
            val scheme = com.k4music.desktop.ui.ColorSchemes.active()
            val dark = scheme?.dark ?: themeDark
            CompositionLocalProvider(
                LocalNavigator provides navigator, LocalPlayer provides player,
                com.k4music.desktop.ui.LocalWindowActive provides (visible.value && !windowState.isMinimized)
            ) {
                val ambient = com.k4music.desktop.ui.rememberAmbientColor()
                val activeAccent = when {
                    Settings.syncAccentWithArtwork && playerState.current != null -> ambient
                    scheme != null -> scheme.button
                    else -> parseHexColor(Settings.accentColorHex)
                }
                // Interface size: every dp and sp scales together.
                val base = androidx.compose.ui.platform.LocalDensity.current
                val scale = Settings.uiScale.coerceIn(80, 140) / 100f
                CompositionLocalProvider(
                    androidx.compose.ui.platform.LocalDensity provides androidx.compose.ui.unit.Density(base.density * scale, base.fontScale),
                    com.k4music.desktop.ui.LocalPanelTint provides ambient
                ) {
                K4Theme(accent = activeAccent, dark = dark, scheme = scheme) {
                    // The Windows title bar follows the app theme instead of staying white.
                    val background = androidx.compose.material3.MaterialTheme.colorScheme.background
                    val onBackground = androidx.compose.material3.MaterialTheme.colorScheme.onBackground
                    androidx.compose.runtime.LaunchedEffect(dark, background) { TitleBar.style(window, dark, background, onBackground) }
                    Shell(
                        panel, playerOpen, searchFocus,
                        fullscreen = Fullscreen.active,
                        onToggleFullscreen = ::toggleFullscreen
                    )
                }
                }
            }
        }

        // The music island: its own always-on-top window at the top of the screen, outside the app window.
        if (Settings.playerDockEnabled) {
            val scope = androidx.compose.runtime.rememberCoroutineScope()
            MusicIslandWindow(player) {
                bringToFront()
                playerOpen.value = true
                scope.launch {
                    kotlinx.coroutines.delay(150)
                    composeWindow?.let { it.toFront(); it.requestFocus() }
                }
            }
        }
    }
}

/** Marks a start that has not reached "window ready" yet; if it is still there next time, the GPU path crashed. */
private fun gpuGuard() = java.io.File(AppPaths.data, "gpu-start.flag")

/**
 * Picks how the interface is drawn, before any window exists (Skiko reads the choice when the first window opens).
 * GPU by default; the CPU when hardware acceleration is off, with --software, or after a start on the GPU that
 * never got a window up (then the setting is switched off so the app opens, and says so).
 */
private fun chooseGraphics(args: Array<String>) {
    val dev = args.any { it in setOf("--selftest", "--screenshots", "--uitest", "--dltest", "--resumetest") }
    if (System.getProperty("skiko.renderApi") != null) return // set by whoever launched us
    val guard = gpuGuard()
    if (!dev && Settings.hardwareAcceleration && guard.exists()) {
        Settings.hardwareAcceleration = false
        Settings.flush()
        guard.delete()
        graphicsNotice = "Hardware acceleration was turned off because the last start on the GPU did not open a window. You can turn it back on in Settings > Appearance > Performance."
    }
    if ("--software" in args || !Settings.hardwareAcceleration) {
        System.setProperty("skiko.renderApi", "SOFTWARE")
    } else if (!dev) {
        runCatching { guard.parentFile.mkdirs(); guard.writeText(System.currentTimeMillis().toString()) }
    }
}

private var graphicsNotice: String? = null

/** Sent by the installer to a running copy (see SingleInstance) so it closes before an update. */
internal const val QUIT_ARG = "--quit"

/** Windows "Choose your app mode" (AppsUseLightTheme = 0 means dark). */
private fun readSystemDark() =
    StartupManager.readDword("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme")?.let { it == 0 } ?: true

/** Dark theme following the Windows setting while it changes, only in System mode. */
@Composable
private fun rememberDarkTheme(): Boolean {
    var systemDark by remember { mutableStateOf(readSystemDark()) }
    LaunchedEffect(Settings.themeMode) {
        while (Settings.themeMode == ThemeMode.System) {
            systemDark = readSystemDark()
            kotlinx.coroutines.delay(3_000)
        }
    }
    return when (Settings.themeMode) {
        ThemeMode.Dark -> true
        ThemeMode.Light -> false
        ThemeMode.System -> systemDark
    }
}

/** `--selftest <dir>` and `--screenshots <dir>`: run the developer checks and exit (see DevTools). */
private fun devMode(args: Array<String>, player: PlayerController) {
    fun arg(name: String) = args.indexOf(name).takeIf { it >= 0 }?.let { args.getOrNull(it + 1) }?.let { java.io.File(it) }
    val selftest = arg("--selftest")
    val shots = arg("--screenshots")
    val uitest = arg("--uitest")
    val dltest = arg("--dltest")
    val resumetest = arg("--resumetest")
    if (selftest == null && shots == null && uitest == null && dltest == null && resumetest == null) return
    val sample = kotlinx.coroutines.runBlocking {
        val youtube = com.k4music.providers.innertube.Innertube.searchPage(
            com.k4music.providers.innertube.models.bodies.SearchBody(
                query = "Shape of You Ed Sheeran", params = com.k4music.providers.innertube.Innertube.SearchFilter.Song.value
            ),
            com.k4music.providers.innertube.Innertube.SongItem::from
        )?.getOrNull()?.items?.firstNotNullOfOrNull { it.toTrack() }
        val second = com.k4music.providers.innertube.Innertube.searchPage(
            com.k4music.providers.innertube.models.bodies.SearchBody(
                query = "Tum Hi Ho Arijit Singh", params = com.k4music.providers.innertube.Innertube.SearchFilter.Song.value
            ),
            com.k4music.providers.innertube.Innertube.SongItem::from
        )?.getOrNull()?.items?.firstNotNullOfOrNull { it.toTrack() }
        val saavn = com.k4music.desktop.k4.searchSaavnSongs("Kesariya Arijit Singh").firstOrNull()?.toTrack()
        listOfNotNull(youtube, second, saavn)
    }
    if (dltest != null) {
        // Downloads every sample song and plays the saved files back from disk.
        dltest.mkdirs()
        val report = StringBuilder()
        // A song saved ahead as the next one: its download starts from that copy.
        sample.getOrNull(1)?.let { saved ->
            player.play(sample.take(2))
            val cached = kotlinx.coroutines.runBlocking {
                kotlinx.coroutines.withTimeoutOrNull(60_000) { while (com.k4music.desktop.player.StreamCache.find(saved.id) == null) kotlinx.coroutines.delay(200); true } == true
            }
            report.appendLine("${saved.title}: in stream cache before downloading=$cached")
        }
        val longTrack = com.k4music.desktop.player.Track(id = "1N8hOpMqvYs", title = "A long mix")
        for (track in sample + longTrack) {
            com.k4music.desktop.player.Downloads.download(track)
            val ok = kotlinx.coroutines.runBlocking {
                kotlinx.coroutines.withTimeoutOrNull(120_000) {
                    while (!com.k4music.desktop.player.Downloads.isDownloaded(track.id) && track.id !in com.k4music.desktop.player.Downloads.failed.value) kotlinx.coroutines.delay(300)
                    com.k4music.desktop.player.Downloads.isDownloaded(track.id)
                } == true
            }
            val file = com.k4music.desktop.player.Downloads.file(track.id)
            report.appendLine("${track.title}: downloaded=$ok size=${file?.length()} error=${com.k4music.desktop.player.Downloads.failed.value[track.id]?.message}")
        }
        java.io.File(dltest, "dltest.txt").writeText(report.toString())
    }
    var ok = true
    if (resumetest != null) ok = DevTools.resumeTest(resumetest, player, sample)
    if (selftest != null) ok = DevTools.selftest(selftest, player, sample)
    if (shots != null) {
        player.restore(sample, 0, 42.0)
        DevTools.screenshots(
            shots, player,
            listOf(
                "home" to Screen.Home, "discover" to Screen.Discover, "search" to Screen.Search("arijit singh"),
                "library" to Screen.Library, "settings" to Screen.Settings
            )
        )
    }
    if (uitest != null) {
        kotlinx.coroutines.runBlocking { player.play(sample).join() }
        DevTools.uitest(uitest, player, uitest.resolve("script.txt").readLines())
    }
    player.close()
    Settings.flush()
    exitProcess(if (ok) 0 else 1)
}
