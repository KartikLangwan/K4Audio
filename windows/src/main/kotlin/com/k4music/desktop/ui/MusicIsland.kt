package com.k4music.desktop.ui

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.toComposeImageBitmap
import androidx.compose.ui.graphics.toAwtImage
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerButtons
import androidx.compose.ui.input.pointer.PointerButton
import androidx.compose.ui.unit.Density
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.window.DialogWindow
import androidx.compose.ui.window.WindowPosition
import androidx.compose.ui.window.rememberDialogState
import com.k4music.desktop.prefs.Settings
import androidx.compose.ui.unit.dp
import com.k4music.desktop.player.PlayerController
import com.k4music.desktop.player.Track
import com.k4music.desktop.res.Res
import com.k4music.desktop.res.app_name
import com.k4music.desktop.res.desktop_nothing_playing
import com.k4music.desktop.res.lyrics
import com.k4music.desktop.res.musical_notes
import com.k4music.desktop.res.next_track
import com.k4music.desktop.res.pause
import com.k4music.desktop.res.play
import com.k4music.desktop.res.play_skip_back
import com.k4music.desktop.res.play_skip_forward
import com.k4music.desktop.res.previous_track
import com.k4music.desktop.res.text
import kotlinx.coroutines.delay
import kotlinx.coroutines.swing.Swing
import org.jetbrains.compose.resources.DrawableResource
import org.jetbrains.compose.resources.painterResource
import org.jetbrains.compose.resources.stringResource

// Sizes of the card (dp) and of the small margin the window keeps around it for the spring overshoot.
private val CardW = 480.dp
private val CardH = 130.dp
private val LyricsW = 280.dp
private val IdleW = 300.dp
private val IdleH = 68.dp
private val DotW = 64.dp
private val DotH = 16.dp
private val Margin = 24.dp
private val DotMargin = 8.dp
private val TopGap = 6.dp
private val Base = Color(0xFF0E0F13)

/**
 * The music island: its own always-on-top window at the top centre of the screen, outside the app.
 * It rests as a small dot; hovering or tapping it lets a liquid-glass card drop down with the song,
 * skip / play buttons, progress and a lyrics button that shows a few lines beside the card. A click on
 * the song opens the full player in the main window. The whole capsule stays centred: opening the lyrics
 * widens it equally on both sides.
 *
 * The window is a native Windows "layered" window with per-pixel alpha, fed from an offscreen Compose scene:
 * smooth anti-aliased edges, a soft shadow, no background, and clicks pass through every transparent pixel.
 * It works the same whether the app draws on the GPU or the CPU, and costs next to nothing while nothing moves.
 */
@Composable
fun MusicIslandWindow(player: PlayerController, onOpenPlayer: () -> Unit) {
    val open by androidx.compose.runtime.rememberUpdatedState(onOpenPlayer)
    androidx.compose.runtime.DisposableEffect(player) {
        // The island is a bonus: if its native window cannot start on this PC, the app carries on without it.
        val host = runCatching { IslandHost(player) { open() } }
            .onFailure { com.k4music.desktop.AppLog.w("Island", "The music island could not start", it) }.getOrNull()
        onDispose { runCatching { host?.close() } }
    }
}

@Suppress("FunctionName")
private interface LayeredUser32 : com.sun.jna.Library {
    fun GetWindowLongPtrW(hwnd: com.sun.jna.Pointer, index: Int): com.sun.jna.Pointer
    fun SetWindowLongPtrW(hwnd: com.sun.jna.Pointer, index: Int, value: com.sun.jna.Pointer): com.sun.jna.Pointer?
    fun GetForegroundWindow(): com.sun.jna.Pointer?
    fun GetWindowRect(hwnd: com.sun.jna.Pointer, rect: com.sun.jna.Pointer): Boolean
    fun GetWindowThreadProcessId(hwnd: com.sun.jna.Pointer, pid: com.sun.jna.ptr.IntByReference): Int
    fun GetClassNameW(hwnd: com.sun.jna.Pointer, text: CharArray, max: Int): Int
    fun ShowWindow(hwnd: com.sun.jna.Pointer, command: Int): Boolean
    fun UpdateLayeredWindow(
        hwnd: com.sun.jna.Pointer, hdcDst: com.sun.jna.Pointer?, pptDst: com.sun.jna.Pointer?, size: com.sun.jna.Pointer,
        hdcSrc: com.sun.jna.Pointer, pptSrc: com.sun.jna.Pointer, key: Int, blend: com.sun.jna.Pointer, flags: Int
    ): Boolean
}

