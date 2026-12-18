package com.k4music.android.utils

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

/** How Hindi lyrics are shown: as written, in Roman letters (Hinglish) or as an English meaning. */
enum class LyricsView { Original, Hinglish, English }

fun hasDevanagari(text: String?) = text?.any { it in '\u0900'..'\u097F' } == true

private val CONS = mapOf(
    "क" to "k", "ख" to "kh", "ग" to "g", "घ" to "gh", "ङ" to "n", "च" to "ch", "छ" to "chh", "ज" to "j", "झ" to "jh", "ञ" to "n",
    "ट" to "t", "ठ" to "th", "ड" to "d", "ढ" to "dh", "ण" to "n", "त" to "t", "थ" to "th", "द" to "d", "ध" to "dh", "न" to "n",
    "प" to "p", "फ" to "ph", "ब" to "b", "भ" to "bh", "म" to "m", "य" to "y", "र" to "r", "ल" to "l", "व" to "v", "श" to "sh",
    "ष" to "sh", "स" to "s", "ह" to "h", "क़" to "q", "ख़" to "kh", "ग़" to "gh", "ज़" to "z", "ड़" to "r", "ढ़" to "rh", "फ़" to "f", "य़" to "y"
)
private val VOWEL = mapOf("अ" to "a", "आ" to "aa", "इ" to "i", "ई" to "ee", "उ" to "u", "ऊ" to "oo", "ए" to "e", "ऐ" to "ai", "ओ" to "o", "औ" to "au", "ऋ" to "ri", "ऑ" to "o")
private val MATRA = mapOf("ा" to "aa", "ि" to "i", "ी" to "ee", "ु" to "u", "ू" to "oo", "े" to "e", "ै" to "ai", "ो" to "o", "ौ" to "au", "ृ" to "ri", "ॉ" to "o")

private class Syl(val c: String, var v: String, val inherent: Boolean, var tail: String = "")

/** Same rules as the Windows app's romanize.ts: silent final "a", silent "a" before a written vowel. */
private fun word(w: String): String {
    val chars = java.text.Normalizer.normalize(w, java.text.Normalizer.Form.NFC).map { it.toString() }
    val syls = mutableListOf<Syl>()
    var i = 0
    while (i < chars.size) {
        var ch = chars[i]
        if (chars.getOrNull(i + 1) == "़") { ch += "़"; i++ }
        val next = chars.getOrNull(i + 1)
        when {
            ch in CONS -> when {
                next == "्" -> { syls += Syl(CONS.getValue(ch), "", false); i++ }
                next != null && next in MATRA -> { syls += Syl(CONS.getValue(ch), MATRA.getValue(next), false); i++ }
                else -> syls += Syl(CONS.getValue(ch), "a", true)
            }
            ch in VOWEL -> syls += Syl("", VOWEL.getValue(ch), false)
            ch == "ं" || ch == "ँ" -> syls.lastOrNull()?.let { it.tail += "n" } ?: run { syls += Syl("", "", false, "n") }
            ch == "ः" -> syls.lastOrNull()?.let { it.tail += "h" }
            ch == "।" || ch == "॥" -> syls += Syl("", ".", false)
            ch[0] in '०'..'९' -> syls += Syl("", (ch[0] - '०').toString(), false)
            else -> syls += Syl("", ch, false)
        }
        i++
    }
    val sounding = syls.filter { it.v.isNotEmpty() }
    if (sounding.size > 1) {
        sounding.last().let { if (it.inherent && it.tail.isEmpty()) it.v = "" }
        for (k in 1 until sounding.size - 1) {
            val s = sounding[k]
            if (s.inherent && s.tail.isEmpty() && !sounding[k + 1].inherent && sounding[k + 1].c.isNotEmpty() &&
                sounding[k - 1].v.isNotEmpty() && sounding[k - 1].tail.isEmpty()) s.v = ""
        }
    }
    return syls.joinToString("") { it.c + it.v + it.tail }
        .replace(LONG_A, "a").replace(LONG_I, "i").replace(LONG_U, "u")
}

private val LONG_A = Regex("aa\\b")
private val LONG_I = Regex("ee\\b")
private val LONG_U = Regex("oo\\b")
private val HINDI_WORD = Regex("[\\u0900-\\u097F]+")

fun romanizeHindi(text: String): String = if (hasDevanagari(text)) HINDI_WORD.replace(text) { word(it.value) } else text

/** English meaning of each line from Google's free translate endpoint (one `q` per line, so
 * synced lyrics keep their timing); null when it fails. */
suspend fun translateLinesToEnglish(lines: List<String>): List<String>? = withContext(Dispatchers.IO) {
    if (lines.size > 500) return@withContext null
    runCatching {
        val out = lines.toMutableList()
        val wanted = lines.indices.filter { lines[it].isNotBlank() }
        for (batch in wanted.chunked(25)) {
            val query = "client=dict-chrome-ex&sl=auto&tl=en" + batch.joinToString("") { "&q=" + URLEncoder.encode(lines[it], "UTF-8") }
            val connection = URL("https://clients5.google.com/translate_a/t?$query").openConnection() as HttpURLConnection
            connection.connectTimeout = 10_000
            connection.readTimeout = 15_000
            connection.setRequestProperty("User-Agent", "Mozilla/5.0 (Linux; Android) K4Audio")
            val text = connection.inputStream.bufferedReader().use { it.readText() }
            connection.disconnect()
            val parts = JSONArray(text)
            if (parts.length() != batch.size) return@runCatching null
            batch.forEachIndexed { k, i ->
                val part = parts.get(k)
                out[i] = (if (part is JSONArray) part.optString(0) else part.toString()).trim()
            }
        }
        out
    }.onFailure { android.util.Log.w("HindiLyrics", "English translation failed", it) }.getOrNull()
}
