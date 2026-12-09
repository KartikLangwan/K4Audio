# Android bug audit: K4 Audio (read-only)

Scope: `app/src/main/AndroidManifest.xml`, `app/build.gradle.kts`, `k4/PhoneTransfer.kt`, `k4/SaavnKeys.kt`, `k4/JioSaavnApi.kt`, `k4/JioSaavnBridge.kt`, `ui/screens/player/Controls.kt` (A-B loop), `service/PlayerService.kt` (onCreate, onDestroy, notification and foreground paths). Also followed into the code they call: `providers/sync/.../LibraryTransfer.kt`, `SyncCrypto.kt`, `utils/InvincibleService.kt`, `service/ServiceNotifications.kt`, `ui/screens/settings/DatabaseSettings.kt`, `service/PrecacheService.kt`.

No source file was edited and no build was run. No finding is high severity. The four medium items are the ones worth fixing first.

Line numbers refer to the files as they are in the repo today.

---

## Ranked findings

### 1. MEDIUM: library sent to any host named in a QR code
**Where:** `providers/sync/src/main/kotlin/com/k4music/providers/sync/LibraryTransfer.kt:172-175`, reached from `app/src/main/kotlin/com/k4music/android/k4/PhoneTransfer.kt:61`, started from `app/src/main/kotlin/com/k4music/android/ui/screens/settings/DatabaseSettings.kt:204`

```kotlin
for (host in invite.hosts) {
    try {
        Socket().use { socket ->
            socket.connect(InetSocketAddress(host, invite.port), connectTimeoutMs)
```

**What goes wrong:** `Invite.parse` accepts any host string, and the phone sends its likes, playlist names and song titles to whichever host the code names, with no check for a LAN address and no confirmation before the send.

**Scenario:** a poster or message carries a QR code `k4a1;203.0.113.9;9000;...`. The user scans it in Settings, and the library goes to an internet address.

**Fix:** in `Invite.parse`, keep only private or link-local IPv4 hosts, and show the target address in a confirm dialog before `PhoneTransfer.send` runs.

### 2. MEDIUM: 32 MB buffer allocated before authentication on the PC receiver
**Where:** `providers/sync/src/main/kotlin/com/k4music/providers/sync/LibraryTransfer.kt:232-233` (`MAX_BYTES` at line 67, `MAX_CONNECTIONS = 8` at line 68)

```kotlin
check(size in 1..MAX_BYTES) { "Too large" }
unpack(ByteArray(size).also(input::readFully), crypto)
```

**What goes wrong:** the buffer is allocated and filled before `decrypt` checks the key. Up to 8 connections run at once, so an unauthenticated peer on the same network can make the receiver hold about 256 MB.

**Scenario:** during the listen window, a LAN host opens 8 sockets, sends a header of size 32 MB and stalls. The receiver runs out of heap or thrashes GC.

**Fix:** lower the pre-auth cap to what a real library needs, or stream the body through the GCM decrypt and reject it before the full allocation.

### 3. MEDIUM: one exception in onDestroy skips the whole teardown
**Where:** `app/src/main/kotlin/com/k4music/android/service/PlayerService.kt:621-626` (teardown continues through line 644)

```kotlin
runCatching {
    maybeSavePlayerQueue()

    player.removeListener(this)
    player.stop()
    player.release()
```

**What goes wrong:** every teardown step sits inside one `runCatching`. If `maybeSavePlayerQueue()` throws, `player.release()`, `mediaSession.release()`, `unregisterReceiver(notificationActionReceiver)`, the audio-effects release and `coroutineScope.cancel()` never run.

**Scenario:** the queue write fails (database locked or disk full) while the service stops. The ExoPlayer and its audio session stay alive, and the MediaSession and action receiver stay registered until the process dies.

**Fix:** give each step its own `runCatching`, or put the releases in a `try/finally`, so the release steps always run.

### 4. MEDIUM (plausible): JioSaavn resolve budget too small for its sequential probes
**Where:** `app/src/main/kotlin/com/k4music/android/k4/JioSaavnApi.kt:54` (outer budget), `:82-85` (sequential probes), `:144` (3 s probe timeout), `:37-39` (8 s call timeout)

```kotlin
withTimeoutOrNull(12_000) {
    ...
    if (reachable(cand)) return cand
```

**What goes wrong:** the 12 s outer budget has to cover the song-details call (up to 8 s) plus up to three sequential 3 s CDN probes. A slow network can use up the whole budget, so the function returns null even though a lower-quality file would have answered.

**Scenario:** on a slow mobile connection, the details call takes 6 s, and the 320 and 160 kbps probes each time out at 3 s. The 96 kbps file is never tried, the resolve returns null, and the track falls through to another source.

**Fix:** probe the quality candidates in parallel and take the first success, or raise the outer budget above `8 + 3×3` s.

