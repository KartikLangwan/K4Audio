# Windows read-only bug audit

Scope: `windows/src/main/kotlin/com/k4music/desktop` — Updater.kt, SingleInstance.kt, player/StreamCache.kt, player/Downloads.kt, player/Mpv.kt, player/PlayerController.kt, player/QueueStore.kt, data/K4Dao.kt, data/K4Database.kt, Smtc.kt, DiscordPresence.kt. Main.kt was read only where a finding depends on it.

Static reading only. No source edited, no build run. Findings marked "plausible" are not reproduced.

Summary: 0 high, 2 medium, 11 low (13 total). Nothing in the set is a crash or remote-exploitable defect.

## Ranked findings

### 1. MEDIUM (plausible) — playback waits forever when only music.youtube.com is unreachable

- `player/PlayerController.kt:660`
  ```
  if (!track.isLocal && !savedFile && !online()) {
      AppLog.w(TAG, "No connection; waiting to resume ${track.id}")
  ```
  `player/PlayerController.kt:743`
  ```
  Socket().use { it.connect(InetSocketAddress("music.youtube.com", 443), 3_000) }
  ```
- What goes wrong: "online" means "can reach YouTube". The waiting loop at lines 663-666 polls `online()` forever and returns before `chooseRecovery` runs, so the JioSaavn fallback is never tried.
- Scenario: the ISP or a firewall blocks music.youtube.com while the internet works. The resolver throws an IOException, line 640 classifies it as Network, and the song sits in "waiting for network" indefinitely even though JioSaavn would play it.
- Fix: probe a neutral host, or let the waiting branch fall through to `chooseRecovery` after a few failed polls.

### 2. MEDIUM (plausible) — update publisher check fails open and the checksum is not independent

- `Updater.kt:141`
  ```
  return runCatching { signer(exe) }.getOrNull()
  ```
  `Updater.kt:157-159`
  ```
  val own = installedSigner()
  if (own != null) check(signer(installer) == own) { "Update is not signed by the same publisher" }
  else AppLog.w("Updater", "This install is unsigned: publisher check skipped")
  ```
  `Updater.kt:64`
  ```
  val digest = asset?.digest?.takeIf { it.matches(Regex("sha256:[0-9a-fA-F]{64}")) }
  ```
- What goes wrong: the SHA-256 comes from the same GitHub API response as the download URL, so it only detects corruption, not a swapped asset. The publisher check is the only independent defence, and it is skipped whenever `installedSigner()` returns null. That includes a signed install where PowerShell fails, is blocked, or times out (`runTool` returns "" and `signer` returns null).
- Scenario: a signed install on a PC where powershell.exe is blocked by policy or antivirus. Someone with write access to a release asset replaces the installer and its digest is recomputed by GitHub. `own` is null, the signer check is skipped, and the replacement runs.
- Fix: distinguish "unsigned build" from "signer lookup failed". For a jpackage build whose lookup errors, abort the update. Better, pin the expected publisher thumbprint at build time.

### 3. LOW (plausible) — a partial response with no parsable total is cached as a complete song

- `player/StreamCache.kt:34`
  ```
  header("Content-Range")?.substringAfterLast('/')?.toLongOrNull() ?: body.contentLength().takeIf { it > 0 }
  ```
- What goes wrong: when the total is `*` or Content-Range is absent on a 206, the fallback returns the piece length (10 MiB). `copyStream` then stops after one piece, and the size check at `StreamCache.kt:98` passes against that same wrong total.
- Scenario: YouTube sends `bytes 0-10485759/*`. A truncated song is saved to the cache. It plays, ends early, and the resume loop keeps reloading the same truncated file.
- Fix: return null for a 206 without a parsable total, and refuse to store when the total is unknown.

### 4. LOW (plausible) — A-B loop state can disagree with mpv

- `player/PlayerController.kt:498-499`
  ```
  fun cycleAbLoop() {
      val (a, b) = _abLoop.value
  ```
  `player/PlayerController.kt:596`
  ```
  clearAbLoop() // a loop belongs to one song
  ```
- What goes wrong: `cycleAbLoop` runs directly on the UI thread, not on the serial `scope`, while `load()` clears the loop on the scope thread. Both read-modify-write `_abLoop` and call `mpv.set`.
- Scenario: the user taps the A-B chip in the same moment the track changes. The UI and mpv can end up with different loop points, or a loop can be set on the new song.
- Fix: route `cycleAbLoop` through `scope.launch`, like every other transport call.

### 5. LOW (plausible) — PowerShell quoting breaks on a typographic apostrophe in the user's path

- `Updater.kt:127`
  ```
  val path = file.absolutePath.replace("'", "''")
  ```
- What goes wrong: only ASCII `'` is escaped. PowerShell also treats U+2018 and U+2019 as single quotes, so a path containing one ends the string early.
- Scenario: the Windows user name contains U+2019 (e.g. O’Brien). The installer path lives under `%LOCALAPPDATA%`, so `signer(installer)` fails, and the update is refused on a signed install.
- Fix: pass the path through an environment variable (`$env:K4_PATH`) or stdin instead of interpolating it.

### 6. LOW — any local user process can send launch requests, including quit

- `SingleInstance.kt:68`
  ```
  val server = ServerSocket(0, 4, InetAddress.getLoopbackAddress())
  ```
  `Main.kt:97`
  ```
  if (line == QUIT_ARG) requestQuit() else { showWindow(); if (line.isNotEmpty()) openLink(line) }
  ```
- What goes wrong: the socket is loopback-only, which is good, but there is no token. The port is read from `instance.port`, so any process running on the PC can connect.
- Scenario: another local process sends `--quit` and closes the player, or sends a URL that the app opens. The single accept loop at `SingleInstance.kt:76-78` also lets one slow client hold the listener for up to 2 s per connection.
- Fix: write a random token into the per-user data folder and require it as the first line of every message.

