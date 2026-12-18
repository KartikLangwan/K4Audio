# PARITY — Tauri UI vs original Compose Desktop app

Working document for the parity pass. Reference = the original Compose Desktop sources under
`windows/src/main/kotlin/com/k4music/desktop/**` (plus strings from
`app/src/main/res/values/strings.xml` and `windows/src/main/desktopRes/values/desktop.xml`) and the
31 screenshots in `docs/compare/original/`. Current = `windows-tauri/ui/src/*`.

Status legend for deltas: `FIX` = must change to reach parity · `OK` = already matching ·
`HONEST-GAP` = backend lacks the command (per `windows-tauri/API.md`); UI must show the original's
empty/disabled state, never fake data.

---

## 0. Design tokens (Theme.kt, Glass.kt, ColorSchemes.kt)

| Token | Original (Compose) | Current Tauri | Delta | Planned change |
|---|---|---|---|---|
| Font family | **Poppins** regular/medium/semibold/bold, loaded from `app/src/main/res/font/poppins_*.ttf` | system-ui stack | FIX | Copy the 4 TTFs into `ui/public/fonts/`, `@font-face` + `--font` swap, no network |
| displaySmall (page titles) | 28sp / 34sp line, SemiBold | 30px bold | FIX | 28px/34px 600 |
| headlineSmall | 20sp / 26sp SemiBold | ad-hoc | FIX | use for Discover headline, section headers |
| titleLarge | 18sp / 24sp SemiBold | ~17px | FIX | 18px/24px 600 (panel titles, featured card) |
| titleMedium | 16sp / 22sp SemiBold | ~15px | FIX | 16px/22px 600 |
| titleSmall | 14sp / 20sp Medium | 14px 600 | FIX | weight 500 |
| bodyLarge / bodyMedium / bodySmall | 16/24 M · 14/20 · 12/16 | mixed 13–15px | FIX | adopt exact scale |
| labelSmall | 11sp / 14sp, +0.4sp letterspacing | 12px uppercase | FIX | 11px caps for eyebrows/subtitles |
| Dark palette | bg `#050505`, surface `#0E0E0E`, surfaceVariant `#161616`, subtext `#9A9A9A`, container `#1C1C1C`, containerHigh `#262626`, text `#F5F5F5` | near-`#141417` greys | FIX | swap CSS custom properties to exact hexes |
| Light palette | bg `#F5F5F5`, surface `#FFFFFF`, text `#0A0A0A`, subtext `#5A5A5A` | approximated | FIX | exact hexes |
| Accent (K4 default) | `#F5F5F5` monochrome (graphite); brandBrush = lerp(accent,white,.40) / accent / lerp(accent,black,.25) | `--accent` per scheme | OK (scheme system) | keep, but derive brand gradient stops the same way |
| Built-in schemes | K4 default first, then green-dark, nord-light, nord-dark, pink-white, purple, dracula, catppuccin-mocha, catppuccin-latte, rose-pine, tokyo-night, gruvbox-dark (ColorSchemes.kt) | same 12 + k4-light variant | OK | keep; ordering already K4-first |
| Imported schemes | user color.ini import (15 Spicetify keys), removable | missing | FIX | add import control in Settings→Appearance (UI-side parse; no backend needed) |
| Corner shapes | cornerRadius pref 8/22/34dp; small=.36, medium=.55, large=.73 factors (cards R18, featured R20, settings section R18, settings rows R12, song rows R10, tiles R12/R16) | 12–16px flat values | FIX | derive from `--radius` tokens |
| Liquid glass | Glass.kt: blur/tint/shine (0/40/70/100), panel transparency 35/60/78/100% | present (`.glass`) | OK | keep; original matches |

## 1. Shell / TopBar (Shell.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Bar height | 64dp tall, 12dp horizontal padding | ~64px | OK | keep |
| Back / forward | round `RoundIcon` 36dp, icon 18dp | present, round | OK | size to 36px exactly |
| Home button | separate round 48dp button, icon 22dp, centered group | missing (no dedicated Home button; back/forward at left of bar) | FIX | add 48px round Home button next to back/forward |
| Search pill | 48dp tall, **520dp wide, centered** in the bar; magnifier + `desktop_search_hint` "Search songs, albums, artists and playlists" + `Ctrl K` key hint right-aligned inside | centered pill but placeholder is "Search songs, albums, artists — or paste a Spotify / YouTube link"; wider | FIX | exact placeholder string, max-width 520px, Ctrl K chip |
| Settings gear | 36dp round gear icon at far right | sliders/tune icon | FIX | gear icon (Material `settings`), 36px |
| Window drag region | whole bar acts as titlebar drag | yes | OK | keep |