### 5. LOW-MEDIUM (plausible): screen-off path starts foreground without the battery gate
**Where:** `app/src/main/kotlin/com/k4music/android/utils/InvincibleService.kt:75-77` (ungated), with the gate only in `run()` at line 111

```kotlin
Intent.ACTION_SCREEN_OFF -> {
    handler.removeCallbacks(this)
    startForeground()
```

**What goes wrong:** `run()` checks `isAllowedToStartForegroundServices`, but the screen-off branch does not. On Android 12+ without a battery-optimisation exemption, the background start fails, and `ServiceNotifications.kt:85` (`dispatch(onFailure = { s.stopSelf() })`) stops the service.

**Scenario:** the user pauses and locks the phone with no battery whitelist. The paused service is stopped, the queue is saved and the player is released, instead of staying invincible.

**Fix:** check `isAllowedToStartForegroundServices` in `onReceive` before calling `startForeground()`.

### 6. LOW (plausible): notification alert flag is inverted for fixed-id channels
**Where:** `app/src/main/kotlin/com/k4music/android/service/ServiceNotifications.kt:57`

```kotlin
if (notificationId == null) it else it.setOnlyAlertOnce(false)
```

**What goes wrong:** for fixed-id channels (every channel here is `singleNotification = true`), `setOnlyAlertOnce(false)` makes each repost alert. Updates to the Now Playing or Version notification then sound or pop up again. The intended value for an updated fixed-id notification is `true`.

**Scenario:** each track or like change reposts Now Playing, and each repost alerts. The Version channel is `IMPORTANCE_HIGH`, so its reposts ring.

**Fix:** `if (notificationId == null) it else it.setOnlyAlertOnce(true)`.

### 7. LOW: `ServerSocket(0)` binds all interfaces for the whole listen window
**Where:** `providers/sync/src/main/kotlin/com/k4music/providers/sync/LibraryTransfer.kt:193`

```kotlin
private val server = ServerSocket(0)
```

**What goes wrong:** the socket listens on 0.0.0.0, not on the addresses that `localAddresses()` returns. Authentication itself is sound (AES-GCM with a one-time 128-bit key, `SyncCrypto.kt:27-45`), so this exposes reachability and a DoS surface, not data.

**Scenario:** the PC is on a public Wi-Fi while the listen window is open, and anyone on that network can reach the port.

**Fix:** bind to the chosen LAN address, e.g. `ServerSocket(0, 50, InetAddress.getByName(primaryLocalAddress))`.

### 8. LOW (plausible): `runCatching` swallows cancellation in the transfer
**Where:** `app/src/main/kotlin/com/k4music/android/k4/PhoneTransfer.kt:59-65`

```kotlin
runCatching {
    ...
}.getOrElse { Result.Failed(it.message ?: it.javaClass.simpleName) }
```

**What goes wrong:** `runCatching` catches `CancellationException`, so a cancelled send is reported as `Failed` and cancellation is not propagated.

**Scenario:** the user leaves Settings during a transfer, and the coroutine still shows a "transfer failed" toast.

**Fix:** rethrow `CancellationException` before the generic handler. The blocking socket I/O is not interruptible either way.

### 9. LOW (plausible): sleep-timer and other handler posts are never removed
**Where:** `app/src/main/kotlin/com/k4music/android/service/PlayerService.kt:1473-1476` (sleep timer), also `:654` and `:889`; `onDestroy` at `:618-649` has no `handler.removeCallbacksAndMessages`

```kotlin
handler.post {
    player.pause()
    player.stop()
```

**What goes wrong:** a post queued before teardown runs after `player.release()` and calls `pause()`/`stop()` on a released player.

**Scenario:** the sleep timer fires as the service is being destroyed.

**Fix:** call `handler.removeCallbacksAndMessages(null)` in `onDestroy` before the player is released.

### 10. LOW (plausible): A-B loop overshoots B by up to 150 ms
**Where:** `app/src/main/kotlin/com/k4music/android/ui/screens/player/Controls.kt:174-176` (effect at `:171`, reset at `:169-170`)

```kotlin
while (true) {
    if (binder.player.currentPosition >= end) binder.player.seekTo(start)
    kotlinx.coroutines.delay(150)
```

**Not a leak:** the `LaunchedEffect` is cancelled when the composable leaves or `a`/`b` change, and `remember(songId)` clears A and B on a song change. Polling only runs while a loop is set.

**What goes wrong:** the position is checked every 150 ms, so playback runs past B by up to 150 ms before the wrap, which can be audible. If B is set near the end of a song, the wrap can also be late.

**Fix:** poll faster (about 50 ms) or schedule the seek at `end - currentPosition`, and clamp B to the duration.

### 11. LOW (plausible): precache uses `dataSync` without verified Android 15 timeout handling
**Where:** `app/src/main/AndroidManifest.xml:252` (`dataSync`, permission at line 22); `app/src/main/kotlin/com/k4music/android/service/PrecacheService.kt:74` (extends media3 `DownloadService`)