@Suppress("FunctionName")
private interface LayeredGdi32 : com.sun.jna.Library {
    fun CreateCompatibleDC(dc: com.sun.jna.Pointer?): com.sun.jna.Pointer?
    fun CreateDIBSection(
        dc: com.sun.jna.Pointer?, info: com.sun.jna.Pointer, usage: Int, bits: com.sun.jna.ptr.PointerByReference,
        section: com.sun.jna.Pointer?, offset: Int
    ): com.sun.jna.Pointer?
    fun SelectObject(dc: com.sun.jna.Pointer, obj: com.sun.jna.Pointer): com.sun.jna.Pointer?
    fun DeleteObject(obj: com.sun.jna.Pointer): Boolean
    fun DeleteDC(dc: com.sun.jna.Pointer): Boolean
}

/** The window, the offscreen scene it shows, and the plumbing for mouse input and redraws. */
private class IslandHost(player: PlayerController, onOpenPlayer: () -> Unit) {
    private val screen = java.awt.GraphicsEnvironment.getLocalGraphicsEnvironment().defaultScreenDevice.defaultConfiguration
    private val scale = screen.defaultTransform.scaleX
    private val windowDp = CardW + LyricsW * 2 + Margin * 2
    private val width = windowDp.value.toInt()
    private val height = (TopGap + CardH + Margin).value.toInt()
    private val pxW = (width * scale).toInt()
    private val pxH = (height * scale).toInt()
    private val user32 = com.sun.jna.Native.load("user32", LayeredUser32::class.java)
    private val gdi32 = com.sun.jna.Native.load("gdi32", LayeredGdi32::class.java)

    private val canvas = javax.swing.JPanel(null).apply { isOpaque = false }
    private val window = javax.swing.JWindow().apply {
        isAlwaysOnTop = true
        focusableWindowState = false
        contentPane = canvas
        val bounds = screen.bounds
        setBounds(bounds.x + (bounds.width - this@IslandHost.width) / 2, bounds.y, this@IslandHost.width, this@IslandHost.height)
    }

    /** Whether pointing at the dot opens it (a setting). Declared before the scene: the scene composes as soon as it is made. */
    private var hoverOpens by androidx.compose.runtime.mutableStateOf(Settings.islandHoverOpen)

    private val scene = androidx.compose.ui.ImageComposeScene(pxW, pxH, Density(scale.toFloat()), coroutineContext = kotlinx.coroutines.Dispatchers.Swing) {
        K4Theme(dark = true, transparent = true) {
            CompositionLocalProvider(LocalPlayer provides player, LocalWindowActive provides true) {
                IslandRoot(player, onOpenPlayer, windowW = windowDp, hoverOpens = hoverOpens)
            }
        }
    }

    private lateinit var hwnd: com.sun.jna.Pointer
    private var memDc: com.sun.jna.Pointer? = null
    private var dib: com.sun.jna.Pointer? = null
    private var bits: com.sun.jna.Pointer? = null
    private val position = com.sun.jna.Memory(8)
    private val size = com.sun.jna.Memory(8).apply { setInt(0, pxW); setInt(4, pxH) }
    private val origin = com.sun.jna.Memory(8).apply { setInt(0, 0); setInt(4, 0) }
    private val blend = com.sun.jna.Memory(4).apply { setByte(0, 0); setByte(1, 0); setByte(2, 255.toByte()); setByte(3, 1) } // source over, constant 255, per-pixel alpha
    private val info = com.sun.jna.Memory(44).apply {
        clear(); setInt(0, 40); setInt(4, pxW); setInt(8, -pxH); setShort(12, 1); setShort(14, 32) // top-down 32-bit
    }
    private var hidden = false
    private var polls = 0
    private val ownPid = ProcessHandle.current().pid().toInt()
    private val rect = com.sun.jna.Memory(16)
    private val classText = CharArray(64)
    private val ticker = javax.swing.Timer(16) {
        if (polls++ % 30 == 0) followForeground()
        if (!hidden) redraw()
    }

