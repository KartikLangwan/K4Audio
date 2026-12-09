package com.k4music.desktop

import androidx.compose.ui.awt.ComposeWindow
import com.k4music.desktop.player.Track
import com.sun.jna.Callback
import com.sun.jna.CallbackReference
import com.sun.jna.Function
import com.sun.jna.Library
import com.sun.jna.Memory
import com.sun.jna.Native
import com.sun.jna.Pointer
import com.sun.jna.WString
import com.sun.jna.ptr.PointerByReference

/**
 * Windows "System Media Transport Controls": the media session Windows shows in the volume flyout, on the
 * lock screen, on Bluetooth and keyboard media keys, and that other apps read (lyrics tools, wallpaper and
 * overlay apps, Xbox Game Bar, "now playing" widgets). It carries title, artist, album, cover, play state and
 * the timeline (position and length), and sends play, pause, next and previous back to K4 Audio.
 *
 * It is called through JNA, like [Taskbar]. The order of the interface methods below (their "slot" in the
 * vtable) was read from Windows' own metadata (Windows.Media.winmd). Everything runs on the UI thread, and
 * anything unavailable leaves the app working without a media session.
 */
object Smtc {
    @Suppress("FunctionName")
    private interface Combase : Library {
        fun RoInitialize(type: Int): Int
        fun RoGetActivationFactory(classId: Pointer, iid: Taskbar.Guid, out: PointerByReference): Int
        fun RoActivateInstance(classId: Pointer, out: PointerByReference): Int
        fun WindowsCreateString(source: WString, length: Int, out: PointerByReference): Int
        fun WindowsDeleteString(hstring: Pointer?): Int
    }

    fun interface QueryInterfaceCallback : Callback { fun invoke(self: Pointer, riid: Pointer, out: Pointer): Int }
    fun interface RefCallback : Callback { fun invoke(self: Pointer): Int }
    fun interface InvokeCallback : Callback { fun invoke(self: Pointer, sender: Pointer?, args: Pointer?): Int }

    private val combase by lazy { runCatching { Native.load("combase", Combase::class.java) }.getOrNull() }

    private const val S_OK = 0
    private const val E_NOINTERFACE = 0x80004002.toInt()
    private val ptr = Native.POINTER_SIZE.toLong()

    // Interface ids (Windows.Media.winmd).
    private const val IID_INTEROP = "DDB0472D-C911-4A1F-86D9-DC3D71A95F5A"
    private const val IID_SMTC = "99FA3FF4-1742-42A6-902E-087D41F965EC"
    private const val IID_SMTC2 = "EA98D2F6-7F3C-4AF2-A586-72889808EFB1"
    private const val IID_MUSIC2 = "00368462-97D3-44B9-B00F-008AFCEFAF18"
    private const val IID_TIMELINE = "5125316A-C3A2-475B-8507-93534DC88F15"
    private const val IID_STREAM_REF_STATICS = "857309DC-3FBF-4E7D-986F-EF3B1A07A964"
    private const val IID_URI_FACTORY = "44A9796F-723E-4FDF-A218-033E75B0C084"

    // MediaPlaybackStatus
    private const val STATUS_CLOSED = 0
    private const val STATUS_CHANGING = 1
    private const val STATUS_PLAYING = 3
    private const val STATUS_PAUSED = 4

    /** True once Windows accepted the session; the taskbar then leaves media keys to it (no double handling). */
    @Volatile var active = false
        private set

    private var smtc: Pointer? = null
    private var smtc2: Pointer? = null
    private var updater: Pointer? = null
    private var timeline: Pointer? = null
    private var shownTrackId: String? = null

    // The button handler is a tiny COM object built by hand; the callbacks must stay referenced.
    private var cbQuery: QueryInterfaceCallback? = null
    private var cbAddRef: RefCallback? = null
    private var cbRelease: RefCallback? = null
    private var cbInvoke: InvokeCallback? = null
    /** IUnknown, IAgileObject (callable on any thread) and the event's own interface, TypedEventHandler<SMTC, ButtonPressedEventArgs>. */
    private val answers by lazy {
        listOf(
            Taskbar.Guid("00000000-0000-0000-C000-000000000046"),
            Taskbar.Guid("94EA2B94-E9CC-49E0-C0FF-EE64CA8F5B90"),
            Taskbar.Guid("0557E996-7B23-5BAE-AA81-EA0D671143A4")
        )
    }
    private var handlerObject: Memory? = null
    private var handlerTable: Memory? = null

