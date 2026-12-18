package com.k4music.providers.innertube

import java.net.URI
import java.net.URLDecoder

fun youtubeLink(text: String): URI? {
    val uri = runCatching { URI(text.trim()) }.getOrNull() ?: return null
    val host = uri.host?.lowercase() ?: return null
    return uri.takeIf {
        it.scheme.equals("https", ignoreCase = true) && it.userInfo == null &&
            (it.port == -1 || it.port == 443) &&
            (host == "youtu.be" || host == "youtube.com" || host.endsWith(".youtube.com"))
    }
}

private val videoIdPattern = Regex("[A-Za-z0-9_-]{11}")

fun youtubeVideoId(text: String): String? {
    val uri = youtubeLink(text) ?: return null
    val parts = uri.rawPath.orEmpty().split('/').filter(String::isNotEmpty)
    val candidate = if (uri.host.equals("youtu.be", ignoreCase = true)) {
        parts.firstOrNull()
    } else when (parts.firstOrNull()) {
        "shorts", "live", "embed" -> parts.getOrNull(1)
        "watch" -> uri.rawQuery.orEmpty().split('&').firstOrNull { it.startsWith("v=") && it.length > 2 }
            ?.let { URLDecoder.decode(it.substring(2), "UTF-8") }
        else -> null
    }
    return candidate?.takeIf(videoIdPattern::matches)
}
