package com.k4music.android.utils

import android.media.MediaMetadataRetriever
import android.net.Uri
import coil3.ImageLoader
import coil3.decode.DataSource
import coil3.decode.ImageSource
import coil3.fetch.Fetcher
import coil3.fetch.SourceFetchResult
import coil3.request.Options
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okio.Buffer
import okio.buffer
import okio.source

private const val ARTWORK_SCHEME = "k4-local-cover"

internal fun localArtwork(id: String, existing: String): String? {
    val mediaId = localMediaStoreId(id) ?: return null
    val albumId = existing.takeIf { it.startsWith("${AudioMediaCursor.ALBUM_URI_BASE}/") }
        ?.substringAfterLast('/')?.toLongOrNull()?.takeIf { it >= 0 }
    return Uri.Builder().scheme(ARTWORK_SCHEME).authority("track").appendPath(mediaId.toString()).apply {
        if (albumId != null) appendQueryParameter("album", albumId.toString())
    }.build().toString()
}

/** Read visible songs' embedded covers on demand. MediaStore's album image is a fallback for untagged files. */
internal object LocalArtworkFetcher : Fetcher.Factory<coil3.Uri> {
    override fun create(data: coil3.Uri, options: Options, imageLoader: ImageLoader): Fetcher? {
        if (data.scheme != ARTWORK_SCHEME || data.authority != "track") return null
        val uri = Uri.parse(data.toString())
        val mediaId = uri.lastPathSegment?.toLongOrNull()?.takeIf { it >= 0 } ?: return null
        val albumId = uri.getQueryParameter("album")?.toLongOrNull()?.takeIf { it >= 0 }
        return object : Fetcher {
            override suspend fun fetch(): SourceFetchResult? = withContext(Dispatchers.IO) {
                val picture = try {
                    val reader = MediaMetadataRetriever()
                    try {
                        reader.setDataSource(options.context, playbackUri("local:$mediaId"))
                        reader.embeddedPicture
                    } finally {
                        reader.release()
                    }
                } catch (_: RuntimeException) {
                    null
                }
                val source = picture?.takeIf { it.isNotEmpty() }?.let { Buffer().write(it) }
                    ?: albumId?.let { id ->
                        val fallback = android.content.ContentUris.withAppendedId(AudioMediaCursor.ALBUM_URI_BASE, id)
                        options.context.contentResolver.openInputStream(fallback)?.source()?.buffer()
                    }
                source?.let { SourceFetchResult(ImageSource(it, options.fileSystem), null, DataSource.DISK) }
            }
        }
    }
}