    private fun followForeground() {
        runCatching {
            val front = user32.GetForegroundWindow()
            var fullScreen = false
            if (front != null) {
                val pid = com.sun.jna.ptr.IntByReference()
                user32.GetWindowThreadProcessId(front, pid)
                val name = String(classText, 0, user32.GetClassNameW(front, classText, classText.size).coerceAtLeast(0))
                val desktop = name == "Progman" || name == "WorkerW" || name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd"
                if (pid.value != ownPid && !desktop) {
                    // another app is in front: only a full-screen one matters
                    if (user32.GetWindowRect(front, rect)) {
                        val b = screen.bounds
                        fullScreen = rect.getInt(0) <= (b.x * scale).toInt() + 1 && rect.getInt(4) <= (b.y * scale).toInt() + 1 &&
                            rect.getInt(8) >= ((b.x + b.width) * scale).toInt() - 1 && rect.getInt(12) >= ((b.y + b.height) * scale).toInt() - 1
                    }
                }
            }
            hoverOpens = Settings.islandHoverOpen
            val hide = fullScreen && Settings.islandHideFullscreen
            if (hide != hidden) {
                hidden = hide
                user32.ShowWindow(hwnd, if (hide) 0 else 8 /* SW_HIDE, SW_SHOWNA */)
                if (!hide) redraw(force = true)
            }
        }
    }
    private val startNanos = System.nanoTime()
    private var activeUntil = 0L
    private var lastDrawn = 0L

    init {
        // Any failure while starting tears down what was already made; the caller then runs without an island.
        try { start() } catch (t: Throwable) { runCatching { close() }; throw t }
    }

    private fun start() {
        window.isVisible = true
        hwnd = com.sun.jna.Native.getComponentPointer(window)
        // Layered (per-pixel alpha), tool window (no taskbar button), never takes focus.
        val style = com.sun.jna.Pointer.nativeValue(user32.GetWindowLongPtrW(hwnd, -20))
        user32.SetWindowLongPtrW(hwnd, -20, com.sun.jna.Pointer.createConstant(style or 0x80000L or 0x80L or 0x08000000L))
        val dc = gdi32.CreateCompatibleDC(null)
        val out = com.sun.jna.ptr.PointerByReference()
        val section = gdi32.CreateDIBSection(dc, info, 0, out, null, 0)
        if (dc == null || section == null) {
            section?.let { gdi32.DeleteObject(it) }
            dc?.let { gdi32.DeleteDC(it) }
            throw IllegalStateException("Island bitmap could not be created")
        }
        memDc = dc
        dib = section
        bits = out.value
        gdi32.SelectObject(dc, section)
        redraw(force = true)
        canvas.addMouseListener(object : java.awt.event.MouseAdapter() {
            override fun mouseEntered(e: java.awt.event.MouseEvent) = send(PointerEventType.Enter, e)
            override fun mouseExited(e: java.awt.event.MouseEvent) = send(PointerEventType.Exit, e)
            override fun mousePressed(e: java.awt.event.MouseEvent) = send(PointerEventType.Press, e, pressed = javax.swing.SwingUtilities.isLeftMouseButton(e))
            override fun mouseReleased(e: java.awt.event.MouseEvent) = send(PointerEventType.Release, e)
        })
        canvas.addMouseMotionListener(object : java.awt.event.MouseMotionAdapter() {
            override fun mouseMoved(e: java.awt.event.MouseEvent) = send(PointerEventType.Move, e)
            override fun mouseDragged(e: java.awt.event.MouseEvent) = send(PointerEventType.Move, e, pressed = javax.swing.SwingUtilities.isLeftMouseButton(e))
        })
        ticker.start()
    }

    private fun send(type: PointerEventType, e: java.awt.event.MouseEvent, pressed: Boolean = false) {
        scene.sendPointerEvent(
            type, Offset((e.x * scale).toFloat(), (e.y * scale).toFloat()),
            buttons = PointerButtons(isPrimaryPressed = pressed),
            button = if (javax.swing.SwingUtilities.isLeftMouseButton(e)) PointerButton.Primary else null
        )
        redraw(input = true)
    }

    /**
     * Draws a frame while something moves, and about once a second otherwise. The scene reports state changes as
     * "invalidations" but not a spring still waiting for its next frame, so after any change or mouse event frames
     * keep coming for 1.5 s, which is longer than the slowest animation.
     * Each frame is drawn once, on a transparent background, so its pixels already carry premultiplied alpha.
     */
    private fun redraw(force: Boolean = false, input: Boolean = false) {
        val now = System.nanoTime()
        val changed = scene.hasInvalidations()
        if (changed || input) activeUntil = now + 1_500_000_000L
        if (!force && !changed && now > activeUntil && now - lastDrawn < 1_000_000_000L) return
        lastDrawn = now
        val info = org.jetbrains.skia.ImageInfo(pxW, pxH, org.jetbrains.skia.ColorType.BGRA_8888, org.jetbrains.skia.ColorAlphaType.PREMUL)
        // The scene is drawn on a transparent background, so its pixels already carry premultiplied alpha, which is what Windows wants.
        val pixels = scene.render(now - startNanos).use { image ->
            org.jetbrains.skia.Bitmap.makeFromImage(image).use { it.readPixels(info, pxW * 4, 0, 0) }
        } ?: return
        bits?.write(0, pixels, 0, pixels.size)
        user32.UpdateLayeredWindow(hwnd, null, null, size, memDc!!, origin, 0, blend, 2 /* ULW_ALPHA */)
    }