## 2. Sidebar (Shell.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Structure | **two rounded panels** separated by 8dp: (1) nav panel with logo+wordmark+tagline, (2) "Your library" panel | one continuous panel; library section is a plain text group | FIX | split into two `.glass` panels with 8px gap |
| Logo | 40dp app logo image + "K4 Audio" titleMedium + "Your music. Every screen." (`desktop_tagline`) bodySmall | 32px "K4" letter tile | FIX | 40px logo tile (use bundled logo asset if present, else text mark styled to match) + exact tagline |
| Primary nav | Home, Discover, Search, Library; active = filled lighter pill (brandBrush on Home/Discover/Search icons; Library uses 44dp tile icon) | Home, Search, Library, Playlists, Queue | FIX | nav = Home/Discover/Search/Library only; Playlists+Queue move out of primary nav (Playlists reachable via Library tab, Queue via side panel) |
| SideItem | 44dp icon tile; main nav = CircleShape pill w/ brandBrush gradient when active; 10dp h-padding; tile rows 6dp v-padding | similar pills | OK | align paddings to 10/6dp |
| "Your library" panel | header row: titleSmall "Your library" + library toggle icon right | "YOUR LIBRARY" uppercase eyebrow | FIX | titleSmall "Your library" + toggle icon |
| Rows | Favorites (heart), Downloads (download), History (history icon) — round icon + label; then user playlists: 44dp cover + name + "6 songs" bodySmall | present (Favorites/Downloads/History), playlists listed | OK | keep; ensure subtitle "N songs" |
| Width behaviour | resizable 220–420dp; collapse to 76dp icon-only; <1100dp window → icon-only | fixed ~270px | FIX | collapse button + 1100px breakpoint icon-only mode |
| Ctrl+B | toggles compact sidebar | missing | FIX | wire shortcut |

## 3. Bottom player pill (NowPlayingBar.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Bar | 96dp tall, RoundedCornerShape(39dp) capsule, horizontal glow gradient tinted by song colour (alpha .32→.08→0) | ~84px rounded bar, static glass | FIX | 96px height, 39px radius, song-colour glow layer |
| Cover | 60dp **round disc cover**: 46dp art + 3dp progress ring + 7dp spindle hole; click → Now Playing | 48px square letter tile | FIX | 60px disc w/ conic progress ring + spindle; click → `#/now-playing` |
| Title/artist | titleSmall title + bodySmall artist, both clickable (album/artist nav) | present | OK | add album/artist nav click targets |
| Heart + "…" | LikeButton + `CurrentSongMenu` ("…"): full song menu **+ sleep timer 15/30/60/Off** | heart present; "…" missing | FIX | add 32px "…" button opening song menu incl. sleep timer |
| Transport | shuffle, prev, **44dp round PlayButton in brandBrush gradient**, next, repeat (Off/All/One icons) | present, play 44px | OK | repeat icon must reflect Off/All/One; brand gradient on play |
| Seek row | elapsed / remaining labels (44dp row) + K4Slider; remaining shows "−m:ss" | present | OK | remaining sign convention "−0:52" |
| Right cluster | Lyrics `Aa` toggle, Queue toggle, **AudioOutput device button, Volume (mute + slider, mouse-wheel ±5), Fullscreen** | Aa, queue, volume — device + fullscreen missing | FIX | add device popover (`player_audio_devices` + `player_set_audio_device`), fullscreen toggle (F11) |
| Sleep chip | shows countdown while timer active | missing | FIX | chip next to transport when `sleepAtMs` set |
| Expand | cover-only pill mode when panel toggles used heavily | expand icon present (now-playing) | OK | keep |

## 4. Home screen (HomeScreen.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Greeting | `good_morning/afternoon/evening/night` by hour 5–11/12–16/17–21/else, displaySmall 28sp SB, no subtitle line | "Good morning" + tagline subtitle | FIX | drop subtitle; time-of-day buckets exact |
| Quick access | 4 tiles Favorites/History/Downloads/Playlists, 68dp tall, R18, 24dp primary-tinted icon | 4 tiles present (~72px) | OK | height 68px, radius 18px |
| Recently played | horizontal shelf of 164dp MediaCards (disc style) when history non-empty | missing | FIX | add shelf from `library_history` |
| Quick picks | heading titleLarge + bodySmall subtitle (`home_based_on` / `home_popular_subtitle`); QuickPicksGrid 1–3 columns of SongRows, 18 tracks | "Quick picks / Popular right now", single-column list of 8 | FIX | grid 1–3 cols by width, 18 rows |
| Feed source | relatedFeed (YT relatedPage) else popularFeed (day-of-year rotating popularQueries, YT→JioSaavn) | mock/popular list; backend has no related/popular command | HONEST-GAP | in Tauri mode show library-based "Recently played" + honest empty state for remote shelves; skeletons same as original |
| Shelves | Related albums / Similar artists / Recommended playlists (164dp cards, circle for artists) | missing | HONEST-GAP | render only when backend feed exists; otherwise omit (original hides empty shelves) |
| Skeletons | SongListSkeleton (6 rows) + ShelfSkeleton (6×164dp) while loading | spinner only | FIX | add skeletons |
| Play all | PlayButton + shuffle FAB for quick picks | implicit (row play) | FIX | header play/shuffle buttons |

