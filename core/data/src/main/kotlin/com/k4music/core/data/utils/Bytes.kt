package com.k4music.core.data.utils

import java.io.PrintWriter
import java.io.StringWriter

val Int.mb get() = this * 1_048_576L

/**
 * A stack trace that is safe to put in a log: every URL is cut off after its path, so query
 * strings (which carry stream tokens) and the user queries riding in search URLs never reach
 * the log, while the frames and the exception message stay readable for field diagnosis.
 */
fun Throwable.redactedStackTrace(): String =
    StringWriter().also { printStackTrace(PrintWriter(it)) }.toString().redactedUrlQueries()

/** Cuts the query off every URL in [text], so tokens and user queries never reach a log. */
fun String.redactedUrlQueries(): String = replace(QUERY_STRING, "?…")

// From '?' up to the first whitespace, quote or angle bracket: matches the query of a URL
// embedded in an exception message or a stack frame line, and nothing else. A bare '?'
// followed by whitespace is prose, not a query, and is left alone.
private val QUERY_STRING = Regex("""\?[^\s"'<>]+""")