    fun close() {
        ticker.stop()
        scene.close()
        window.dispose()
        dib?.let { gdi32.DeleteObject(it) }
        memDc?.let { gdi32.DeleteDC(it) }
    }
}

/** What the island shows: the dot and the card, with their open / fold logic; also tells the window how big to be. */
@Composable
internal fun IslandRoot(
    player: PlayerController, onOpenPlayer: () -> Unit,
    onWindowSize: (DpSize) -> Unit = {}, onShape: ((Dp, Dp, Dp, Dp) -> Unit)? = null, background: Color = Color.Transparent,
    windowW: Dp? = null, hoverOpens: Boolean = true
) {
    val playback by player.state.collectAsState()
    val track = playback.current
    // Developer check: -Dk4.islandPinned=1 keeps the card open (so it can be photographed without a mouse).
    val pinned = remember { System.getProperty("k4.islandPinned") != null }
    var expanded by remember { mutableStateOf(pinned) }
    var showLyrics by remember { mutableStateOf(pinned) }
    // The window grows before the card opens and shrinks back only after the card has folded away.
    var windowOpen by remember { mutableStateOf(pinned) }
    val hover = remember { MutableInteractionSource() }
    val hovered by hover.collectIsHoveredAsState()

    // Pointing at the dot (if the setting is on) or a click opens it; it folds the instant the pointer leaves.
    LaunchedEffect(hovered, hoverOpens, expanded) {
        if (pinned) return@LaunchedEffect
        if (hovered && (hoverOpens || expanded)) expanded = true else expanded = false
    }
    LaunchedEffect(expanded) {
        if (expanded) windowOpen = true else { delay(900); windowOpen = false }
    }

    val cardW = if (track == null) IdleW else CardW
    val cardH = if (track == null) IdleH else CardH
    // The controls card is always dead centre; lyrics hang off its right side, so the window is symmetric.
    val reach = if (track != null && showLyrics) LyricsW else 0.dp
    val windowSize = if (windowOpen) DpSize(cardW + reach * 2 + Margin * 2, TopGap + cardH + Margin) else DpSize(DotW + DotMargin * 2, TopGap + DotH + DotMargin)
    LaunchedEffect(windowSize) { onWindowSize(windowSize) }

    Box(Modifier.fillMaxSize().background(background).hoverable(hover), contentAlignment = Alignment.TopStart) {
        // The dot is tiny; a nearly invisible pad around it (alpha 1/255, so Windows still sends it clicks) makes it easy to hit.
        if (!expanded) Box(
            Modifier.offset(x = ((windowW ?: windowSize.width) - DotW * 3) / 2)
                .size(DotW * 3, TopGap + DotH + 14.dp)
                .background(Color.Black.copy(alpha = 1f / 255f))
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { expanded = true }
        )
        GlassCard(
            player, track, playback.playing, playback.buffering, playback.durationSeconds,
            expanded, showLyrics && track != null, cardW, cardH, windowW ?: windowSize.width,
            onTap = { expanded = true },
            onLyrics = { showLyrics = !showLyrics },
            onOpen = { expanded = false; onOpenPlayer() },
            onShape = onShape
        )
    }
}