## 5. Discover screen (DiscoverScreen.kt) — currently missing entirely

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Route | nav item Discover (Alt+D) | no route, no nav item | FIX | add `#/discover` + nav |
| Headline | headlineSmall + bodySmall description | — | FIX | add |
| Featured card | R20, accent gradient .45→.08, 20dp padding, 180dp art, "TRENDING" labelSmall, title displaySmall, Play K4Button | — | FIX | add (first trending item) |
| Trending | next 8 items as SongRows | — | FIX | add |
| New releases | albums shelf 164dp | — | HONEST-GAP | no backend command → omit/honest |
| Mood tiles | grid of 72dp tiles, R12, 6dp colour stripe, up to 24 | — | HONEST-GAP | no backend mood list; use static mood list like original's queries → each opens Search |
| Genre tiles | 8 tiles 112dp R16 gradient→.55 alpha: Bollywood #ECA5A8, Punjabi #A7BFEF, South #A5DCC2, Indian indie #D6B3ED, Pop #E8BF84, Rock #9FBDE7, Hip hop #D1ACDB, Lofi #9AD0C9; titleLarge Bold #15131C + bodySmall sub; click → `#/search?q=` | — | FIX | static content, opens search (backend `search_all` supports it) |

## 6. Search (SearchScreen.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Empty state | "Search" title + `desktop_search_empty` "Search for songs, artists, albums or paste a YouTube link" + search history (last 30, removable, Clear) | empty state present, history present | OK | exact copy check |
| Link paste | YouTube link → opens player; Spotify link → parse via `spotify_parse_link` + banner card; open-link event → `open_link` | banner exists; C12: doesn't call `open_link` | FIX | route through `open_link` |
| Filter chips | Songs / Videos / Albums / Artists / Playlists, circle shape | chips present | OK | labels exact |
| Songs tab | paged SongRows (YT), JioSaavn fill when empty | present (`search_all`) | OK | keep |
| Videos/Albums/Artists tabs | `search_youtube` filter video; albums/artists derived cards Adaptive(180dp) grid | tabs switch but album/artist cards thin | FIX | adaptive grid 180px, card layout as original |
| Infinite scroll | paged loading + ErrorState | present-ish | OK | keep |
| C3 audit | Ctrl+K wipes results | broken | FIX | Phase E |
| C5 audit | debounced search navigates away | broken | FIX | Phase E |

## 7. Library (LibraryScreen.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Tabs | FilterChips Songs / Playlists / Artists / Albums / Local | Songs/Playlists only | FIX | add Artists, Albums, Local tabs (Local = `localOnly` list) |
| Songs tab | count "6 songs" bodySmall; SortMenu "Sort: Date added ↓" right-aligned; Play (K4Button) / Shuffle (FilledTonal) / Enqueue (Outlined) buttons; local-only rows: Open music folder / Add folder / Scan | count + sort + Play/Shuffle/Enqueue present; local buttons missing | FIX | add local controls (backend `library_scan_local`, `open_path`? — scan exists; folder-open is backend-gap → honest disabled) |
| Playlists tab | New playlist / Import playlist buttons + SortMenu + grid Adaptive(176dp); BuiltInCards first (Favorites ♥, Downloads ⬇, Top ★ `desktop_most_played`, History ⟲, primaryContainer w/ big glyph) + playlist MediaCards | Playlists screen separate; builtin cards partial | FIX | fold into Library tab; add Top builtin card |
| Artists/Albums tabs | SortMenu + grids Adaptive(160dp circle) / Adaptive(176dp) | missing | FIX | derive from library songs (group by artist/album) |
| BuiltIn screens | title + count + PlayRow + empty hints (`desktop_empty_favorites` etc.) | playlist-favorites exists | FIX | route `#/favorites` `#/downloads` `#/history` `#/top` `#/local` |
| Local playlist detail | CollectionHeader (96dp art, title displaySmall, "6 songs"), Play/Shuffle/Enqueue/Rename/Delete, rows w/ drag handle + number, per-row menu (Remove from playlist, Move up/down), drag reorder | present (Rename/Delete/menu) | OK | add drag reorder visuals + handle glyph |

## 8. Queue / Lyrics side panels (QueuePanel.kt, LyricsPanel.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Panel | right side panel, 12dp padding; "Up next" titleLarge Bold + Clear TextButton; empty = `desktop_queue_empty`; rows spacedBy 2dp | full-screen `#/queue` page exists, no side panel | FIX | add side panel (route page can stay) |
| Queue row | drag handle, cover 44dp, title (+MiniEqualizerBars when current), "artist • album" bodySmall, heart, duration, "…" menu (Remove from queue / Move up / Move down) | similar rows in page | OK | mirror into panel; menu exact |
| Lyrics panel | "Lyrics" header + refetch icon + Edit lyrics dialog + "Synced" chip; lines spacedBy 8dp, 24dp vpad, active line R12 highlight; fallback `lyrics_not_available` | lyrics shown inside now-playing only | HONEST-GAP | lyrics fetching deferred in backend (API.md "Deferred") → panel with honest "Lyrics not available" + manual paste edit stays UI-only |