```xml
android:foregroundServiceType="dataSync">
```

**What goes wrong:** on Android 15+, a `dataSync` foreground service has a roughly 6-hour quota per day and must handle `onTimeout()`. If the media3 version in use does not do this, a long precache run can crash.

**Scenario:** a precache run that goes on past six hours.

**Fix:** verify that the media3 `DownloadService` in use handles `onTimeout`; if not, override it to stop cleanly.

### 12. LOW: hardcoded Google API keys in source
**Where:** `providers/innertube/src/main/kotlin/com/k4music/providers/innertube/Innertube.kt:103`; `providers/innertube/src/main/kotlin/com/k4music/providers/innertube/models/Context.kt:145`, `:163`, `:177`

```kotlin
private const val API_KEY = "AIzaSyC9XL3ZjWddXya6X74dJoCTL-WEYFDNX30"
```

**What goes wrong:** keys are committed to source. They look like the public keys of YouTube's own clients rather than user secrets, so the exposure is quota abuse, not account access.

**Fix:** accept them as public client constants, or move them out of source. Rotate if quota abuse appears.

### 13. LOW (plausible): JioSaavn stream URL returned without a host check
**Where:** `app/src/main/kotlin/com/k4music/android/k4/JioSaavnApi.kt:78`

```kotlin
val base = saavnBase(url) ?: return url.takeIf { it.startsWith("http") && it !in excluded }
```

**What goes wrong:** when the decrypted stream URL does not match the quality pattern, it goes to the player unchanged. The `saavncdn.com` host check used for keys (`SaavnKeys.kt:20`) is not applied here. Cleartext is blocked by default on targetSdk 37, so the practical reach is any https host.

**Scenario:** a malformed API response points playback at an unexpected host.

**Fix:** apply the `saavncdn.com` host check before returning the URL.

### 14. LOW: hardcoded single-DES ECB key
**Where:** `app/src/main/kotlin/com/k4music/android/k4/JioSaavnApi.kt:159-160`

```kotlin
val key = SecretKeySpec("38346591".toByteArray(Charsets.UTF_8), "DES")
val cipher = Cipher.getInstance("DES/ECB/PKCS5Padding")
```

**What goes wrong:** this is JioSaavn's wire format, so the key is not a user secret. DES/ECB is still weak and leaks repeated blocks.

**Fix:** no change is needed for security; keep it documented as a third-party format constant.

### 15. LOW (plausible): unpinned yt-dlp floor
**Where:** `app/build.gradle.kts:211`

```kotlin
install("yt-dlp>=2026.08.19")
```

**What goes wrong:** a floor-only pin installs whatever newer yt-dlp is on PyPI at build time. Builds are not reproducible, and a breaking or compromised release lands without review.

**Fix:** pin an exact version, ideally with hashes.

---

## Checked and not reported

- **Manifest:** `allowBackup="false"` (line 49). No `usesCleartextTraffic`, no network security config, and no `http://` URLs in app or provider code. `PlayerService` is `exported="false"` (line 178). `PlayerMediaBrowserService` is exported, but `onGetRoot` checks `callValidator` (`PlayerMediaBrowserService.kt:74`), and it is off by default (`enabled="false"`).
- **PendingIntents:** all use `FLAG_IMMUTABLE` (`utils/Context.kt:32`, `:50`).
- **Foreground types:** `mediaPlayback` (manifest line 179) and `dataSync` (line 252) are declared, and both permissions are present (lines 22-23). The foreground starts at `PlayerService.kt:1230-1231` sit inside `runCatching`.
- **Notification permission:** `POST_NOTIFICATIONS` is requested in the UI (`ui/components/themed/PermissionIntro.kt:24`). Foreground notifications still run without it, so this is not a crash.
- **`!!` on nullable data:** `PlayerService.kt:291` (`notificationId!!`) is safe because the Now Playing channel is `singleNotification = true`. `Controls.kt:182-183` (`a!!`, `b!!`) is guarded by the `when` order.
- **Loops:** the recovery poll (`PlayerService.kt:775`) exits when the item or play state changes. The segment loop (`:1065`) is cancelled per song. The position-save loop (`:525`) is cancelled on pause and on destroy.
- **Wakelocks:** no manual `WakeLock` found. Playback uses `C.WAKE_MODE_NETWORK` (`PlayerService.kt:352`).
- **Crypto:** `SyncCrypto` is AES-GCM with a one-time 128-bit key, and the room hash is bound as associated data.
- **Intent handling:** `MainApplication.kt:499-504` only routes YouTube URLs and search text. `handleUrl` rejects other hosts (`:567-575`).
- **Sleep timer:** `TimerJob` is cancelled through the service scope.