    /** [onButton] gets Windows' button number: 0 play, 1 pause, 2 stop, 6 next, 7 previous. */
    fun attach(window: ComposeWindow, onButton: (Int) -> Unit) {
        if (smtc != null) return
        runCatching {
            val c = combase ?: return
            c.RoInitialize(1) // multithreaded; "already initialised" results are fine
            val factory = factory(c, "Windows.Media.SystemMediaTransportControls", IID_INTEROP) ?: return
            val out = PointerByReference()
            val hr = call(factory, 6, Pointer(window.windowHandle), Taskbar.Guid(IID_SMTC), out) // GetForWindow
            release(factory)
            if (hr != S_OK || out.value == null) { AppLog.w("Smtc", "Windows refused the media session (0x${hr.toUInt().toString(16)})"); return }
            val controls = out.value
            smtc = controls
            call(controls, 11, 1) // IsEnabled
            call(controls, 13, 1) // IsPlayEnabled
            call(controls, 17, 1) // IsPauseEnabled
            call(controls, 25, 1) // IsPreviousEnabled
            call(controls, 27, 1) // IsNextEnabled
            val display = PointerByReference()
            call(controls, 8, display) // DisplayUpdater
            updater = display.value
            val second = PointerByReference()
            if (call(controls, 0, Taskbar.Guid(IID_SMTC2), second) == S_OK) smtc2 = second.value
            hook(controls, onButton)
            active = true
            AppLog.i("Smtc", "Media session ready")
        }.onFailure { AppLog.w("Smtc", "Media session unavailable", it) }
    }

    /** Tells Windows (and every app reading the session) what is playing; call when the song or play state changes. */
    fun update(track: Track?, playing: Boolean, buffering: Boolean, durationSeconds: Double, positionSeconds: Double) {
        val controls = smtc ?: return
        val du = updater ?: return
        runCatching {
            if (track == null) {
                call(controls, 7, STATUS_CLOSED) // PlaybackStatus
                call(du, 16) // ClearAll
                call(du, 17) // Update
                shownTrackId = null
                return
            }
            if (shownTrackId != track.id) {
                shownTrackId = track.id
                call(du, 7, 1) // Type = Music
                val music = PointerByReference()
                call(du, 12, music) // MusicProperties
                music.value?.let { props ->
                    withString(track.title) { call(props, 7, it) } // Title
                    withString(track.artists.orEmpty()) { call(props, 11, it) } // Artist
                    withString(track.artists.orEmpty()) { call(props, 9, it) } // AlbumArtist
                    track.album?.takeIf { it.isNotBlank() }?.let { album ->
                        val second = PointerByReference()
                        if (call(props, 0, Taskbar.Guid(IID_MUSIC2), second) == S_OK) {
                            withString(album) { call(second.value, 7, it) } // AlbumTitle
                            release(second.value)
                        }
                    }
                    release(props)
                }
                thumbnail(du, track.thumbnailUrl)
                call(du, 17) // Update
            }
            call(controls, 7, when { buffering -> STATUS_CHANGING; playing -> STATUS_PLAYING; else -> STATUS_PAUSED })
            timeline(durationSeconds, positionSeconds)
        }.onFailure { AppLog.w("Smtc", "Media session update failed", it) }
    }

    /** Length and position, so lyrics apps and the Windows flyout can show and follow the song. */
    fun timeline(durationSeconds: Double, positionSeconds: Double) {
        val second = smtc2 ?: return
        runCatching {
            if (timeline == null) {
                val created = PointerByReference()
                val c = combase ?: return
                val instance = withHString("Windows.Media.SystemMediaTransportControlsTimelineProperties") { c.RoActivateInstance(it, created) }
                if (instance != S_OK) return
                val typed = PointerByReference()
                val hr = call(created.value, 0, Taskbar.Guid(IID_TIMELINE), typed)
                release(created.value)
                if (hr != S_OK) return
                timeline = typed.value
            }
            val t = timeline ?: return
            fun ticks(seconds: Double) = (seconds.coerceAtLeast(0.0) * 10_000_000).toLong() // TimeSpan = 100 ns ticks
            val end = ticks(durationSeconds)
            call(t, 7, 0L) // StartTime
            call(t, 9, end) // EndTime
            call(t, 11, 0L) // MinSeekTime
            call(t, 13, end) // MaxSeekTime
            call(t, 15, ticks(positionSeconds.coerceAtMost(durationSeconds.takeIf { it > 0 } ?: positionSeconds))) // Position
            call(second, 12, t) // UpdateTimelineProperties
        }.onFailure { AppLog.w("Smtc", "Media timeline update failed", it) }
    }