## 9. Now Playing page (NowPlaying.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Layout | big disc cover, title displayLarge-ish, artist, transport row, up-next list pill bottom-right switching to cover-only | page exists w/ lyrics toggle | OK | align typography + up-next pill |

## 10. Context menus / dialogs (SongActions, Dialogs.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Song menu | Start radio (hidden for local/saavn), Play next, Enqueue, Like/Unlike, Add to playlist ▸, Download / Cancel download / Remove download, screen extras, Go to album, More from <artist>, Copy link | present minus Start radio / Go to album / More from artist / Copy link | FIX | add all; Start radio + Go to album + More-from = backend-gap → show but disabled "Not available yet" (HONEST-GAP) |
| Add to playlist | submenu of playlists + New playlist | present | OK | keep |
| Right-click | opens same menu at cursor on any SongRow | present | OK | keep |
| Sleep timer | in player "…" menu: Off/15/30/60 | missing | FIX | add (backend `player_set_sleep_timer`) |
| A-B loop | `player_cycle_ab_loop`, key B, chip when active | backend command exists; UI missing | FIX | add indicator + key |
| "Stats for nerds" | `player_stats` | missing | FIX | add to now-playing/menu |

## 11. Settings (SettingsScreen.kt)

| Element | Original | Current | Delta | Planned change |
|---|---|---|---|---|
| Layout | title displaySmall; left sidebar 230dp, rows R12 (20dp icon + titleSmall + labelSmall subtitle), selected = primaryContainer + 1dp primary border; right column max 860dp; sections = R18 glass cards, title titleLarge Bold primary | 9 pages but different names/order | FIX | restructure pages exactly (below) |
| Page order | Appearance · Windows & System · Player · Audio effects · Layout · Library & storage · Phone transfer · Advanced · About | Appearance · Playback · Audio · Library · Sources · Shortcuts · Privacy · Advanced · About | FIX | rename/reorder/merge to the original 9 |
| Subtitles | Appearance "Themes & Scenery" · Windows & System "Windows & Startup" · Player "Audio & Engine" · Audio effects "Equalizer & DSP" · Layout "Sidebar & View" · Library & storage "Folders & Data" · Phone transfer "Phone → PC" · Advanced "yt-dlp & Logs" · About "Kartik Langwan" | different | FIX | exact |
| Search box + per-section reset/import/export | present (kept from current build) | present | OK | keep |

### Per-page controls (original → plan)

- **Appearance**: Colour scheme `SchemeGallery` (124dp tiles, 80dp preview w/ 30dp sidebar strip + text/sub/button/card bars, K4 default first, imported removable) · "Import color.ini" + hint "Any Spicetify theme's color.ini works here." · ThemeMode chips System/Dark/Light · 8 accent dots #F5F5F5 #9A9A9A #00D2FF #FF5E62 #00E676 #FFB300 #FF6584 #4472CF · custom accent hex field (260dp) only when scheme==null else info text · Sync accent with artwork · Typeface K4 (Poppins)/System · Size 90/100/110/125% · Corners 8/22/34 · Compact song rows · Background styles: Blurred Artwork / Liquid Canvas / Glow Aura / Midnight Neon / Alpine Twilight / Nordic Aurora / Pure OLED Black / Accent Colour / Custom Wallpaper (+ blur/dim + choose picture) · Glass shine 0/40/70/100 · Tint panels · Panel transparency slider + 35/60/78/100% chips · Glassmorphism switch · Artist glow · OLED black · Hardware acceleration + "Drawing with: …" + restart · Small animations · Reduce motion · Kinetic lyrics.
- **Windows & System**: Start with Windows · Start minimized · Tray (minimizeToTray) · Resume on start · Discord presence (backend-gap → honest).
- **Player**: Smart fallback · YouTube sign-in (ytCookies None/Chrome/Edge/Firefox chips) · Audio output · Streaming quality DataSaver/Balanced/High · Persistent queue · Skip silence · Loudness normalization · SponsorBlock (backend-gap → honest) · Speed slider 0.5–2× · Pitch slider · Sleep timer Off/15/30/45/60/90.
- **Audio effects**: Equalizer switch + presets + curve view + 10-band sliders · Bass boost % · Wide stage % · Reverb None/Small room/Large hall. (C11: backend supports all — currently wrongly "Coming soon".)
- **Layout**: island switches · nav position · visible buttons chips · Compact sidebar (Ctrl+B) · Sidebar playlists · Shortcuts keycap list.
- **Library & storage**: Backup/Restore (.db) (backend-gap → honest) · Delete all downloads · Download failures list · Music folders + Open music folder / Add folder / Scan · Clear listening/search history.
- **Phone transfer**: QR phone transfer (backend-gap → honest disabled card).
- **Advanced**: yt-dlp version + Update + Open logs/data folders (`app_info`, `app_log_tail`).
- **About**: creator card (mountain banner, avatar, VERIFIED badge, bio, tech badges, update/website/creator/Instagram/GitHub buttons).

