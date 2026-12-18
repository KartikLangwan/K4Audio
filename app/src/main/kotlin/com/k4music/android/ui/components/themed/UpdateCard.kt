package com.k4music.android.ui.components.themed

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.k4music.android.utils.AppUpdate
import com.k4music.android.utils.medium
import com.k4music.android.utils.toast
import com.k4music.core.ui.LocalAppearance
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Home: shown only when a newer K4 Audio exists; checks quietly (at most every six hours) while Home is on screen. */
@Composable
fun UpdateCard(modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val release by AppUpdate.available.collectAsState()
    LaunchedEffect(Unit) { runCatching { AppUpdate.refresh() } }
    val found = release ?: return
    val (_, typography) = LocalAppearance.current
    Column(modifier.padding(horizontal = 16.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        BasicText("K4 Audio ${found.version} is available (you have ${AppUpdate.currentVersion}).", style = typography.xs.medium)
        SecondaryTextButton(text = "Download update", onClick = {
            if (!AppUpdate.open(context, found)) context.toast("Could not open the update link.")
        })
    }
}

/** Settings: a button that checks now and says what it found. */
@Composable
fun CheckUpdateButton(modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val release by AppUpdate.available.collectAsState()
    var checking by remember { mutableStateOf(false) }
    SecondaryTextButton(
        text = if (checking) "Checking for updates…" else release?.let { "Update ${it.version} available: download" } ?: "Check for updates",
        modifier = modifier,
        onClick = click@{
            if (checking) return@click
            val known = AppUpdate.available.value
            if (known != null) {
                if (!AppUpdate.open(context, known)) context.toast("Could not open the update link.")
            } else {
                checking = true
                scope.launch {
                    try {
                        val found = AppUpdate.refresh(force = true)
                        if (found == null) context.toast("You have the latest version (${AppUpdate.currentVersion})")
                        else if (!AppUpdate.open(context, found)) context.toast("Could not open the update link.")
                    } catch (error: Exception) {
                        if (error is CancellationException) throw error
                        context.toast("Could not check for updates. Try again later.")
                    } finally {
                        checking = false
                    }
                }
            }
        }
    )
}