/** The dot and the card are one shape: it stretches from a dot to the card with a springy, liquid overshoot. */
@Composable
private fun GlassCard(
    player: PlayerController, track: Track?, playing: Boolean, buffering: Boolean, duration: Double,
    expanded: Boolean, showLyrics: Boolean, cardW: Dp, cardH: Dp, windowW: Dp,
    onTap: () -> Unit, onLyrics: () -> Unit, onOpen: () -> Unit, onShape: ((Dp, Dp, Dp, Dp) -> Unit)? = null
) {
    val calm = com.k4music.desktop.prefs.Settings.reducedMotion
    // Liquid stagger: opening, the width stretches first and the height follows a beat later; folding it is the
    // other way round. In between the card is a long, thin capsule, which is what makes it read as liquid.
    var widthOpen by remember { mutableStateOf(false) }
    var heightOpen by remember { mutableStateOf(false) }
    LaunchedEffect(expanded) {
        if (calm) { widthOpen = expanded; heightOpen = expanded; return@LaunchedEffect }
        if (expanded) { widthOpen = true; delay(70); heightOpen = true } else { heightOpen = false; delay(110); widthOpen = false }
    }
    // The dot swells for a moment when the song changes, and grows in from nothing when the island first appears.
    var bump by remember { mutableStateOf(false) }
    LaunchedEffect(track?.id) {
        if (track != null && !calm) { bump = true; delay(260); bump = false }
    }
    var appeared by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { appeared = true }
    val appear by animateFloatAsState(
        if (appeared) 1f else 0f,
        if (calm) tween(1) else spring(dampingRatio = 0.55f, stiffness = Spring.StiffnessLow), label = "islandAppear"
    )
    val springBase by animateDpAsState(
        if (widthOpen) cardW else if (bump && !expanded) DotW + 22.dp else DotW,
        if (calm) tween(120) else spring(dampingRatio = 0.58f, stiffness = Spring.StiffnessMediumLow), label = "islandW"
    )
    val springHeight by animateDpAsState(
        if (heightOpen) cardH else if (bump && !expanded) DotH + 3.dp else DotH,
        if (calm) tween(120) else spring(dampingRatio = 0.52f, stiffness = Spring.StiffnessLow), label = "islandH"
    )
    val reach by animateDpAsState(if (expanded && showLyrics) LyricsW else 0.dp, if (calm) tween(120) else spring(dampingRatio = 0.78f, stiffness = Spring.StiffnessMediumLow), label = "islandReach")
    // A bouncy spring can swing below zero while folding; a card never gets smaller than a sliver of the dot.
    val grow = appear.coerceIn(0.15f, 1.2f)
    val baseWidth = (springBase * grow).coerceAtLeast(DotW * 0.4f)
    val width = baseWidth + reach.coerceAtLeast(0.dp)
    val left = (windowW - width) / 2
    val height = (springHeight * grow).coerceAtLeast(DotH * 0.5f)
    val sweep by animateFloatAsState(if (expanded) 1f else 0f, if (calm) tween(1) else tween(720, easing = FastOutSlowInEasing), label = "islandSheen")
    val progress by animateFloatAsState(if (expanded) 1f else 0f, tween(if (calm) 100 else 320), label = "islandProgress")
    val p = progress.coerceIn(0f, 1f)
    val tint = rememberArtworkColor(track?.thumbnailUrl)
    val radius = lerpDp(DotH / 2, 34.dp, p).coerceIn(0.dp, height / 2)
    val shape = RoundedCornerShape(radius)
    androidx.compose.runtime.SideEffect { onShape?.invoke(left, width, height, radius) }
    val rim = Brush.linearGradient(listOf(Color.White.copy(alpha = 0.55f), Color.White.copy(alpha = 0.06f), Color.White.copy(alpha = 0.26f)))

    Box(
        Modifier.padding(top = TopGap).offset(x = left).size(width, height)
            .shadow(lerpDp(2.dp, 18.dp, p), shape, clip = false, ambientColor = Color.Black, spotColor = tint)
            .clip(shape)
            .background(Brush.linearGradient(listOf(lerp(Base, tint, 0.62f), Base, lerp(Base, tint, 0.34f))))
            .drawWithContent {
                drawContent()
                // A band of light sliding across the glass as it opens (and back as it folds).
                val travel = size.width + 320f
                val x = -160f + travel * sweep
                val strength = kotlin.math.sin(Math.PI * sweep).toFloat().coerceIn(0f, 1f) * 0.30f
                if (strength > 0.01f) drawRect(
                    Brush.linearGradient(
                        listOf(Color.Transparent, Color.White.copy(alpha = strength), Color.Transparent),
                        start = Offset(x, 0f), end = Offset(x + 160f, size.height)
                    )
                )
            }
            .border(1.dp, rim, shape)
            .clickable(enabled = !expanded, onClick = onTap),
        contentAlignment = Alignment.TopStart
    ) {
        // Liquid glass: the cover, soft, glowing through; a bright sheen across the top edge.
        if (p > 0.05f && track?.thumbnailUrl != null) {
            SoftCover(track.thumbnailUrl, Modifier.wrapContentSize(Alignment.TopStart, unbounded = true).size(cardW + LyricsW, cardH).alpha(0.5f * p))
        }
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.20f * p), Color.Transparent, Color.Black.copy(alpha = 0.18f * p)))))
        if (p > 0.45f) Box(
            Modifier.wrapContentSize(Alignment.TopStart, unbounded = true).size(if (track != null) cardW + LyricsW else cardW, cardH)
                .graphicsLayer {
                    // Content settles in: a little smaller and lower at first, then up to size.
                    val k = ((p - 0.45f) / 0.55f).coerceIn(0f, 1f)
                    alpha = k
                    scaleX = 0.95f + 0.05f * k; scaleY = 0.95f + 0.05f * k
                    translationY = (1f - k) * 10f
                    transformOrigin = TransformOrigin(0.25f, 0f)
                }
        ) {
            if (track != null) IslandBody(player, track, playing, buffering, duration, showLyrics, onLyrics, onOpen) else IdleBody()
        }
    }
}