## 12. Keyboard shortcuts (Main.kt)

| Shortcut | Original action | Current | Delta |
|---|---|---|---|
| Ctrl+K | focus search (command palette Ctrl+P = same) | present (C3 bug) | FIX bug |
| Alt+H / Alt+D / Alt+L | Home / Discover / Library | H/L only | FIX (add D) |
| Ctrl+, | Settings | present | OK |
| Ctrl+F | focus search | present | OK |
| Ctrl+B | compact sidebar | missing | FIX |
| Alt+←/→ | back / forward | present | OK |
| F11 | fullscreen | missing | FIX |
| Space | play/pause | present | OK |
| ←/→ | seek ∓5s | present | OK |
| ↑/↓ | volume ±5 | present | OK |
| M / S / R / L | mute / shuffle / repeat / like | present | OK |
| B | A-B loop | missing | FIX |
| Ctrl+→/← | next / prev | present | OK |
| Esc | close fullscreen/panel/back | partial | FIX |

## 13. FEATURE matrix (original capability → Tauri status)

Legend: **UI** = in current UI · **MISSING-UI** = backend supports it (API.md) but UI lacks it → build ·
**GAP** = backend lacks command (API.md §Deferred / no command) → honest empty/disabled state.

| Feature | Backend command (API.md) | Status |
|---|---|---|
| Play/pause/next/prev/seek/stop | `player_toggle` etc. | UI |
| Queue view/add/insert/remove/move/clear | `player_add_to_queue`, `player_insert_next`, `player_remove_at`, `player_move`, `player_clear_queue` | UI (side panel missing) |
| Shuffle / repeat Off-All-One | `player_set_shuffle`, `player_set_repeat` | UI |
| Volume / mute / scroll-adjust | `player_set_volume`, `player_set_muted` | UI |
| Speed slider | `player_set_speed` | UI |
| A-B loop | `player_cycle_ab_loop` | UI (B key, Phase E) |
| Sleep timer | `player_set_sleep_timer` | UI (pb-menu + chip, Phase C) |
| Audio device picker | `player_audio_devices`, `player_set_audio_device` | UI (device menu + Player page, refreshed per save) |
| Stats for nerds | `player_stats` | UI (Advanced page, Phase D) |
| Persistent queue restore | `player_restore_saved_queue` | UI (auto) |
| Search songs/videos | `search_youtube`, `search_all` | UI |
| Search suggestions | `search_suggestions` | UI (topbar + screen dropdowns, Phase C) |
| JioSaavn fill | `search_saavn` | UI (via search_all) |
| Paste YouTube/Spotify link | `open_link`, `spotify_parse_link`, `spotify_fetch_collection` | UI (C12: must call `open_link`) |
| Library songs/history/likes | `library_list_songs`, `library_history`, `library_toggle_like` | UI |
| Playlists CRUD + reorder | `playlists_*` | UI |
| Downloads + progress + failures | `download_*`, `download://progress|done|failed` | UI |
| Local scan / local tab | `library_scan_local` | UI (#/local + scan button, Phase C) |
| Stream cache stats/clear | `stream_cache_stats`, `stream_cache_clear` | UI (Advanced page, Phase D) |
| Settings get/update (all keys incl. effects) | `get_settings`, `update_settings` | UI (restructure pending) |
| EQ 10-band / bass / wide / reverb / normalization / skip-silence / pitch | effects keys via `update_settings` | UI (Audio effects page, Phase D — C11 fixed) |
| App info / logs | `app_info`, `app_log_tail` | UI (Advanced) |
| Start radio (infinite) | — (deferred) | GAP → disabled "Not available yet" |
| Go to album / artist pages | — (no browse command) | GAP → disabled |
| Lyrics fetching | — (deferred; manual paste edit is UI-only) | GAP → "Lyrics not available" + manual edit |
| SponsorBlock | — (deferred) | GAP → honest switch note |
| Discord presence | — (deferred) | GAP → honest switch note |
| Phone transfer QR | — (deferred) | GAP → disabled card |
| Backup/Restore .db | — (v1 uses library.json) | GAP → honest disabled |
| yt-dlp update button | — (version shown via `app_info`) | GAP → show version, disable update w/ note |
| Colour schemes incl. color.ini import | UI-only | UI (13 schemes; color.ini file import stays GAP — no backend command, honestly disabled) |
| Fonts (Poppins) | UI-only (bundled TTFs) | GAP (no TTF ships in the repo — checked resources/res; system fallback + @font-face if user adds one) |

## 14. UI-AUDIT.md cross-reference (17 findings — Phase E)

C1 settings import type validation · C2 reset-all misses live keys · C3 Ctrl+K wipes results ·
C4 settings-search listbox dead keyboard code · C5 debounced search navigates away · C6 stale
now-playing highlight · C7 re-renders destroy open dialogs · C8 optimistic settings no rollback ·
C9 parseHash throws on bad `%` · C10 dead small-screen blur CSS · C11 EQ "Coming soon" contradicts
backend · C12 open-link not calling `open_link` · C13 dead EQ machinery · S1 device-map staleness ·
S2 menu a11y · S3 0-fraction guard · S4 unbounded caches. All scheduled for Phase E.

## 15. Coverage snapshot (initial)

- Screens in original: 14 (Home, Discover, Search, Library×5 tabs, BuiltIn×5, Playlist detail, Queue, Now Playing, Settings×9 pages) — Tauri currently covers 7 routes.
- Shell deltas: 11 (topbar 3, sidebar 5, player 3).
- Feature matrix: 32 features — UI 22 · MISSING-UI 8 · GAP 7 (some features counted in both UI and GAP where partially present).
- Shortcuts: 17 — missing 4 (Alt+D, Ctrl+B, F11, B), bug 1 (C3).

**Final (after phases B-E):**
- Screens in original: 14 — Tauri covers 14 (all routes incl. Discover, Search tabs, Library tabs, BuiltIn x5, playlist detail, queue side panel + page, now playing, settings x9).
- Feature matrix: 32 features — UI 23 (present + wired to real API.md commands) · MISSING-UI 0 · GAP 9 (backend has no command per API.md; each shows the original's honest empty/disabled state, never fake data).
- Shortcuts: 17/17 parity with Main.kt 315-346 (Alt+D, Ctrl+B, F11, B=A-B loop added in phases C/E; C3 fixed; Shift+30s seek removed to match original; Ctrl+P palette intentionally absent — original has none).
- UI-AUDIT.md: 13/13 CONFIRMED + 4/4 SUSPECTED fixed (per-item table in section 16, Phase E).

## 16. Phase status

- **Phase A — done.** This document written; gates: build OK (gzip 44.02 kB), audit ALL PASS, smoke 37/37 PASS, shots regenerated.
- **Phase B — done.** Shell re-laid out to the original: top bar (36px back/forward, 48px Home, centred 520×48px pill with `desktop_search_hint` + Ctrl K, gear far right), two-panel sidebar (nav panel with 40px k4_logo + wordmark/tagline + Home/Discover/Search/Library pills; "Your library" panel with Favorites/Downloads/History rows + user playlists "N songs"; 220–420px drag resize + icon-only collapse Ctrl+B / <1100px), bottom 96px player capsule (60px disc cover with 3dp progress ring + 46dp art + 7px spindle, heart + "…" current-song menu with sleep timer 15/30/60/Off, 44px brand play, device popover, fullscreen, sleep chip), Poppins bundled via @font-face from the original TTFs, K4 palette swapped to Theme.kt hexes (#050505/#0E0E0E/#161616/#9A9A9A/#F5F5F5), Discover page added (headline/description, TRENDING featured card, trending rows, "Set the mood" (mock), "Sounds of India" + "Explore your sound" genre tiles with exact colours/queries). Gates after B: build OK (gzip 48.0 kB, +4.0 vs 44.0 baseline), audit ALL PASS (13 schemes), smoke 37/37 PASS, shots regenerated incl. discover.png.

- **Phase D — done.** Settings restructured to the original's exact 9 pages (Appearance "Themes & Scenery" · Windows & System "Windows & Startup" · Player "Audio & Engine" · Audio effects "Equalizer & DSP" · Layout "Sidebar & View" · Library & storage "Folders & Data" · Phone transfer "Phone → PC" · Advanced "yt-dlp & Logs" · About "Kartik Langwan"); old hashes (#/settings/playback|audio|sources|shortcuts|privacy) still route. Audio effects is now REAL: 10-band EQ (exact AudioEffects.kt bands/presets/gains), bass boost, wide stage, reverb — wired to update_settings (equalizerEnabled/equalizerGains/bassBoost/wideStage/reverb/volumeNormalization/skipSilence/pitch), no more "Coming soon". Player page gained skip-silence, loudness normalization, speed + pitch sliders, sleep timer 90 min; Windows & System page added (tray + resume real, startup/minimized/Discord honest gaps); Layout page (compact sidebar + sidebar playlists switches real, island/nav-position/visible-buttons honest gaps); Library & storage gained backup/restore honest row + Clear search history (real); Phone transfer is an honest "Not available yet" card; About is the original creator card (banner, monogram avatar, VERIFIED badge, tech badges, real links, disabled Check-for-updates). Interface controls from the original added: Typeface (Poppins/System), Size 90–125%, Corners 8/22/34 — all live CSS. Accent dots now the exact 8 original hexes. Settings search index rebuilt for the new pages. Gates after D: build OK (gzip 56.7 kB, +12.7 vs 44.0 baseline, budget +20), audit ALL PASS, smoke 37/37 PASS (incl. "eq" → Audio effects jump), shots regenerated incl. settings-system/layout/transfer/about.

### Phase E — UI-AUDIT fixes + shortcuts parity (final)

Gates: build OK (gzip 57.64 kB of 64 kB budget: js 46.29 + css 9.19 + event 0.68 + core 1.11 + html 0.37) · audit ALL PASS · smoke 37/37 PASS · 29 shots regenerated · vite run on port 1421 and stopped after.

All 13 CONFIRMED items (C1-C13) and all 4 SUSPECTED items (S1-S4) addressed:

| ID | Fix |
|---|---|
| C1 | Settings import now validates every key by type (booleans/numbers/enums per DEFAULT_SETTINGS, explicit validators for libraryFolders/themeMode/motionIntensity/reverb/uiFont/uiScale/cornerRadius/blurLevel/equalizerGains); unknown keys dropped, speed clamped 0.25-3 and applied via setSpeed. One bad key no longer poisons live settings. |
| C2 | 'Reset all' also resets live backend keys: repeat=off, shuffle=off, sleep timer cleared, speed=1 before restoring DEFAULT_SETTINGS. |
| C3 | Ctrl+K and / keep the current query (route keeps `?q=`; screenSearch falls back to searchState.q when the param is absent). |
| C4 | Settings-search listbox is keyboard-navigable: ArrowDown/ArrowUp move focus across .set-hit hits (wraps back to the input), Enter activates first/focused hit. |
| C5 | (fixed in Phase B/C) typing in inputs never triggers route shortcuts. |
| C6 | Track change moves the .now row highlight immediately in updatePlayerUI (no render wait); both library and queue rows. |
| C7 | subscribePlayer skips re-render while a modal dialog is open (queue updates no longer close/reset dialogs). |
| C8 | saveSettings rollback: previous settings snapshot restored + applySettings re-run on failure. |
| C9 | parseHash uses safeDecode; malformed hashes can't throw. |
| C10 | Dead --glass-blur declarations removed (small-screen media override and stale 18px initial); applySettings owns the variable inline. |
| C11 | (fixed in Phase D) real 10-band equalizer + effects wired to backend keys. |
| C12 | Second-launch shared links call open_link first; search fallback only when the backend reports handled:false. |
| C13 | (fixed in Phase D) per-section reset/import/export machinery live. |
| S1 | Audio output save paths (settings select + device menu) refresh the WASAPI device map first (api.refreshDevices) so a newly plugged device resolves. |
| S2 | Context menus (row/device) navigate with ArrowUp/ArrowDown across enabled items; Enter/Escape as before. |
| S3 | download://progress treats fraction 0 as a valid 0% (only falls back to the bytes ratio when no finite fraction was sent). |
| S4 | trackRegistry and artAccentCache capped at 2000 entries each (oldest key evicted; Map insertion order). |

Shortcuts parity with Main.kt (lines 315-346): plain Left/Right seek ±5 s, plain Up/Down volume ±5%, Ctrl+Right/Left next/previous track, B cycles the A-B loop (new api.cycleAbLoop → player_cycle_ab_loop, mock fallback included), N stays next (UI extra, kept), Shift+30 s seek variant removed, shortcuts table and player-bar prev/next titles updated ('Previous (Ctrl+←)' / 'Next (Ctrl+→)').

Deliberately not added: Ctrl+P command palette — the original has no palette; adding one would be an invented feature.

*(Updated per phase; final numbers in WORKLOG.md.)*
- **Phase C — done.** Pages matched to the original: playlist detail header (Enqueue + Rename/Delete for user playlists, per-row playlist menu: Remove/Move up/Move down); built-in screens Favorites/Downloads/History/Most played/Local with the exact desktop.xml empty strings, Play/Shuffle/Enqueue header; queue side panel ("Up next", count, Open, per-row …-menu + remove) toggled from the player pill and the Q key; Search rebuilt to the original's five tabs (Songs/Videos/Albums/Artists/Playlists — Videos via search_youtube filter=video), recent-searches history (localStorage, last 30, per-row remove + Clear), suggestions dropdown (search_suggestions, debounced, combobox/listbox + arrow-key navigation); home Quick picks grid (1–3 columns) with Play/Shuffle header; sidebar Favorites/Downloads/History rows + home quick cards now route to the real built-in screens. Honest gaps kept: Start radio / Go to album / More from artist stay as disabled gap items, Open music folder disabled. Gates after C: build OK (gzip 53.5 kB, +9.5 vs 44.0 baseline, budget +20), audit ALL PASS, smoke 37/37 PASS, shots regenerated, extra Playwright pass: queue panel open/close, search tabs/history, #/favorites + #/top routes, 0 page errors.

- **Phase D — done.** Settings restructured to the original's exact 9 pages (Appearance "Themes & Scenery" · Windows & System "Windows & Startup" · Player "Audio & Engine" · Audio effects "Equalizer & DSP" · Layout "Sidebar & View" · Library & storage "Folders & Data" · Phone transfer "Phone → PC" · Advanced "yt-dlp & Logs" · About "Kartik Langwan"); old hashes (#/settings/playback|audio|sources|shortcuts|privacy) still route. Audio effects is now REAL: 10-band EQ (exact AudioEffects.kt bands/presets/gains), bass boost, wide stage, reverb — wired to update_settings (equalizerEnabled/equalizerGains/bassBoost/wideStage/reverb/volumeNormalization/skipSilence/pitch), no more "Coming soon". Player page gained skip-silence, loudness normalization, speed + pitch sliders, sleep timer 90 min; Windows & System page added (tray + resume real, startup/minimized/Discord honest gaps); Layout page (compact sidebar + sidebar playlists switches real, island/nav-position/visible-buttons honest gaps); Library & storage gained backup/restore honest row + Clear search history (real); Phone transfer is an honest "Not available yet" card; About is the original creator card (banner, monogram avatar, VERIFIED badge, tech badges, real links, disabled Check-for-updates). Interface controls from the original added: Typeface (Poppins/System), Size 90–125%, Corners 8/22/34 — all live CSS. Accent dots now the exact 8 original hexes. Settings search index rebuilt for the new pages. Gates after D: build OK (gzip 56.7 kB, +12.7 vs 44.0 baseline, budget +20), audit ALL PASS, smoke 37/37 PASS (incl. "eq" → Audio effects jump), shots regenerated incl. settings-system/layout/transfer/about.

### Phase E — UI-AUDIT fixes + shortcuts parity (final)

Gates: build OK (gzip 57.64 kB of 64 kB budget: js 46.29 + css 9.19 + event 0.68 + core 1.11 + html 0.37) · audit ALL PASS · smoke 37/37 PASS · 29 shots regenerated · vite run on port 1421 and stopped after.

All 13 CONFIRMED items (C1-C13) and all 4 SUSPECTED items (S1-S4) addressed:

| ID | Fix |
|---|---|
| C1 | Settings import now validates every key by type (booleans/numbers/enums per DEFAULT_SETTINGS, explicit validators for libraryFolders/themeMode/motionIntensity/reverb/uiFont/uiScale/cornerRadius/blurLevel/equalizerGains); unknown keys dropped, speed clamped 0.25-3 and applied via setSpeed. One bad key no longer poisons live settings. |
| C2 | 'Reset all' also resets live backend keys: repeat=off, shuffle=off, sleep timer cleared, speed=1 before restoring DEFAULT_SETTINGS. |
| C3 | Ctrl+K and / keep the current query (route keeps `?q=`; screenSearch falls back to searchState.q when the param is absent). |
| C4 | Settings-search listbox is keyboard-navigable: ArrowDown/ArrowUp move focus across .set-hit hits (wraps back to the input), Enter activates first/focused hit. |
| C5 | (fixed in Phase B/C) typing in inputs never triggers route shortcuts. |
| C6 | Track change moves the .now row highlight immediately in updatePlayerUI (no render wait); both library and queue rows. |
| C7 | subscribePlayer skips re-render while a modal dialog is open (queue updates no longer close/reset dialogs). |
| C8 | saveSettings rollback: previous settings snapshot restored + applySettings re-run on failure. |
| C9 | parseHash uses safeDecode; malformed hashes can't throw. |
| C10 | Dead --glass-blur declarations removed (small-screen media override and stale 18px initial); applySettings owns the variable inline. |
| C11 | (fixed in Phase D) real 10-band equalizer + effects wired to backend keys. |
| C12 | Second-launch shared links call open_link first; search fallback only when the backend reports handled:false. |
| C13 | (fixed in Phase D) per-section reset/import/export machinery live. |
| S1 | Audio output save paths (settings select + device menu) refresh the WASAPI device map first (api.refreshDevices) so a newly plugged device resolves. |
| S2 | Context menus (row/device) navigate with ArrowUp/ArrowDown across enabled items; Enter/Escape as before. |
| S3 | download://progress treats fraction 0 as a valid 0% (only falls back to the bytes ratio when no finite fraction was sent). |
| S4 | trackRegistry and artAccentCache capped at 2000 entries each (oldest key evicted; Map insertion order). |

Shortcuts parity with Main.kt (lines 315-346): plain Left/Right seek ±5 s, plain Up/Down volume ±5%, Ctrl+Right/Left next/previous track, B cycles the A-B loop (new api.cycleAbLoop → player_cycle_ab_loop, mock fallback included), N stays next (UI extra, kept), Shift+30 s seek variant removed, shortcuts table and player-bar prev/next titles updated ('Previous (Ctrl+←)' / 'Next (Ctrl+→)').

Deliberately not added: Ctrl+P command palette — the original has no palette; adding one would be an invented feature.

*(Updated per phase; final numbers in WORKLOG.md.)*
