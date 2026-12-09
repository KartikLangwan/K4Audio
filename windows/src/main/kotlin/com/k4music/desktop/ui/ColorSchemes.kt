package com.k4music.desktop.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import com.k4music.desktop.prefs.Settings

/**
 * Named colour schemes in the format Spicetify themes use (`color.ini`: one `[name]` section of
 * `key = RRGGBB` lines). The schemes below are bundled; any Spicetify `color.ini` can be imported from
 * Settings → Appearance, so the whole Spicetify theme catalogue works here too.
 *
 * Key meanings follow Spicetify's own documentation (text, subtext, main, sidebar, player, card, shadow,
 * selected-row, button, button-active, button-disabled, tab-active, notification, notification-error, misc).
 */
class ColorSchemeDef(
    /** The section name; stored in settings. */
    val id: String,
    val text: Color, val subtext: Color,
    val main: Color, val sidebar: Color, val player: Color, val card: Color, val shadow: Color,
    val selectedRow: Color, val button: Color, val buttonActive: Color, val buttonDisabled: Color,
    val tabActive: Color, val notification: Color, val notificationError: Color, val misc: Color
) {
    val dark: Boolean get() = !isLightColor(main)

    /** "nord-dark" -> "Nord dark". */
    val displayName: String get() = id.replace('-', ' ').replace('_', ' ').trim().replaceFirstChar { it.uppercase() }
}

object ColorSchemes {
    /** Parses Spicetify `color.ini` text; sections with no usable colours are skipped. */
    fun parse(ini: String): List<ColorSchemeDef> {
        val sections = LinkedHashMap<String, MutableMap<String, Color>>()
        var current: MutableMap<String, Color>? = null
        for (raw in ini.lineSequence()) {
            val line = raw.trim()
            if (line.isEmpty() || line.startsWith(";") || line.startsWith("#")) continue
            if (line.startsWith("[") && line.endsWith("]")) {
                current = sections.getOrPut(line.substring(1, line.length - 1).trim()) { LinkedHashMap() }
                continue
            }
            val at = line.indexOf('=')
            if (at < 0 || current == null) continue
            val key = line.substring(0, at).trim().lowercase().replace(' ', '-').replace('_', '-')
            val hex = line.substring(at + 1).substringBefore(';').trim().removePrefix("#")
            val color = hexColor(hex) ?: continue
            current[key] = color
        }
        return sections.mapNotNull { (id, c) -> if (id.isBlank() || "main" !in c && "text" !in c) null else build(id, c) }
    }

    private fun hexColor(hex: String): Color? {
        if (hex.length != 6 && hex.length != 8) return null
        val value = hex.toLongOrNull(16) ?: return null
        return if (hex.length == 6) Color(0xFF000000 or value) else Color(value)
    }

    private fun build(id: String, c: Map<String, Color>): ColorSchemeDef {
        val main = c["main"] ?: Color(0xFF121212)
        val text = c["text"] ?: if (isLightColor(main)) Color.Black else Color.White
        val sidebar = c["sidebar"] ?: main
        val player = c["player"] ?: sidebar
        val card = c["card"] ?: lerp(main, text, 0.12f)
        val button = c["button"] ?: card
        return ColorSchemeDef(
            id = id, text = text, subtext = c["subtext"] ?: lerp(text, main, 0.3f),
            main = main, sidebar = sidebar, player = player, card = card, shadow = c["shadow"] ?: main,
            selectedRow = c["selected-row"] ?: text, button = button, buttonActive = c["button-active"] ?: card,
            buttonDisabled = c["button-disabled"] ?: lerp(main, text, 0.25f), tabActive = c["tab-active"] ?: card,
            notification = c["notification"] ?: button, notificationError = c["notification-error"] ?: Color(0xFFE22134),
            misc = c["misc"] ?: lerp(main, text, 0.5f)
        )
    }

    val builtIn: List<ColorSchemeDef> by lazy { parse(BUILTIN) }

    private var importedText = ""
    private var importedParsed: List<ColorSchemeDef> = emptyList()

    /** Schemes the user imported (their `color.ini` text is kept in the settings file). */
    fun imported(): List<ColorSchemeDef> {
        val text = Settings.importedSchemes
        if (text != importedText) { importedParsed = parse(text); importedText = text }
        return importedParsed
    }

    fun all(): List<ColorSchemeDef> = builtIn + imported().filter { i -> builtIn.none { it.id == i.id } }

    /** The scheme chosen in Settings, or null for the default K4 look. */
    fun active(): ColorSchemeDef? = Settings.colorScheme.takeIf { it.isNotBlank() }?.let { id -> all().firstOrNull { it.id == id } }

    /** Adds the schemes in [ini] to the imported ones (same name replaces); returns the ids that were read. */
    fun import(ini: String): List<String> {
        val read = parse(ini)
        if (read.isEmpty()) return emptyList()
        val keep = parse(Settings.importedSchemes).filter { old -> read.none { it.id == old.id } }
        Settings.importedSchemes = (keep + read).joinToString("\n\n") { it.toIni() }
        return read.map { it.id }
    }