### 7. LOW (plausible) — album art over plain http is passed to Windows

- `Smtc.kt:183`
  ```
  if (url.isNullOrBlank() || !url.startsWith("http")) return
  ```
- What goes wrong: the check accepts `http://`. Windows then fetches the cover itself over plaintext. DiscordPresence.kt:138 requires `https://` for the same kind of URL, so the two are inconsistent.
- Scenario: an on-path attacker swaps the cover shown in the Windows media flyout and on the lock screen.
- Fix: change the check to `startsWith("https://")`.

### 8. LOW (plausible) — one blocked reader thread is leaked per Discord read that times out

- `DiscordPresence.kt:214`
  ```
  Thread(task, "k4-discord-read").apply { isDaemon = true }.start()
  ```
  `DiscordPresence.kt:218-219`
  ```
  task.cancel(true)
  runCatching { p.close() }
  ```
- What goes wrong: `RandomAccessFile.readFully` is not interruptible and closing the handle may not unblock a pending `ReadFile` on a named pipe. Each timed-out read leaves a thread blocked, and reconnects every 4 s add more.
- Scenario: Discord hangs with its pipe still open. Threads accumulate for as long as the app runs.
- Fix: keep one reader thread per pipe, or use overlapped I/O.

### 9. LOW (plausible) — the presence loop outlives close()

- `DiscordPresence.kt:51`
  ```
  CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
  ```
  `DiscordPresence.kt:225`
  ```
  fun close() = disconnect()
  ```
- What goes wrong: the scope is never cancelled. `close()` only disconnects, and the next loop tick calls `update()`, which reconnects and re-announces the current song if it is still playing.
- Scenario: during shutdown, the status reappears after the app has asked Discord to clear it.
- Fix: keep the `Job` returned by `launch` and cancel it in `close()`.

### 10. LOW (plausible) — Previous can be undone by a pending seek

- `player/PlayerController.kt:436`
  ```
  _position.value > 3 || s.queue.isEmpty() -> mpv.seek(0.0)
  ```
  `player/PlayerController.kt:173`
  ```
  pendingSeek?.let { pendingSeek = null; seekNow(it) }
  ```
- What goes wrong: `previous()` sends the seek straight to mpv and bypasses `seek()`, so `pendingSeek` is not cleared. When the file finishes loading, the old seek target is applied again.
- Scenario: the user seeks to 2:00 while a song is still loading, then presses Previous. The player seeks back to 2:00 on the previous track instead of moving on.
- Fix: clear `pendingSeek` in `previous()` or route through `seek()`.

### 11. LOW — cache eviction counts files that could not be deleted

- `player/StreamCache.kt:118-119`
  ```
  size -= file.length()
  file.delete()
  ```
- What goes wrong: `File.delete()` returns false, without throwing, when mpv holds the file open. The size is still decremented, so the trim believes it has freed space.
- Scenario: the currently playing cached song is the oldest file. Eviction skips it silently and the cache can exceed `MAX_BYTES`, by up to one song (128 MB).
- Fix: `if (file.delete()) size -= length`.

### 12. LOW (plausible) — queue save state is shared across threads without volatile

- `player/QueueStore.kt:26`
  ```
  private var onDisk: Saved? = null
  ```
  `player/QueueStore.kt:78`
  ```
  val unchanged = onDisk?.let { it.queue == saved.queue && it.index == saved.index } == true
  ```
- What goes wrong: `attach()` writes `onDisk` on the startup thread, and `writeAtomic` reads it on the `k4-queue` thread. There is no volatile or lock.
- Scenario: a stale `onDisk` makes `writeAtomic` skip rewriting `queue.json` after the queue changed, so a crash restores an old queue.
- Fix: mark it `@Volatile`, or confine reads and writes to the writer executor.

### 13. LOW (plausible) — the Settings audio list can block the UI thread

- `player/Mpv.kt:203`
  ```
  fun audioDevices(): List<AudioDevice> = runCatching {
  ```
  `player/Mpv.kt:138`
  ```
  starting.join()
  ```
- What goes wrong: every getter goes through `withHandle`, which joins the mpv loader. `PlayerController.kt:484` calls `audioDevices()` directly. The comment at `Mpv.kt:116-117` says the first load after a reboot can take seconds.
- Scenario: the audio device list is opened on the first launch after a reboot, and the window freezes until libmpv has loaded.
- Fix: run `audioDevices()` on IO, or return the last known list while loading.

## Checked, no defect found

- SQL injection: every query in `K4Dao.kt` and `K4Database.kt` is a literal string with bound parameters. `LibraryDao.kt` builds no SQL from user text.
- File names: `Downloads.safeName` hashes the id with SHA-256 (Downloads.kt:255-256). Song titles never reach a path. The Updater checks the version against a regex (Updater.kt:75) and the URL against github.com with the expected repo path (Updater.kt:72-74).
- Transport: the installer is only downloaded over https from github.com, its size and SHA-256 are enforced (Updater.kt:97, 105), and it is re-hashed before launch (Updater.kt:153-154).
- Secrets: `DiscordPresence.APP_ID` is a public Discord client id, not a secret.
- `!!`: the only ones in scope (Smtc.kt:233-236) follow an assignment on the line above.
- Queue logic: next, previous, shuffle, repeat, move and remove index mapping checked (PlayerController.kt:317-535); no off-by-one found. Empty-queue paths return early.
- Native handles: `Mpv.close` orders join, wakeup and destroy correctly, and the failed-start path does not double-free.
- Downloads cancellation: the job, delete and close paths use the same monitor and join before replacing (Downloads.kt:77-156); no deadlock found.