private fun lerpDp(a: Dp, b: Dp, t: Float) = a + (b - a) * t

@Composable
private fun IdleBody() {
    Row(
        Modifier.fillMaxSize().padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        Box(Modifier.size(38.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
            Icon(painterResource(Res.drawable.musical_notes), null, Modifier.size(20.dp), tint = Color.White)
        }
        Column {
            Text(stringResource(Res.string.app_name), color = Color.White, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, maxLines = 1)
            Text(stringResource(Res.string.desktop_nothing_playing), color = Color.White.copy(alpha = 0.64f), style = MaterialTheme.typography.bodySmall, maxLines = 1)
        }
    }
}

@Composable
private fun IslandBody(
    player: PlayerController, track: Track, playing: Boolean, buffering: Boolean, duration: Double,
    showLyrics: Boolean, onLyrics: () -> Unit, onOpen: () -> Unit
) {
    Row(Modifier.fillMaxSize()) {
        Column(Modifier.width(CardW).fillMaxHeight().padding(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 8.dp)) {
            Row(Modifier.fillMaxWidth().height(64.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                // The song: a click anywhere on cover or title opens the full player.
                Row(
                    Modifier.weight(1f).clip(RoundedCornerShape(16.dp)).clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onOpen),
                    verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    Artwork(track.thumbnailUrl, 64.dp, Modifier.size(64.dp), corner = 16.dp, person = false)
                    Column(Modifier.weight(1f)) {
                        Text(track.title, color = Color.White, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(track.artists.orEmpty(), color = Color.White.copy(alpha = 0.66f), style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                IslandButton(Res.drawable.play_skip_back, stringResource(Res.string.previous_track), 34.dp, 18.dp, false) { player.previous() }
                Box(
                    Modifier.size(44.dp).clip(CircleShape).background(Color.White).clickable(role = androidx.compose.ui.semantics.Role.Button) { player.togglePlay() },
                    contentAlignment = Alignment.Center
                ) {
                    if (buffering) CircularProgressIndicator(Modifier.size(20.dp), color = Color.Black, strokeWidth = 2.dp)
                    else Icon(
                        painterResource(if (playing) Res.drawable.pause else Res.drawable.play),
                        stringResource(if (playing) Res.string.pause else Res.string.play), Modifier.size(24.dp), tint = Color.Black
                    )
                }
                IslandButton(Res.drawable.play_skip_forward, stringResource(Res.string.next_track), 34.dp, 18.dp, false) { player.next() }
                IslandButton(Res.drawable.text, stringResource(Res.string.lyrics), 34.dp, 17.dp, showLyrics, onLyrics)
            }
            PlayerSeek(player, duration, true, Modifier.padding(top = 6.dp))
        }
        if (showLyrics) {
            Box(Modifier.padding(vertical = 18.dp).width(1.dp).fillMaxHeight().background(Color.White.copy(alpha = 0.14f)))
            MiniLyrics(Modifier.width(LyricsW - 1.dp).fillMaxHeight().padding(vertical = 6.dp, horizontal = 6.dp))
        }
    }
}

@Composable
private fun IslandButton(icon: DrawableResource, label: String, box: Dp, iconSize: Dp, active: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.size(box).clip(CircleShape).background(if (active) Color.White.copy(alpha = 0.22f) else Color.Transparent)
            .clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center
    ) { Icon(painterResource(icon), label, Modifier.size(iconSize), tint = Color.White) }
}