    private fun ColorSchemeDef.toIni(): String {
        fun hex(c: Color) = "%02X%02X%02X".format((c.red * 255).toInt(), (c.green * 255).toInt(), (c.blue * 255).toInt())
        return "[$id]\ntext = ${hex(text)}\nsubtext = ${hex(subtext)}\nmain = ${hex(main)}\nsidebar = ${hex(sidebar)}\nplayer = ${hex(player)}\n" +
            "card = ${hex(card)}\nshadow = ${hex(shadow)}\nselected-row = ${hex(selectedRow)}\nbutton = ${hex(button)}\nbutton-active = ${hex(buttonActive)}\n" +
            "button-disabled = ${hex(buttonDisabled)}\ntab-active = ${hex(tabActive)}\nnotification = ${hex(notification)}\n" +
            "notification-error = ${hex(notificationError)}\nmisc = ${hex(misc)}"
    }

    /** Removes an imported scheme. */
    fun remove(id: String) {
        Settings.importedSchemes = parse(Settings.importedSchemes).filter { it.id != id }.joinToString("\n\n") { it.toIni() }
        if (Settings.colorScheme == id) Settings.colorScheme = ""
    }

    // The first six are Spicetify's own (Themes/SpicetifyDefault/color.ini, LGPL-2.1); the rest are
    // the published palettes of Catppuccin, Rosé Pine, Tokyo Night and Gruvbox.
    private const val BUILTIN = """
[green-dark]
text = FFFFFF
subtext = DEDEDE
main = 2E2837
sidebar = 2E2837
player = 2E2837
card = 483b5b
shadow = 202020
selected-row = cdcdcd
button = 00e089
button-active = 483b5b
button-disabled = 535353
tab-active = 483b5b
notification = 00e089
notification-error = e22134
misc = BFBFBF

[nord-light]
text = 2E3440
subtext = 3b4252
main = ECEFF4
sidebar = ECEFF4
player = e5e9f0
card = 88c0d0
shadow = eceff4
selected-row = 9ea4af
button = 88c0d0
button-active = d8dee9
button-disabled = c0c0c0
tab-active = d8dee9
notification = 88c0d0
notification-error = e22134
misc = BFBFBF

[nord-dark]
text = D8DEE9
subtext = ECEFF4
main = 2e3440
sidebar = 2e3440
player = 2e3440
card = 3b4252
shadow = 4c566a
selected-row = e5e9f0
button = 5E81AC
button-active = 434c5e
button-disabled = 434c5e
tab-active = 434c5e
notification = 5E81AC
notification-error = e22134
misc = BFBFBF

[pink-white]
text = 000000
subtext = 3D3D3D
main = FAFAFA
sidebar = FAFAFA
player = FAFAFA
card = FE6F61
shadow = F0F0F0
selected-row = 404040
button = FE6F61
button-active = e9e9e9
button-disabled = 535353
tab-active = e9e9e9
notification = FE6F61
notification-error = e22134
misc = BFBFBF

[purple]
text = FFFFFF
subtext = F0F0F0
main = 0A0E14
sidebar = 0A0E14
player = 0A0E14
card = 6F3C89
shadow = 1f1525
selected-row = 909090
button = 6F3C89
button-active = 795b84
button-disabled = 535353
tab-active = 795b84
notification = 6F3C89
notification-error = e22134
misc = BFBFBF

[dracula]
text = FFFFFF
subtext = d8dee9
main = 282a36
sidebar = 282a36
player = 282a36
card = 6272a4
shadow = 44475a
selected-row = F0F0F0
button = ffb86c
button-active = 44475a
button-disabled = 535353
tab-active = 44475a
notification = ffb86c
notification-error = e22134
misc = BFBFBF

[catppuccin-mocha]
text = cdd6f4
subtext = a6adc8
main = 1e1e2e
sidebar = 181825
player = 181825
card = 313244
shadow = 11111b
selected-row = bac2de
button = cba6f7
button-active = 45475a
button-disabled = 585b70
tab-active = 313244
notification = 89b4fa
notification-error = f38ba8
misc = 6c7086

[catppuccin-latte]
text = 4c4f69
subtext = 6c6f85
main = eff1f5
sidebar = e6e9ef
player = e6e9ef
card = ccd0da
shadow = dce0e8
selected-row = 5c5f77
button = 8839ef
button-active = bcc0cc
button-disabled = acb0be
tab-active = ccd0da
notification = 1e66f5
notification-error = d20f39
misc = 9ca0b0

[rose-pine]
text = e0def4
subtext = 908caa
main = 191724
sidebar = 1f1d2e
player = 1f1d2e
card = 26233a
shadow = 0f0d17
selected-row = e0def4
button = c4a7e7
button-active = 403d52
button-disabled = 403d52
tab-active = 26233a
notification = 9ccfd8
notification-error = eb6f92
misc = 6e6a86

[tokyo-night]
text = c0caf5
subtext = 9aa5ce
main = 1a1b26
sidebar = 16161e
player = 16161e
card = 292e42
shadow = 0f0f14
selected-row = c0caf5
button = 7aa2f7
button-active = 3b4261
button-disabled = 3b4261
tab-active = 292e42
notification = 73daca
notification-error = f7768e
misc = 565f89

[gruvbox-dark]
text = ebdbb2
subtext = a89984
main = 282828
sidebar = 1d2021
player = 1d2021
card = 3c3836
shadow = 141617
selected-row = ebdbb2
button = fabd2f
button-active = 504945
button-disabled = 504945
tab-active = 3c3836
notification = b8bb26
notification-error = fb4934
misc = 928374
"""
}