    // ---- cover ----

    private fun thumbnail(du: Pointer, url: String?) {
        if (url.isNullOrBlank() || !url.startsWith("https://")) return
        val c = combase ?: return
        val uriFactory = factory(c, "Windows.Foundation.Uri", IID_URI_FACTORY) ?: return
        val statics = factory(c, "Windows.Storage.Streams.RandomAccessStreamReference", IID_STREAM_REF_STATICS)
        try {
            if (statics == null) return
            val uri = PointerByReference()
            if (withString(url) { call(uriFactory, 6, it, uri) } != S_OK) return // CreateUri
            val reference = PointerByReference()
            if (call(statics, 7, uri.value, reference) == S_OK) call(du, 11, reference.value) // CreateFromUri, put_Thumbnail
            release(reference.value); release(uri.value)
        } finally {
            release(uriFactory); release(statics)
        }
    }

    // ---- button presses ----

    /**
     * add_ButtonPressed with a hand-made COM delegate: slots QueryInterface, AddRef, Release, Invoke.
     * (The event interface's id is the Windows "parameterized interface" hash of its signature; the method was
     * checked against a known Windows id, IIterable<String>.)
     */
    private fun hook(controls: Pointer, onButton: (Int) -> Unit) {
        answers.size // build the interface ids now, not inside a callback
        cbQuery = QueryInterfaceCallback { self, riid, out ->
            // Only the interfaces this object really is: answering "yes" to anything else (weak references,
            // marshalling...) would make Windows call methods it does not have.
            val asked = riid.getByteArray(0, 16)
            if (answers.any { it.pointer.getByteArray(0, 16).contentEquals(asked) }) {
                out.setPointer(0, self)
                S_OK
            } else {
                E_NOINTERFACE
            }
        }
        cbAddRef = RefCallback { 2 }
        cbRelease = RefCallback { 1 }
        cbInvoke = InvokeCallback { _, _, args ->
            runCatching {
                if (args != null) {
                    val button = Memory(4)
                    Function.getFunction(args.getPointer(0).getPointer(6 * ptr)).invokeInt(arrayOf(args, button)) // get_Button
                    val value = button.getInt(0)
                    javax.swing.SwingUtilities.invokeLater { onButton(value) }
                }
            }
            S_OK
        }
        val table = Memory(4 * ptr)
        table.setPointer(0, CallbackReference.getFunctionPointer(cbQuery!!))
        table.setPointer(ptr, CallbackReference.getFunctionPointer(cbAddRef!!))
        table.setPointer(2 * ptr, CallbackReference.getFunctionPointer(cbRelease!!))
        table.setPointer(3 * ptr, CallbackReference.getFunctionPointer(cbInvoke!!))
        val handler = Memory(ptr)
        handler.setPointer(0, table)
        handlerTable = table
        handlerObject = handler
        val token = Memory(8)
        val hr = call(controls, 32, handler, token) // add_ButtonPressed
        if (hr != S_OK) AppLog.w("Smtc", "Windows refused the button handler (0x${hr.toUInt().toString(16)})")
    }

    // ---- COM helpers ----

    /** Calls vtable [slot] of [obj] (slots 0..2 are IUnknown, 3..5 IInspectable); returns the HRESULT. */
    private fun call(obj: Pointer?, slot: Int, vararg args: Any?): Int {
        if (obj == null) return E_NOINTERFACE
        val function = Function.getFunction(obj.getPointer(0).getPointer(slot * ptr))
        return function.invokeInt(arrayOf<Any?>(obj, *args))
    }

    private fun release(obj: Pointer?) { if (obj != null) call(obj, 2) }

    private fun factory(c: Combase, className: String, iid: String): Pointer? {
        val out = PointerByReference()
        val hr = withHString(className) { c.RoGetActivationFactory(it, Taskbar.Guid(iid), out) }
        return if (hr == S_OK) out.value else null
    }

    private fun <T> withHString(text: String, block: (Pointer) -> T): T {
        val c = combase ?: error("combase is not available")
        val out = PointerByReference()
        check(c.WindowsCreateString(WString(text), text.length, out) == S_OK) { "WindowsCreateString failed" }
        val handle = out.value
        try { return block(handle) } finally { c.WindowsDeleteString(handle) }
    }

    private fun withString(text: String, block: (Pointer) -> Int): Int = withHString(text, block)
}
