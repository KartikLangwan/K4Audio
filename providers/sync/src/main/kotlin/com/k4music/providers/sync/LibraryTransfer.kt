package com.k4music.providers.sync

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.net.Inet4Address
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.Semaphore
import java.util.concurrent.atomic.AtomicReference
import kotlin.concurrent.thread
import java.util.zip.GZIPInputStream
import java.util.zip.GZIPOutputStream

/** Enough of a song for the other device to show it before it ever played it. */
@Serializable
data class SongMeta(val title: String, val artists: String? = null, val duration: String? = null, val thumbnail: String? = null)

@Serializable
data class TransferPlaylist(val name: String, val songs: List<String>)

/** A library as it travels from the phone to the PC: liked songs (id to like time), playlists and song details. */
@Serializable
data class TransferDoc(
    val likes: Map<String, Long> = emptyMap(),
    val playlists: List<TransferPlaylist> = emptyList(),
    val songs: Map<String, SongMeta> = emptyMap()
)

/** A playlist as the local database holds it. */
data class LocalPlaylist(val id: Long, val name: String, val songIds: List<String>)

/** What the transfer needs from a device's library; each app adapts its own database. */
interface LibraryStore {
    /** Liked songs: id to the time they were liked. */
    suspend fun likes(): Map<String, Long>

    /** Every playlist (including ones imported from YouTube/Spotify), songs in order. */
    suspend fun playlists(): List<LocalPlaylist>

    suspend fun songMeta(ids: Collection<String>): Map<String, SongMeta>

    /** Make sure a song row exists so a like or playlist entry can point at it (an existing row is kept). */
    suspend fun ensureSong(id: String, meta: SongMeta?)

    suspend fun setLike(id: String, at: Long)

    suspend fun createPlaylist(name: String): Long

    suspend fun updatePlaylist(id: Long, name: String, songIds: List<String>)
}

/** Files on one device only (`local:<path>`) mean nothing on the other one, so they never travel. */
fun transferable(songId: String) = !songId.startsWith("local:")

/**
 * Phone to PC over the local network, no server in between: the PC listens for a few minutes and shows a QR
 * code with its addresses, port and a one-time key; the phone scans it and sends its library, encrypted with
 * that key. The PC accepts exactly one library and only adds to its own (likes, playlist songs), never deletes.
 */
object LibraryTransfer {
    private const val MAGIC = 0x4B345431 // "K4T1"
    private const val MAX_BYTES = 32 * 1024 * 1024
    private const val MAX_CONNECTIONS = 8
    private const val READ_TIMEOUT_MS = 10_000
    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = false }

    /** What the QR code holds: short on purpose (about 50 characters), so the code stays coarse and scans at once. */
    data class Invite(val hosts: List<String>, val port: Int, val code: String) {
        fun text() = "k4a1;${hosts.joinToString(",")};$port;${code.replace("-", "")}"

        companion object {
            private val prefixes = listOf("k4a1;", "k4audio-transfer:1;", "k4music-transfer:1;")

            fun parse(text: String): Invite? {
                val clean = text.trim()
                val prefix = prefixes.firstOrNull { clean.startsWith(it) } ?: return null
                val parts = clean.removePrefix(prefix).split(';')
                if (parts.size != 3) return null
                // Only LAN IPv4 literals: a scanned/typed code must never send the library to the internet.
                val hosts = parts[0].split(',').mapNotNull(::lanIpv4)
                val port = parts[1].toIntOrNull()?.takeIf { it in 1..65535 } ?: return null
                val crypto = SyncCrypto.fromCode(parts[2]) ?: return null
                if (hosts.isEmpty()) return null
                return Invite(hosts, port, crypto.code)
            }

            /**
             * Dotted IPv4 in a private/loopback/link-local range, returned in its canonical form; null otherwise.
             * Literal-only (no DNS/hostname tricks) and ASCII digits only, so the address that is checked here is
             * exactly the one [LibraryTransfer.send] connects to (Java would otherwise resolve, and zero-pad, its own).
             */
            private fun lanIpv4(host: String): String? {
                val parts = host.trim().split('.')
                if (parts.size != 4) return null
                val o = parts.map { p ->
                    if (p.length !in 1..3 || !p.all { it in '0'..'9' }) return null
                    p.toInt()
                }
                if (o.any { it > 255 }) return null
                val lan = o[0] == 10 || o[0] == 127 ||
                    (o[0] == 172 && o[1] in 16..31) ||
                    (o[0] == 192 && o[1] == 168) ||
                    (o[0] == 169 && o[1] == 254) ||
                    (o[0] == 100 && o[1] in 64..127)
                return if (lan) o.joinToString(".") else null
            }
        }
    }

    data class Imported(val likes: Int, val playlists: Int, val songs: Int)

    suspend fun export(store: LibraryStore): TransferDoc {
        val likes = store.likes().filterKeys(::transferable)
        val playlists = store.playlists().map { TransferPlaylist(it.name, it.songIds.filter(::transferable)) }
        val used = likes.keys + playlists.flatMap { it.songs }
        return TransferDoc(likes, playlists, store.songMeta(used))
    }

    /** Adds [doc] to [store]: new likes, new playlists, and the missing songs of same-named playlists. */
    suspend fun import(doc: TransferDoc, store: LibraryStore): Imported {
        var likes = 0
        var songs = 0
        val liked = store.likes()
        for ((id, at) in doc.likes) {
            if (!transferable(id) || id in liked) continue
            store.ensureSong(id, doc.songs[id])
            store.setLike(id, at)
            likes++
        }
        var playlists = 0
        val locals = store.playlists().toMutableList()
        for (incoming in doc.playlists) {
            val name = incoming.name.trim()
            if (name.isEmpty()) continue
            val wanted = incoming.songs.filter(::transferable).distinct()
            val existing = locals.firstOrNull { it.name.trim().equals(name, ignoreCase = true) }
            val missing = wanted.filter { existing == null || it !in existing.songIds }
            if (existing != null && missing.isEmpty()) continue
            missing.forEach { store.ensureSong(it, doc.songs[it]) }
            if (existing == null) {
                val id = store.createPlaylist(name)
                store.updatePlaylist(id, name, wanted)
                locals += LocalPlaylist(id, name, wanted)
            } else {
                store.updatePlaylist(existing.id, existing.name, existing.songIds + missing)
            }
            playlists++
            songs += missing.size
        }
        return Imported(likes, playlists, songs)
    }

    fun pack(doc: TransferDoc, crypto: SyncCrypto): ByteArray {
        val zipped = ByteArrayOutputStream().also { out ->
            GZIPOutputStream(out).use { it.write(json.encodeToString(TransferDoc.serializer(), doc).encodeToByteArray()) }
        }.toByteArray()
        return crypto.encrypt(zipped).encodeToByteArray()
    }

    /** Throws when the data was not made with this invite's key. */
    fun unpack(bytes: ByteArray, crypto: SyncCrypto): TransferDoc {
        val plain = crypto.decrypt(bytes.decodeToString())
        val text = GZIPInputStream(plain.inputStream()).use { it.readBytes() }.decodeToString()
        return json.decodeFromString(TransferDoc.serializer(), text)
    }

    /**
     * This PC's address(es) on the local network: the one Windows uses to reach the router first, then at most
     * one more home-network address (many virtual adapters would only make the QR code dense and hard to scan).
     */
    fun localAddresses(): List<String> = runCatching {
        val all = NetworkInterface.getNetworkInterfaces().toList()
            .filter { it.isUp && !it.isLoopback && !it.isVirtual && !it.isPointToPoint }
            .flatMap { it.inetAddresses.toList() }
            .filterIsInstance<Inet4Address>()
            .filter { it.isSiteLocalAddress }
            .map { it.hostAddress }
            .sortedBy { if (it.startsWith("192.168.")) 0 else 1 }
        val primary = runCatching {
            // A UDP "connect" sends nothing: it only asks the OS which local address would be used.
            java.net.DatagramSocket().use { it.connect(InetSocketAddress("192.0.2.1", 9)); it.localAddress.hostAddress }
        }.getOrNull()?.takeIf { it in all }
        (listOfNotNull(primary) + all).distinct().take(2)
    }.getOrDefault(emptyList())

    /** Phone side: sends [payload] to the first address of [invite] that answers; returns the PC's reply. */
    fun send(invite: Invite, payload: ByteArray, connectTimeoutMs: Int = 3_000): String {
        var last: Exception? = null
        for (host in invite.hosts) {
            try {
                Socket().use { socket ->
                    socket.connect(InetSocketAddress(host, invite.port), connectTimeoutMs)
                    socket.soTimeout = 60_000
                    val out = DataOutputStream(socket.getOutputStream().buffered())
                    out.writeInt(MAGIC); out.writeInt(payload.size); out.write(payload); out.flush()
                    return DataInputStream(socket.getInputStream()).readUTF()
                }
            } catch (e: Exception) {
                last = e
            }
        }
        throw last ?: IllegalStateException("No address to try")
    }

    /**
     * PC side: listens on all local addresses until one valid library arrives or [timeoutMs] passes.
     * Connections that fail to decrypt (anyone without the QR code) are answered with an error and ignored.
     */
    class Receiver(val crypto: SyncCrypto = SyncCrypto.create(), bindHost: String? = null) : AutoCloseable {
        // Bind to the advertised LAN address when the caller knows it, not the wildcard defaults.
        private val server = bindHost?.let { ServerSocket(0, 50, java.net.InetAddress.getByName(it)) } ?: ServerSocket(0)
        val port: Int get() = server.localPort

        fun invite(hosts: List<String> = localAddresses()) = Invite(hosts, port, crypto.code)

        /**
         * Blocks; [onLibrary] imports and returns the reply shown on the phone. Null when nothing came in time.
         * Each connection is read on its own thread, so one that connects and sends nothing cannot hold up the real phone.
         */
        fun receive(timeoutMs: Long, onLibrary: (TransferDoc) -> String): TransferDoc? {
            val deadline = System.currentTimeMillis() + timeoutMs
            val result = AtomicReference<TransferDoc?>(null)
            val slots = Semaphore(MAX_CONNECTIONS)
            val budget = java.util.concurrent.atomic.AtomicLong(MAX_BYTES.toLong()) // bytes all connections may hold before they are checked
            val lock = Any()
            while (!server.isClosed && result.get() == null) {
                val left = deadline - System.currentTimeMillis()
                if (left <= 0) break
                server.soTimeout = left.toInt().coerceAtLeast(1)
                val socket = try { server.accept() } catch (_: Exception) { break }
                if (!slots.tryAcquire()) { runCatching { socket.close() }; continue }
                thread(isDaemon = true, name = "k4-transfer-conn") {
                    try {
                        socket.use { handle(it, lock, result, budget, onLibrary) }
                    } finally {
                        slots.release()
                        if (result.get() != null) runCatching { server.close() } // wakes the accept loop
                    }
                }
            }
            return result.get()
        }

        private fun handle(socket: Socket, lock: Any, result: AtomicReference<TransferDoc?>, budget: java.util.concurrent.atomic.AtomicLong, onLibrary: (TransferDoc) -> String) {
            socket.soTimeout = READ_TIMEOUT_MS
            val input = DataInputStream(socket.getInputStream().buffered())
            val out = DataOutputStream(socket.getOutputStream())
            val doc = runCatching {
                check(input.readInt() == MAGIC) { "Not K4 Audio" }
                val size = input.readInt()
                check(size in 1..MAX_BYTES) { "Too large" }
                // Together, connections that are not checked yet may hold at most MAX_BYTES, whatever their number.
                if (budget.addAndGet(-size.toLong()) < 0) {
                    budget.addAndGet(size.toLong())
                    error("Busy")
                }
                try {
                    unpack(ByteArray(size).also(input::readFully), crypto)
                } finally {
                    budget.addAndGet(size.toLong())
                }
            }.getOrNull()
            if (doc == null) {
                runCatching { out.writeUTF("ERR This code is not valid any more. Show a new one on the PC.") }
                return
            }
            synchronized(lock) {
                if (result.get() != null) { runCatching { out.writeUTF("ERR Already received") }; return }
                val reply = runCatching { onLibrary(doc) }.getOrElse { e -> "ERR ${e.message ?: "Import failed"}" }
                runCatching { out.writeUTF(reply) }
                if (!reply.startsWith("ERR")) result.set(doc)
            }
        }

        override fun close() = server.close()
    }
}
