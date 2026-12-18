import './style.css'
import {
  api, parseLink, DEFAULT_SETTINGS, backendMode, sanitizeImportedSchemes,
  type Track, type Playlist, type PlayerState, type Settings, type HomeData,
  type SearchResults, type RepeatMode, type ImportedScheme, type YtdlpVersion,
  type WantedSong, type UpdateInfo, type Card, type Shelf, type Page, type Lyrics, type SavedCard, type TransferState,
  fileUrl, parseLrc, BACKGROUNDS, providerArtwork,
} from './api'
import { coverColor, sizedArtwork, spotifyCoverId, youtubeCover } from './cover'
import { hasDevanagari, romanize } from './romanize'
import { ICONS, svgIcon } from './icons'

/* --------------------------------------------------------------- icons */
const P: Record<string, string> = {
  sync: '<path d="M20 12a8 8 0 0 1-14.3 4.9M4 12a8 8 0 0 1 14.3-4.9"/><path d="M18.5 3v4.5H14M5.5 21v-4.5H10"/>',
  pencil: '<path d="M4 20l1-4L16.5 4.5l3 3L8 19z"/>',
  picture: '<rect x="3" y="4.5" width="18" height="15" rx="3"/><circle cx="8.5" cy="9.5" r="1.8"/><path d="M4 17.5l5.5-5 4 3.5 2.5-2.5 4 4"/>',
  handle: '<path d="M5 9h14M5 15h14"/>',
  queue: '<path d="M4 6h16M4 12h16M4 18h9"/><path d="M17 15.5v6l5-3z" fill="currentColor" stroke="none"/>',
  music: '<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>',
  x: '<path d="M5 5l14 14M19 5L5 19"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  chevU: '<path d="M5 14.5L12 8l7 6.5"/>',
  chevD: '<path d="M5 9.5L12 16l7-6.5"/>',
  folder: '<path d="M3 6a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z"/>',
  sliders: '<path d="M6 4v6M6 14v6M12 4v3M12 11v9M18 4v9M18 17v3"/><circle cx="6" cy="12" r="2"/><circle cx="12" cy="9" r="2"/><circle cx="18" cy="15" r="2"/>',
  palette: '<path d="M12 3a9 9 0 1 0 0 18c1.5 0 2-1 2-2s-.8-1.7-.8-2.6c0-1 .8-1.9 2-1.9H17a4.5 4.5 0 0 0 4.5-4.5C21.5 6 17.2 3 12 3z"/><circle cx="7.5" cy="10" r="1.1" fill="currentColor" stroke="none"/><circle cx="12" cy="7.5" r="1.1" fill="currentColor" stroke="none"/>',
  zap: '<path d="M13 2L4 14h6l-1 8 9-12h-6z"/>',
  shield: '<path d="M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6z"/><path d="M9 12l2 2 4-4"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 7.8h.01"/>',
  link: '<path d="M10 14a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-1.7 1.7"/><path d="M14 10a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l1.7-1.7"/>',
  check: '<path d="M4.5 12.5L10 18 19.5 6.5"/>',
  layers: '<path d="M12 3l9 5-9 5-9-5z"/><path d="M3 13l9 5 9-5"/>',
  panelR: '<path d="M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z"/><path d="M15 5v14"/>',
}
/** The original app's icon where it has one, else a line icon from above. */
const icon = (n: string, s = 20) => ICONS[n] ? svgIcon(n, s) :
  `<svg width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${P[n] ?? P.music}</svg>`

/* --------------------------------------------------------------- state */
const $ = (sel: string, root: ParentNode = document): HTMLElement | null => root.querySelector(sel) as HTMLElement | null
const $$ = (sel: string, root: ParentNode = document) => [...root.querySelectorAll(sel)] as HTMLElement[]

interface Route { name: string; param?: string; query: URLSearchParams }
const safeDecode = (s: string) => { try { return decodeURIComponent(s) } catch { return s } }
function parseHash(): Route {
  const h = location.hash.replace(/^#\/?/, '')
  const [path, qs] = h.split('?')
  const parts = path.split('/').filter(Boolean)
  return { name: parts[0] || 'home', param: parts[1] ? safeDecode(parts.slice(1).join('/')) : undefined, query: new URLSearchParams(qs ?? '') }
}
const go = (hash: string) => { if (location.hash === hash) render(); else location.hash = hash }

let settings: Settings = { ...DEFAULT_SETTINGS }
let player: PlayerState | null = null
let route: Route = parseHash()
let homeData: HomeData | null = null
let libraryData: Track[] | null = null
let playlistsData: Playlist[] | null = null
let searchState: { q: string; tab: string; results: SearchResults | null; videos: Track[] | null; error: string | null; link: { kind: string; type: string; title: string; tracks: Track[]; url?: string } | null } =
  { q: '', tab: 'songs', results: null, videos: null, error: null, link: null }
let audioDevices: string[] = []
let libraryTab = 'songs'
let librarySort = 'index'
let libraryDir: 'asc' | 'desc' = 'desc'
let queuePanelOn = false
let builtinTracks: Track[] = []
let suggestions: string[] = []
let sugOpen = false
// UI-AUDIT-2 C9/C13: which input opened the suggestion drop — on #/search both
// hosts exist, and the old "paint both" behaviour showed a duplicate dropdown.
let searchHistory: string[] = []
try {
  // UI-AUDIT-2 S5: a tampered k4.searchHistory (non-string entries) used to
  // crash every render via esc(h) — keep only shape-valid strings.
  const parsedHistory: unknown = JSON.parse(localStorage.getItem('k4.searchHistory') ?? '[]')
  searchHistory = Array.isArray(parsedHistory) ? parsedHistory.filter((h): h is string => typeof h === 'string').slice(0, 30) : []
} catch { searchHistory = [] }
/** Lyrics of the song on screen; `lines` is empty when there is no synced text. */
let lyrics: { id: string; loading: boolean; data: Lyrics; lines: Array<{ at: number; text: string }> } | null = null
/** Home: what the feed is based on, the shelves, and the last played songs. */
let homeFeed: { seed: Track | null; picks: Track[]; shelves: Shelf[]; recent: Track[] } | null = null
let exploreData: Shelf[] | null = null
let pageData: { key: string; page: Page | null; error: string } | null = null
let savedCards: SavedCard[] | null = null
const searchCards: Record<string, Card[] | null> = { album: null, artist: null, playlist: null }
let transfer: TransferState = { status: 'idle' }
let transferPoll: number | undefined
let updateText = ''
let updateUrl = ''
let topSearchValue = ''
let versionText = '…'
let toolsText = ''
let startupEnabled: boolean | null = null
let startupLoaded = false
let startupLoading = false
let startupError = ''
let ytdlpInfo: YtdlpVersion | null = null
let pendingRestorePath = ''
let libraryRestoreStatus: { pending: boolean; error: string | null } = { pending: false, error: null }
const ytdlpText = () => ytdlpInfo
  ? `Installed ${ytdlpInfo.installed ?? 'unknown'} · Latest ${ytdlpInfo.latest ?? 'unknown'} · ${ytdlpInfo.outdated ? 'Update available' : 'Up to date'}`
  : 'Finds the streams on YouTube. Updates itself every week; update now if songs stop playing.'
// Sidebar: resizable 220–420px like Shell.kt, collapsible to icon-only (Ctrl+B).
let sideCollapsed = false
let sideWidth = 280
let panelWidth = Math.max(280, Math.min(560, Number(localStorage.getItem('k4.panelW')) || 340))
try {
  sideCollapsed = localStorage.getItem('k4.sideCollapsed') === '1'
  sideWidth = Math.max(220, Math.min(420, Number(localStorage.getItem('k4.sideW')) || 280))
} catch { /* storage unavailable: defaults stay */ }
const virtualCleanups: Array<() => void> = []
function clearVirtual() { for (const fn of virtualCleanups.splice(0)) fn() }
let toastTimer: number | undefined
// Downloads: in-flight transfers by track id + last failure per id (row UI).
const downloadMap = new Map<string, { phase: string; fraction: number | null; title: string }>()
const downloadFailed = new Map<string, { message: string; title: string }>()
let cacheInfo: { bytes: number; files: number; maxBytes: number } | null = null

const saneDur = (s: number) => (Number.isFinite(s) && s > 0 ? Math.floor(s) : 0)
const fmt = (s: number) => { s = saneDur(s); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}` }
const fmtLong = (s: number) => { s = saneDur(s); const h = Math.floor(s / 3600), m = Math.round((s % 3600) / 60); return h ? `${h} hr ${m} min` : `${m} min` }
const fmtBytes = (n: number) => { if (!Number.isFinite(n) || n <= 0) return '0 MB'; const mb = n / 1_000_000; return mb >= 1024 ? `${(mb / 1024).toFixed(2)} GB` : `${mb >= 100 ? Math.round(mb) : mb.toFixed(1)} MB` }
/** Rust commands reject with a plain string; Errors with .message. Toast either. */
const errMsg = (e: unknown): string => (e instanceof Error ? e.message : String(e ?? 'Unknown error'))
const esc = (s: string) => s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]!))
const greeting = () => { const h = new Date().getHours(); return h < 5 ? 'Good night' : h < 12 ? 'Good morning' : h < 17 ? 'Good afternoon' : h < 21 ? 'Good evening' : 'Good night' }

function openDlg(sel: string) {
  const d = $(sel) as HTMLDialogElement | null
  if (d && !d.open) d.showModal() // showModal() on an open dialog throws
}

function toast(msg: string) {
  const t = $('#toast')!
  t.textContent = msg
  t.classList.add('show')
  window.clearTimeout(toastTimer)
  toastTimer = window.setTimeout(() => t.classList.remove('show'), 2600)
}

/* --------------------------------------------------------------- theme */
const SCHEMES: Array<{ id: string; label: string; bg: string; line: string; card: string; accent: string; light: boolean }> = [
  { id: 'k4-dark', label: 'K4 default', bg: '#050505', line: '#f5f5f5', card: '#161616', accent: '#f5f5f5', light: false },
  { id: 'k4-light', label: 'K4 light', bg: '#f5f5f5', line: '#0a0a0a', card: '#ffffff', accent: '#17171c', light: true },
  { id: 'green-dark', label: 'Green dark', bg: '#2e2837', line: '#ffffff', card: '#483b5b', accent: '#00e089', light: false },
  { id: 'nord-light', label: 'Nord light', bg: '#eceff4', line: '#2e3440', card: '#88c0d0', accent: '#88c0d0', light: true },
  { id: 'nord-dark', label: 'Nord dark', bg: '#2e3440', line: '#d8dee9', card: '#3b4252', accent: '#5e81ac', light: false },
  { id: 'pink-white', label: 'Pink white', bg: '#fafafa', line: '#17100f', card: '#fe6f61', accent: '#fe6f61', light: true },
  { id: 'purple', label: 'Purple', bg: '#0a0e14', line: '#ffffff', card: '#6f3c89', accent: '#6f3c89', light: false },
  { id: 'dracula', label: 'Dracula', bg: '#282a36', line: '#f8f8f2', card: '#6272a4', accent: '#ffb86c', light: false },
  { id: 'catppuccin-mocha', label: 'Catppuccin mocha', bg: '#1e1e2e', line: '#cdd6f4', card: '#313244', accent: '#cba6f7', light: false },
  { id: 'catppuccin-latte', label: 'Catppuccin latte', bg: '#eff1f5', line: '#4c4f69', card: '#ccd0da', accent: '#8839ef', light: true },
  { id: 'rose-pine', label: 'Rosé pine', bg: '#191724', line: '#e0def4', card: '#26233a', accent: '#c4a7e7', light: false },
  { id: 'tokyo-night', label: 'Tokyo night', bg: '#1a1b26', line: '#c0caf5', card: '#292e42', accent: '#7aa2f7', light: false },
  { id: 'gruvbox-dark', label: 'Gruvbox dark', bg: '#282828', line: '#ebdbb2', card: '#3c3836', accent: '#fabd2f', light: false },
]
type SchemeTile = (typeof SCHEMES)[number] & { imported?: ImportedScheme }
/** Imported schemes as tiles next to the 13 built-ins; tokens derived from colours. */
const importedTiles = (): SchemeTile[] => sanitizeImportedSchemes(settings.importedColorSchemes).map((s) => ({
  id: `imported:${s.name}`, label: s.name,
  bg: s.colors.bg ?? s.colors.main ?? '#101010', line: s.colors.line ?? s.colors.text ?? '#f5f5f5',
  card: s.colors.card ?? '#262626', accent: s.colors.accent ?? s.colors.button ?? '#f5f5f5',
  light: s.light, imported: s,
}))
const schemeById = (id: string): SchemeTile => [...SCHEMES, ...importedTiles()].find((s) => s.id === id) ?? SCHEMES[0]

function inkFor(hex: string): string {
  const l = luminance(hex)
  return (1.05 / (l + 0.05)) >= ((l + 0.05) / (luminance('#17171c') + 0.05)) ? '#ffffff' : '#17171c'
}
function luminance(hex: string): number {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim())
  if (!m) return 0.5
  const n = parseInt(m[1], 16)
  const f = (v: number) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4 }
  return 0.2126 * f((n >> 16) & 255) + 0.7152 * f((n >> 8) & 255) + 0.0722 * f(n & 255)
}

let nativeCaption = ''

function syncWindowCaption(root: HTMLElement, light: boolean) {
  if (backendMode !== 'tauri') return
  const forced = matchMedia('(forced-colors: active)').matches
  const colors = getComputedStyle(root)
  const background = settings.oledBlack && !light ? '#000000' : colors.getPropertyValue('--bg').trim()
  const foreground = colors.getPropertyValue('--text').trim()
  const signature = forced ? 'system' : `${light}:${background}:${foreground}`
  if (signature === nativeCaption) return
  nativeCaption = signature
  void api.setWindowCaption(forced ? null : !light, background, foreground).catch(() => {
    if (nativeCaption === signature) nativeCaption = ''
  })
}

function applySettings() {
  const root = document.documentElement
  const mode = settings.themeMode === 'system'
    ? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark')
    : settings.themeMode
  // "Match Windows" must track the OS live: derive the k4 scheme from the
  // resolved mode here instead of trusting the scheme chosen at click time.
  const effScheme = settings.scheme.startsWith('k4-')
    ? (mode === 'light' ? 'k4-light' : 'k4-dark') : settings.scheme
  const scheme = schemeById(effScheme)
  root.dataset.scheme = scheme.id
  const light = scheme.id.startsWith('k4-') ? mode === 'light' : scheme.light
  root.dataset.theme = light ? 'light' : 'dark'
  root.dataset.glass = settings.glass ? 'on' : 'off'
  root.dataset.sheen = settings.sheen && settings.glassStrength > 0 ? 'on' : 'off'
  root.style.setProperty('--shine', String(settings.glassStrength / 100))
  root.style.setProperty('--panel-a', `${settings.panelOpacity}%`)
  root.style.setProperty('--panel-tint', settings.tintPanels ? '9%' : '0%')
  root.dataset.oled = settings.oledBlack ? 'on' : 'off'
  root.dataset.artistGlow = settings.artistGlow ? 'on' : 'off'
  root.dataset.kinetic = settings.kineticLyrics ? 'on' : 'off'
  root.dataset.nav = settings.navPosition === 'Bottom' ? 'bottom' : 'side'
  root.dataset.sideLib = settings.sidebarPlaylists ? 'on' : 'off'
  root.dataset.motion = settings.reduceMotion ? 'reduced' : settings.motionIntensity === 'subtle' ? 'subtle' : ''
  root.dataset.microMotion = settings.microAnimations ? 'on' : 'off'
  root.dataset.blur = settings.blurLevel === 1 ? '1' : '2'
  // Two blur levels only (cheap GPU): subtle 12px / standard 20px.
  root.style.setProperty('--glass-blur', settings.blurLevel === 1 ? '12px' : '20px')
  root.style.setProperty('--rowh', settings.compactRows ? '48px' : '56px')
  root.style.setProperty('--radius', `${settings.cornerRadius}px`)
  root.style.setProperty('--font', settings.uiFont === 'system'
    ? `'Segoe UI Variable', 'Segoe UI', system-ui, -apple-system, sans-serif`
    : `'Poppins', 'Segoe UI', system-ui, sans-serif`)
  root.style.setProperty('--ui-scale', String(settings.uiScale / 100))
  root.style.zoom = settings.uiScale === 100 ? '' : 'var(--ui-scale)'
  // Imported schemes have no stylesheet rule: publish their tokens inline
  // (sanitized #rrggbb only), clearing them for built-in schemes.
  for (const v of ['--bg', '--panel', '--panel2', '--text', '--sub', '--accent', '--accent-ink', '--danger']) root.style.removeProperty(v)
  if (scheme.imported) {
    const c = scheme.imported.colors
    const hex = (v: string | undefined, dflt: string) => (v && /^#[0-9a-f]{6}$/i.test(v) ? v : dflt)
    const accentC = hex(c.accent ?? c.button, '#f5f5f5')
    root.style.setProperty('--bg', hex(c.bg ?? c.main, '#101010'))
    root.style.setProperty('--panel', hex(c.sidebar ?? c.main, '#161616'))
    root.style.setProperty('--panel2', hex(c.card, '#262626'))
    root.style.setProperty('--text', hex(c.text ?? c.line, '#f5f5f5'))
    root.style.setProperty('--sub', hex(c.subtext, '#9a9a9a'))
    root.style.setProperty('--accent', accentC)
    root.style.setProperty('--accent-ink', inkFor(accentC))
    root.style.setProperty('--danger', hex(c['notification-error'], '#ff6b7a'))
  }
  // UI-AUDIT-2 C4: accent reaches the CSS custom property verbatim — only a real
  // #rgb/#rrggbb hex may pass (imported/tampered files could inject any value).
  const accent = /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(settings.accent) ? settings.accent : ''
  if (accent) {
    root.style.setProperty('--accent', accent)
    root.style.setProperty('--accent-ink', inkFor(accent))
  } else if (!scheme.imported) {
    root.style.removeProperty('--accent'); root.style.removeProperty('--accent-ink')
  }
  if (player?.track) root.style.setProperty('--tint', String(player.track.hue))
  syncWindowCaption(root, light)
  paintBackdrop()
  root.dataset.mono = String(isGrey(getComputedStyle(root).getPropertyValue('--accent').trim()))
}

const visualSettings = new Set<keyof Settings>([
  'themeMode', 'scheme', 'accent', 'glass', 'sheen', 'glassStrength', 'panelOpacity', 'tintPanels',
  'oledBlack', 'artistGlow', 'kineticLyrics', 'navPosition', 'sidebarPlaylists', 'reduceMotion',
  'motionIntensity', 'microAnimations', 'blurLevel', 'compactRows', 'cornerRadius', 'uiFont', 'uiScale',
  'importedColorSchemes', 'backgroundStyle', 'backgroundImage', 'backdropBlur', 'backdropDim', 'syncAccentWithArtwork',
])

/** Black, white and greys: the accent of the minimal theme, whose buttons are graphite (Theme.kt isMonochrome). */
function isGrey(hex: string): boolean {
  const m = /^#(..)(..)(..)$/.exec(hex.length === 4 ? hex.replace(/[^#]/g, '$&$&') : hex)
  if (!m) return false
  const v = m.slice(1).map((h) => parseInt(h, 16))
  return Math.max(...v) - Math.min(...v) < 20
}
/** What sits behind the panels: glow (CSS), the blurred cover, plain black, the accent or a picture. */
const sceneImages: Record<string, string> = {
  Alpine: '/scenery_mountain.jpg', Aurora: '/scenery_aurora.jpg',
  BlueHour: '/scenery-blue-hour.webp', Studio: '/scenery-studio.webp',
}
function paintBackdrop() {
  const root = document.documentElement
  const style = settings.backgroundStyle
  const art = player?.track?.artwork
  const scene = sceneImages[style] ?? ''
  const url = scene || (style === 'BlurredArtwork' && art ? sizedArtwork(art, 400) : style === 'Image' && settings.backgroundImage ? fileUrl(settings.backgroundImage) : undefined)
  root.dataset.backdrop = scene || style === 'Image' || style === 'BlurredArtwork' ? (url ? 'image' : 'GlowAura') : style
  const el = $('#backdrop')
  if (!el) return
  const want = url ? `url("${url.replace(/["\\\n]/g, encodeURIComponent)}")` : ''
  if (el.style.backgroundImage !== want) el.style.backgroundImage = want
  el.style.filter = style === 'BlurredArtwork' && settings.backdropBlur ? `blur(${settings.backdropBlur}px)` : ''
  root.style.setProperty('--dim', `${settings.backdropDim}%`)
  // Accent from the cover: sampled once per song by paintArtAccent.
  const sample = art ? artAccentCache.get(art) : undefined
  root.style.setProperty('--ambient', style !== 'Accent' && style !== 'PureBlack' && sample ? sample : 'var(--accent)')
  if (settings.syncAccentWithArtwork && sample) {
    const accent = readable(sample, root.dataset.theme === 'light')
    root.style.setProperty('--accent', accent)
    root.style.setProperty('--accent-ink', inkFor(accent))
  }
}
/** Lightens (or darkens on light themes) a cover colour until it stands out from the page. */
function readable(hex: string, light: boolean): string {
  let [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))
  const toHex = () => `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`
  for (let i = 0; i < 12; i++) {
    const l = luminance(toHex())
    if (light ? l <= 0.18 : l >= 0.3) break
    const to = light ? 0 : 255
    ;[r, g, b] = [r, g, b].map((v) => v + (to - v) * 0.15)
  }
  return toHex()
}

/* Artwork accent: dominant colour from a 16x16 canvas, cached per URL.
   ponytail: sampled once per track on a tiny canvas; upgrade to a worker only if profiling shows main-thread cost. */
const artAccentCache = new Map<string, string>()
/** Audit S4: bounded cache — drop the oldest URL past the cap. */
const ART_ACCENT_CAP = 2000
function cacheArtAccent(url: string, hex: string) {
  if (!artAccentCache.has(url) && artAccentCache.size >= ART_ACCENT_CAP) {
    const oldest = artAccentCache.keys().next().value
    if (oldest !== undefined) artAccentCache.delete(oldest)
  }
  artAccentCache.set(url, hex)
}
function paintArtAccent(t: Track) {
  const root = document.documentElement
  const fallback = `hsl(${t.hue} 70% 55%)`
  root.style.setProperty('--art-accent', artAccentCache.get(t.artwork ?? '') ?? fallback)
  if (!t.artwork || artAccentCache.has(t.artwork)) return
  const url = t.artwork
  void coverColor(url).then((hex) => {
    if (!hex) return
    cacheArtAccent(url, hex)
    if (player?.track?.artwork === url) { root.style.setProperty('--art-accent', hex); applySettings() }
  })
}

let settingsWrites: Promise<unknown> = Promise.resolve()
let savedSettings: Settings = DEFAULT_SETTINGS
const pendingSettingWrites = new Map<keyof Settings, Partial<Settings>>()
function saveSettings(patch: Partial<Settings>) {
  const keys = Object.keys(patch) as (keyof Settings)[]
  const paint = keys.some((key) => visualSettings.has(key))
  keys.forEach((key) => pendingSettingWrites.set(key, patch))
  settings = { ...settings, ...patch }
  if (paint) applySettings()
  const write = settingsWrites.then(async () => {
    try {
      await api.saveSettings(patch)
      savedSettings = { ...savedSettings, ...patch }
      return true
    } catch (e) {
      const rollback = Object.fromEntries(keys.filter((key) => pendingSettingWrites.get(key) === patch)
        .map((key) => [key, savedSettings[key]]))
      settings = { ...settings, ...rollback }
      if (paint) applySettings()
      toast(`Settings not saved: ${errMsg(e)}`)
      if (!$('dialog[open]')) void render()
      return false
    } finally {
      keys.forEach((key) => { if (pendingSettingWrites.get(key) === patch) pendingSettingWrites.delete(key) })
    }
  })
  settingsWrites = write
  return write
}

async function importColorIni(text: string) {
  try {
    const incoming = await api.importSchemes(text)
    if (!incoming.length) throw new Error('No colours were found in that file. Choose a Spicetify color.ini.')
    let merged = sanitizeImportedSchemes(settings.importedColorSchemes)
    for (const s of incoming) {
      const at = merged.findIndex((x) => x.name === s.name)
      if (at >= 0) merged[at] = s
      else if (merged.length < 8) merged.push(s)
    }
    // The backend persists the merged-by-name list; prefer it when present.
    const fresh = await api.getSettings().catch(() => null)
    const persisted = fresh ? sanitizeImportedSchemes(fresh.importedColorSchemes) : []
    if (persisted.length) merged = persisted
    const first = incoming[0]
    await saveSettings({ importedColorSchemes: merged, scheme: `imported:${first.name}` })
    toast(`Imported colour scheme “${first.name}”`)
    void render()
  } catch (e) { toast(`Import failed: ${errMsg(e)}`) }
}

async function loadStartup() {
  if (startupLoaded || startupLoading) return
  startupLoading = true
  try {
    startupEnabled = await api.getStartup()
    startupError = ''
  } catch (e) {
    startupEnabled = false
    startupError = `Could not read the startup entry: ${errMsg(e)}`
    toast(`Start with Windows status unavailable: ${errMsg(e)}`)
  } finally {
    startupLoaded = true
    startupLoading = false
  }
  paintStartup()
}

function startupHint() {
  if (startupError) return startupError
  return startupEnabled ? 'K4 Audio launches when you sign in to Windows.' : 'Launch K4 Audio when you sign in to Windows.'
}

function paintStartup() {
  const button = $('[data-action="startup-toggle"]') as HTMLButtonElement | null
  if (button) {
    button.setAttribute('aria-checked', String(startupEnabled === true))
    button.disabled = !startupLoaded
  }
  const hint = $('#startupHint')
  if (hint) hint.textContent = startupHint()
}

async function setStartup(enabled: boolean) {
  await api.setStartup(enabled)
  startupEnabled = enabled
  startupError = ''
  startupLoaded = true
  paintStartup()
}

/* --------------------------------------------------------------- covers/rows */
const loadedCovers = new Map<string, string | null>()
type CoverTrack = { id?: string; title: string; hue: number; artwork?: string }
const coverLetter = (title: string) => esc((title.trim()[0] ?? '♪').toUpperCase())
const coverImage = (src: string, fallback?: string) => `<img src="${esc(src)}" ${fallback && fallback !== src ? `data-cover-fallback="${esc(fallback)}"` : ''} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer">`
function coverSource(t: CoverTrack, px = 120) {
  const fallback = youtubeCover(t.id)
  const spotify = spotifyCoverId(t.id)
  const artwork = t.artwork ?? (spotify ? loadedCovers.get(spotify) : null) ?? fallback
  return { spotify: !artwork && spotify ? spotify : '', img: artwork ? coverImage(sizedArtwork(artwork, px), fallback) : '' }
}
/** Rows get small pictures, cards medium, headers and the full player the large one. */
const coverPx = (cls: string) => /f-art|pl-cover|fp-cover/.test(cls) ? 544 : /card-cover/.test(cls) ? 400 : 120
function coverHTML(t: CoverTrack, cls = '', overlay = false) {
  const { spotify, img } = coverSource(t, coverPx(cls))
  return `<div class="cover ${cls}" ${spotify ? `data-cover-id="${spotify}"` : ''} style="--h:${t.hue}" aria-hidden="true">${img}<span>${coverLetter(t.title)}</span>${overlay ? `<span class="cov-play">${icon('playT', 18)}</span>` : ''}</div>`
}
function discArtwork(t: Track) {
  const { spotify, img } = coverSource(t)
  return `<span class="disc-art" ${spotify ? `data-cover-id="${spotify}"` : ''} style="--h:${t.hue}">${img}<span>${coverLetter(t.title)}</span></span>`
}

function dlCellHTML(t: Track): string {
  if (t.id.startsWith('local:')) return ''
  const active = downloadMap.get(t.id)
  if (active) {
    const frac = active.fraction != null ? Math.max(0, Math.min(1, active.fraction)) : null
    const pct = frac != null ? `${Math.round(frac * 100)}%` : '…'
    return `<span class="dl-state" data-dl-for="${esc(t.id)}" role="status" aria-label="Downloading ${esc(active.title)}${frac != null ? `, ${Math.round(frac * 100)} percent` : ''}">${pct}</span>`
  }
  if (t.downloaded) return `<button class="icon-btn" disabled aria-label="Downloaded" title="Downloaded">${icon('check', 17)}</button>`
  const failed = downloadFailed.get(t.id)
  return `<button class="icon-btn${failed ? ' dl-failed' : ''}" data-action="download" data-id="${esc(t.id)}" aria-label="Download ${esc(t.title)}" title="${failed ? `Download failed: ${esc(failed.message)} — retry` : 'Download for offline'}">${icon('download', 17)}</button>`
}

function paintDownloadCell(id: string) {
  const t = findTrackById(id)
  const title = t?.title ?? downloadMap.get(id)?.title ?? downloadFailed.get(id)?.title ?? ''
  const cellFor = (tid: string) => (downloadMap.has(tid) || downloadFailed.has(tid) || findTrackById(tid)?.downloaded
    ? dlCellHTML(findTrackById(tid) ?? { id: tid, title, artist: '', duration: 0, hue: 265 })
    : null)
  $$('[data-dl-for]').forEach((e) => {
    if (e.dataset.dlFor !== id) return
    const active = downloadMap.get(id)
    if (active && e.classList.contains('dl-state')) {
      // Still downloading: update the existing % node in place (no DOM churn / SR spam).
      const frac = active.fraction != null ? Math.max(0, Math.min(1, active.fraction)) : null
      e.textContent = frac != null ? `${Math.round(frac * 100)}%` : '…'
      e.setAttribute('aria-label', `Downloading ${active.title}${frac != null ? `, ${Math.round(frac * 100)} percent` : ''}`)
    } else { const h = cellFor(id); if (h) e.outerHTML = h }
  })
  if (t) $$(`[data-action="download"][data-id="${CSS.escape(id)}"]`).forEach((b) => { const h = cellFor(id); if (h) b.outerHTML = h })
}

function rowHTML(t: Track, idx: number, ctx: string, posLabel?: string, plCtx?: { id: string; index: number }) {
  const now = player?.track?.id === t.id
  const dots = plCtx
    ? `data-pl-row="${esc(plCtx.id)}" data-pl-idx="${plCtx.index}"`
    : ''
  return `<div class="trow ${now ? 'now' : ''}" style="--i:${Math.min(idx, 11)}" ${plCtx ? `data-drop="${esc(plCtx.id)}:${plCtx.index}"` : ''}>
    ${plCtx ? `<span class="row-handle" tabindex="0" role="button" aria-label="Move this song with the arrow keys" data-drag="${esc(plCtx.id)}:${plCtx.index}" title="Drag to move">${icon('handle', 16)}</span>` : ''}
    <button class="row-play" data-action="play-track" data-id="${esc(t.id)}" data-ctx="${esc(ctx)}" aria-label="Play ${esc(t.title)} by ${esc(t.artist)}">
    <span class="idx">${now && player?.playing ? '<span class="eq" aria-hidden="true"><i></i><i></i><i></i></span>' : esc(posLabel ?? String(idx + 1))}</span>
    ${coverHTML(t, '', true)}
    <span class="meta"><span class="t-title">${esc(t.title)}${t.explicit ? ' <span class="badge-e" title="Explicit">E</span>' : ''}</span><br><span class="t-artist">${esc(t.artist)}${t.album && t.album !== t.title ? ` • ${esc(t.album)}` : ''}</span></span>
    </button>
    <span class="row-actions">
      ${dlCellHTML(t)}
      <button class="icon-btn like-btn ${t.liked ? 'liked' : ''}" data-action="like" data-id="${esc(t.id)}" aria-pressed="${!!t.liked}" aria-label="${t.liked ? 'Remove from Favorites' : 'Add to Favorites'}" title="Favorite">${icon('heart', 17)}</button>
      <button class="icon-btn" data-action="row-menu" data-id="${esc(t.id)}" ${dots} aria-haspopup="menu" aria-label="More actions for ${esc(t.title)}" title="More actions">${icon('dots', 17)}</button>
    </span>
    <span class="t-dur">${t.duration ? fmt(t.duration) : ''}</span>
  </div>`
}

function playlistCardHTML(p: Playlist) {
  return `<button class="media-card glass" data-action="open-playlist" data-id="${esc(p.id)}" aria-label="Open playlist ${esc(p.title)}">
    ${coverHTML(p)}
    <h4>${esc(p.title)}</h4><p>${esc(p.description ?? `${p.tracks.length} songs`)}</p>
  </button>`
}

function virtualListHTML(id: string, height?: string) {
  return `<div class="vlist" id="${id}" role="list" aria-label="Songs" tabindex="-1" ${height ? `style="height:${height}"` : ''}><div class="vlist-spacer"><div class="vlist-window"></div></div></div>`
}

/** Windowing: only ~visible rows exist in the DOM, however long the list is. */
function mountVirtual(el: HTMLElement, items: Track[], ctx: string, playlistId = '') {
  const rowH = settings.compactRows ? 48 : 56
  const spacer = el.firstElementChild as HTMLElement
  const win = spacer.firstElementChild as HTMLElement
  spacer.style.height = `${items.length * rowH}px`
  let raf = 0
  let first = -1, last = -1
  const render = (force = false) => {
    raf = 0
    if (!el.isConnected) return
    const start = Math.max(0, Math.floor(el.scrollTop / rowH) - 5)
    const end = Math.min(items.length, start + Math.ceil(el.clientHeight / rowH) + 12)
    if (!force && start === first && end === last) return
    first = start
    last = end
    // Preserve keyboard focus across window re-renders (scroll destroys rows).
    const ae = document.activeElement as HTMLElement | null
    const focusSig = ae && win.contains(ae) && ae.dataset.action ? `${ae.dataset.action}|${ae.dataset.id ?? ''}` : ''
    const slice = items.slice(start, end)
    win.style.transform = `translateY(${start * rowH}px)`
    win.innerHTML = slice.map((t, i) => rowHTML(t, start + i, ctx, undefined, playlistId ? { id: playlistId, index: start + i } : undefined)).join('')
    if (focusSig) {
      const [act, fid] = focusSig.split('|')
      const target = win.querySelector<HTMLElement>(`[data-action="${CSS.escape(act)}"][data-id="${CSS.escape(fid)}"]`)
      // Focused row scrolled out of the window: park focus on the list itself
      // instead of dropping it to <body> when the row is destroyed.
      ;(target ?? el).focus({ preventScroll: true })
    }
  }
  const schedule = () => { if (!raf) raf = requestAnimationFrame(() => render()) }
  const resize = new ResizeObserver(schedule)
  resize.observe(el)
  el.addEventListener('scroll', schedule, { passive: true })
  render()
  virtualCleanups.push(() => { resize.disconnect(); cancelAnimationFrame(raf); el.removeEventListener('scroll', schedule) })
  return () => { cancelAnimationFrame(raf); render(true) }
}

/* --------------------------------------------------------------- shell */
function navActive(name: string) { return route.name === name ? ' active' : '' }
function isFillScreen() {
  return (route.name === 'library' && libraryTab === 'songs') || route.name === 'queue'
}

function playerBarHTML() {
  const t = player?.track
  const dur = player?.duration || t?.duration || 0
  const pos = player?.position || 0
  const fill = dur ? Math.round((pos / dur) * 100) : 0
  const vol = player?.volume ?? 0.8
  const dis = t ? '' : 'disabled'
  const pct = dur ? Math.min(100, (pos / dur) * 100) : 0
  // 60dp disc cover: progress ring + 46dp art + spindle hole (NowPlayingBar.kt).
  const disc = t
    ? `<button class="disc" style="--pct:${pct.toFixed(1)}" data-action="open-now" aria-label="Open Now Playing" title="Now Playing">
        ${discArtwork(t)}
      </button>`
    : `<span class="disc" style="--pct:0" aria-hidden="true"><span class="disc-art" style="--h:265">${icon('music', 20)}</span></span>`
  return `
  <div class="pb-left">
    ${disc}
    <span class="pb-meta">
      <button class="t" data-pb="title" data-action="pb-album">${t ? esc(t.title) : 'Nothing playing'}</button><br>
      <button class="a" data-pb="artist" data-action="pb-artist">${t ? esc(t.artist) : 'Pick a song to start listening'}</button>
    </span>
    ${t ? `<button class="icon-btn like-btn ${t.liked ? 'liked' : ''}" data-action="like" data-id="${esc(t.id)}" aria-pressed="${!!t.liked}" aria-label="Toggle Favorite for current track" title="Favorite (L)">${icon('heart', 18)}</button>
    <button class="icon-btn" data-action="pb-menu" aria-haspopup="menu" aria-label="More actions for current song" title="More">${icon('dots', 18)}</button>` : ''}
    <button class="sleep-chip" data-action="sleep-timer" data-value="0" title="Cancel the sleep timer" data-sleep-chip ${sleepAt ? '' : 'hidden'}>${sleepAt ? `Sleep ${new Date(sleepAt).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}` : ''}</button>
  </div>
  <div class="pb-center">
    <div class="pb-controls" role="group" aria-label="Playback controls">
      <button class="icon-btn ${player?.shuffle ? 'active' : ''}" data-action="shuffle" aria-pressed="${!!player?.shuffle}" aria-label="Shuffle" title="Shuffle (S)" ${dis}>${icon('shuffle', 20)}</button>
      <button class="icon-btn" data-action="prev" aria-label="Previous track" title="Previous (Ctrl+←)" ${dis}>${icon('prev', 22)}</button>
      <button class="pb-play" data-action="toggle-play" aria-label="${player?.playing ? 'Pause' : 'Play'}" title="Play/Pause (Space)" ${dis}>${icon(player?.playing ? 'pause' : 'playT', 20)}</button>
      <button class="icon-btn" data-action="next" aria-label="Next track" title="Next (Ctrl+→)" ${dis}>${icon('next', 22)}</button>
      <button class="icon-btn ${player?.repeat && player.repeat !== 'off' ? 'active' : ''}" data-action="repeat" aria-label="Repeat: ${player?.repeat ?? 'off'}" title="Repeat options (R)" aria-haspopup="dialog" ${dis}>${icon(player?.repeat === 'one' ? 'repeat1' : player?.repeat === 'all' ? 'repeatAll' : 'repeat', 20)}</button>
    </div>
    <div class="pb-progress">
      <span data-pb="pos">${fmt(pos)}</span>
      <input class="seek-input" type="range" min="0" max="${Math.max(1, Math.round(dur))}" step="1" value="${Math.round(pos)}" style="--fill:${fill}%" data-seek aria-label="Seek" ${dis}>
      <span data-pb="dur">${fmt(dur)}</span>
    </div>
  </div>
  <div class="pb-right">
    <button class="icon-btn hide-sm ${lyricsPanelOn ? 'active' : ''}" data-action="lyrics-panel" aria-pressed="${lyricsPanelOn}" aria-label="Lyrics" title="Lyrics" >${icon('lyrics', 20)}</button>
    <button class="icon-btn hide-sm ${queuePanelOn ? 'active' : ''}" data-action="queue-panel" aria-pressed="${queuePanelOn}" aria-label="Toggle queue panel" title="Queue (Q)">${icon('list', 20)}</button>
    <button class="icon-btn hide-sm" data-action="device-menu" aria-haspopup="menu" aria-label="Audio output device" title="Audio output" ${dis}>${icon('device', 19)}</button>
    <span class="vol-wrap">
      <button class="icon-btn" data-action="mute" aria-label="${player?.muted ? 'Unmute' : 'Mute'}" title="Mute (M)" ${dis}>${icon('vol', 20)}</button>
      <input class="vol-input" type="range" min="0" max="100" step="1" value="${Math.round(vol * 100)}" style="--fill:${vol * 100}%" data-volume aria-label="Volume" ${dis}>
    </span>
    <button class="icon-btn" data-action="open-now" aria-label="Open player" title="Open player (F)" ${dis}>${icon('expand', 18)}</button>
  </div>`
}

const NAV: Array<[string, string, string]> = [['Home', '#/home', 'home'], ['Discover', '#/discover', 'discover'], ['Search', '#/search', 'search'], ['Library', '#/library', 'library']]
/** Icons only: chosen, or because the window is too narrow for the page beside the sidebar (Shell.kt). */
const isCollapsed = () => {
  const width = innerWidth / (settings.uiScale / 100)
  return sideCollapsed || width < 1100 || ((queuePanelOn || lyricsPanelOn) && width < 1440)
}
const paintCollapsed = () => $('.shell')?.classList.toggle('side-collapsed', isCollapsed())
window.addEventListener('resize', paintCollapsed)

function shellHTML(mainInner: string) {
  const q = route.name === 'search' ? (route.query.get('q') ?? '') : ''
  const navBtn = (hash: string, ic: string, label: string, active: string) =>
    `<button class="nav-item${active}" data-action="nav" data-hash="${hash}" ${active ? 'aria-current="page"' : ''}>${icon(ic, 24)}<span>${label}</span></button>`
  const sideRow = (hash: string, ic: string, label: string, active: string, sub = '', art?: { title: string; hue: number; artwork?: string }) =>
    `<button class="side-row${active}" data-action="nav" data-hash="${hash}">
      ${art ? coverHTML(art, 's-cover') : `<span class="s-ic">${icon(ic, 20)}</span>`}
      <span class="s-txt"><span class="s-name">${esc(label)}</span>${sub ? `<span class="s-sub">${esc(sub)}</span>` : ''}</span>
    </button>`
  const hiddenNav = settings.hiddenNav.split(',').map((k) => k.trim())
  const inLibrary = ['library', 'favorites', 'downloads', 'history', 'playlist', 'playlists', 'top', 'local'].includes(route.name)
  const navButtons = NAV.filter(([key]) => key === 'Home' || !hiddenNav.includes(key))
    .map(([key, hash, ic]) => navBtn(hash, ic, key, key === 'Library' ? (inLibrary ? ' active' : '') : navActive(key.toLowerCase()))).join('')
  const sidebarActive = (hash: string) => (location.hash === hash ? ' active' : '')
  // Built-ins have their own rows above; the list below is user playlists only.
  const playlists = (playlistsData ?? []).filter((p) => (p as { kind?: string }).kind !== 'built-in' && !['favorites', 'downloads', 'history'].includes(p.id))
  return `<div class="shell${isCollapsed() ? ' side-collapsed' : ''}" style="--side-w:${sideWidth}px">
    <div class="side-col">
      <aside class="sidebar side-nav glass" aria-label="Sidebar">
        <div class="brand">
          <img src="/k4_logo.png" alt="" width="40" height="40" decoding="async">
          <div><h1>K4 Audio</h1><p>Your music. Every screen.</p></div>
        </div>
        <nav class="nav" aria-label="Main">
          ${navButtons}
        </nav>
      </aside>
      <aside class="side-lib glass" aria-label="Your library">
        <div class="side-lib-head">
          <span>Your library</span>
          <button class="icon-btn" data-action="side-collapse" aria-label="Compact sidebar" aria-pressed="${sideCollapsed}" title="Compact sidebar (Ctrl+B)">${icon('library', 22)}</button>
        </div>
        <div class="side-scroll">
        <div class="side-lib-list">
          ${sideRow('#/favorites', 'heart', 'Favorites', sidebarActive('#/favorites'))}
          ${sideRow('#/downloads', 'download', 'Downloads', sidebarActive('#/downloads'))}
          ${sideRow('#/history', 'history', 'History', sidebarActive('#/history'))}
          <button class="side-row side-import" data-action="import-playlist"><span class="s-ic">${icon('link', 19)}</span><span class="s-txt"><span class="s-name">Import playlist</span><span class="s-sub">Spotify, YouTube, file</span></span></button>
        </div>
        <div class="side-lib-list pl-list">
          ${playlists.map((p) => sideRow(`#/playlist/${encodeURIComponent(p.id)}`, 'music', p.title, sidebarActive(`#/playlist/${encodeURIComponent(p.id)}`), `${p.songCount ?? p.tracks.length} songs`, p)).join('')}
        </div></div>
        ${backendMode === 'tauri' ? '' : '<div class="side-foot">Browser preview · demo data</div>'}
      </aside>
      <div class="side-resize" data-action="side-resize" role="separator" aria-orientation="vertical" aria-label="Resize sidebar" tabindex="0"></div>
    </div>
    <header class="topbar">
      <button class="icon-btn glass" data-action="back" aria-label="Back">${icon('chevL', 18)}</button>
      <button class="icon-btn glass hide-sm" data-action="forward" aria-label="Forward">${icon('chevR', 18)}</button>
      <div class="top-mid">
      <button class="icon-btn home-btn glass${navActive('home')}" data-action="nav" data-hash="#/home" aria-label="Home" title="Home">${icon('home', 22)}</button>
      <form class="search-pill glass" id="topSearchForm" role="search">
        ${icon('search', 18)}
        <input id="topSearch" type="search" value="${esc(q)}" placeholder="Search songs, albums, artists and playlists" aria-label="Search" autocomplete="off" spellcheck="false" role="combobox" aria-expanded="false" aria-controls="sugListTop">
        <button type="button" class="kbd-btn" data-action="palette" aria-label="Open the command list"><kbd>Ctrl K</kbd></button>
      </form>
      <div id="sugListTop"></div>
      </div>
      <button class="icon-btn glass hide-sm" data-action="fullscreen" aria-label="Full screen (F11)" title="Full screen (F11)" style="margin-left:auto">${icon('expand', 18)}</button>
      <button class="icon-btn glass" data-action="nav" data-hash="#/settings/appearance" aria-label="Settings (Ctrl+,)" title="Settings">${icon('gear', 18)}</button>
    </header>
    <main class="main glass${queuePanelOn || lyricsPanelOn ? ' has-qpanel' : ''}" id="main" tabindex="-1">
      <div class="screen" id="screen" ${isFillScreen() ? 'data-fill="true" style="display:flex;flex-direction:column;overflow:hidden"' : ''}>
        ${mainInner}
      </div>
      <div id="sidePanels">${lyricsPanelOn ? lyricsPanelHTML() : ''}${queuePanelOn ? queuePanelHTML() : ''}</div>
    </main>
    <nav class="bottom-nav glass" aria-label="Main, below the page">${settings.navPosition === 'Bottom' ? navButtons : ''}</nav>
    <section class="playerbar glass" aria-label="Now playing bar">${playerBarHTML()}</section>
  </div>
  <div id="fpHost">${fullPlayerHTML(`${route.name}/${route.param ?? ''}` !== paintedPath)}</div>
  <div id="rowMenu" class="row-menu glass" role="menu" aria-label="Song actions" hidden></div>
  <div id="deviceMenu" class="row-menu glass" role="menu" aria-label="Audio output devices" hidden></div>
  <dialog id="dlgRepeat" aria-labelledby="repeatTitle">
    <h3 id="repeatTitle">Repeat</h3>
    <div class="repeat-options" role="group" aria-label="Repeat mode">
      ${([['off', 'Off'], ['all', 'Repeat queue'], ['one', 'Repeat current song']] as const).map(([mode, label]) =>
        `<button class="btn" data-action="set-repeat" data-mode="${mode}" aria-pressed="false">${label}</button>`).join('')}
    </div>
  </dialog>
  <dialog id="dlgShare" aria-labelledby="shareTitle">
    <h3 id="shareTitle">Share song</h3>
    <p id="shareSong"></p>
    <input id="shareText" aria-label="Share text" readonly>
    <div class="dlg-actions">
      <button class="btn" data-action="dialog-close">Close</button>
      <button class="btn" data-action="share-native" hidden>Share…</button>
      <button class="btn primary" data-action="share-copy">Copy</button>
    </div>
  </dialog>
  <dialog id="dlgShortcuts" aria-labelledby="dlgShortcutsTitle">
    <h3 id="dlgShortcutsTitle">Keyboard shortcuts</h3>
    ${shortcutsTable()}
    <div class="dlg-actions"><button class="btn primary" data-action="dialog-close">Close</button></div>
  </dialog>
  <dialog id="dlgPalette" aria-label="Commands">
    <label class="pal-box">${icon('search', 20)}<input id="palInput" type="text" placeholder="Type a command" aria-label="Type a command" autocomplete="off" spellcheck="false" role="combobox" aria-expanded="true" aria-controls="palList"></label>
    <div id="palList" role="listbox" aria-label="Commands"></div>
  </dialog>
  <dialog id="dlgUpdate" aria-labelledby="dlgUpdateTitle">
    <h3 id="dlgUpdateTitle">Update</h3>
    <p id="updateBody" style="white-space:pre-line"></p>
    <progress id="updateBar" max="1" value="0" hidden></progress>
    <p id="updateError" role="status"></p>
    <div class="dlg-actions"><button class="btn" id="updateLater" data-action="update-later">Later</button><button class="btn primary" id="updateGo" data-action="update-install">Update now</button></div>
  </dialog>
  <dialog id="dlgMatch" aria-labelledby="dlgMatchTitle">
    <h3 id="dlgMatchTitle">Choose the right song</h3>
    <p id="matchFor"></p>
    <div id="matchList"></div>
    <div class="dlg-actions"><button class="btn" data-action="dialog-close">Back</button></div>
  </dialog>
  <dialog id="dlgImport" aria-labelledby="dlgImportTitle">
    <h3 id="dlgImportTitle">Import playlists</h3>
    <p>Paste links from Spotify, YouTube or YouTube Music, one per line. You can also paste song names, or choose a file (CSV, M3U, TXT).</p>
    <textarea id="importText" class="select" rows="7" aria-label="Links or song names" spellcheck="false" placeholder="https://open.spotify.com/playlist/…&#10;https://music.youtube.com/playlist?list=…&#10;Arijit Singh - Kesariya"></textarea>
    <div class="import-row"><label class="btn sm" for="importFile">Choose file…</label><input id="importFile" type="file" accept=".csv,.txt,.m3u,.m3u8" multiple class="sr-only">
      <input id="importName" class="select" type="text" maxlength="100" placeholder="Playlist name (optional)" aria-label="Playlist name"></div>
    <label class="import-one"><input id="importOne" type="checkbox"> Put everything into one playlist</label>
    <progress id="importBar" max="100" value="0" hidden></progress>
    <div id="importStatus" role="status"></div>
    <div class="dlg-actions">
      <button class="btn" id="importClose" data-action="dialog-close">Close</button>
      <button class="btn" id="importStop" data-action="import-stop" hidden>Stop</button>
      <button class="btn primary" id="importGo" data-action="import-run">Import</button>
    </div>
  </dialog>
  <dialog id="dlgLyrics" aria-labelledby="dlgLyricsTitle">
    <h3 id="dlgLyricsTitle">Edit lyrics</h3>
    <p>Lines that start with a time like [00:12.50] follow the music. Leave it empty to remove the lyrics.</p>
    <textarea id="lyricsText" class="select" rows="14" aria-label="Lyrics text" spellcheck="false"></textarea>
    <div class="dlg-actions">
      <button class="btn" data-action="dialog-close">Cancel</button>
      <button class="btn primary" data-action="lyrics-save">Save</button>
    </div>
  </dialog>
  <dialog id="dlgReset" aria-labelledby="dlgResetTitle">
    <h3 id="dlgResetTitle">Reset all settings?</h3>
    <p>Appearance, player, effects and library settings return to their defaults. Your music and playlists are not touched.</p>
    <div class="dlg-actions">
      <button class="btn" data-action="dialog-close">Cancel</button>
      <button class="btn danger" data-action="reset-confirm">Reset settings</button>
    </div>
  </dialog>
  <dialog id="dlgRestore" aria-labelledby="dlgRestoreTitle">
    <h3 id="dlgRestoreTitle">Restore library?</h3>
    <p>Replace your library with the backup at <code id="dlgRestorePath"></code>. Saved lyrics are replaced when included. SQLite backups take effect on restart. Your previous library is kept as library.json.bak.</p>
    <div class="dlg-actions">
      <button class="btn" data-action="dialog-close">Cancel</button>
      <button class="btn danger" data-action="lib-import-confirm">Restore library</button>
    </div>
  </dialog>`
}

function shortcutsTable() {
  const rows: Array<[string, string]> = [
    ['Ctrl + K', 'Command list'],
    ['Ctrl + F or /', 'Search'],
    ['Alt + H / D / L', 'Home / Discover / Library'],
    ['Alt + ← / →', 'Back / forward'],
    ['Ctrl + B', 'Compact sidebar'],
    ['F11', 'Full screen'],
    ['Space', 'Play / pause'],
    ['Ctrl + → / ←', 'Next / previous track'],
    ['← / →', 'Seek ∓ 5 seconds'],
    ['↑ / ↓', 'Volume up / down'],
    ['B', 'Cycle A-B loop (mark A / mark B / clear)'],
    ['N', 'Next track'],
    ['+ / −', 'Volume up / down'],
    ['M', 'Mute / unmute'],
    ['S / R', 'Shuffle / choose repeat mode'],
    ['L', 'Favorite current track'],
    ['Q', 'Toggle queue panel'],
    ['F', 'Open / close Now Playing'],
    ['Esc', 'Close dialog or leave Now Playing'],
    ['Ctrl + ,', 'Settings'],
    ['Media keys', 'Play/pause, next, previous (system)'],
  ]
  return `<table class="kbd-table"><tbody>${rows.map(([k, d]) => `<tr><td>${esc(k)}</td><td>${esc(d)}</td></tr>`).join('')}</tbody></table>`
}

/* --------------------------------------------------------------- screens */
/** Empty and loading states show a small shaded picture (public/art, ~3 KB each) instead of a flat glyph. */
const ART: Record<string, string> = { music: 'music', search: 'search', heart: 'heart', download: 'download', history: 'history', list: 'playlist', queue: 'playlist', folder: 'music' }
const bigArt = (ic: string) => `<div class="big-ic art"><img src="/art/${ART[ic] ?? 'music'}.webp" alt="" width="72" height="72" decoding="async"></div>`
const loadingHTML = (label: string) => `<div class="empty" role="status">${bigArt('music')}<h3>${esc(label)}</h3><p>Loading…</p></div>`

/** Artist, album, playlist and mood cards. */
const developer = {
  name: 'Kartik Langwan',
  role: 'Independent developer and creator of K4 Audio',
  bio: 'Builds apps, developer tools, and community software. K4 Audio is his music player for Windows and Android.',
  portfolio: 'https://kartiklangwan.runs-on.dev',
  github: 'https://github.com/kartiklangwan',
  avatar: '/kartik-profile.webp',
}

function developerLinks(place: 'home' | 'about') {
  return `<a id="${place}-developer-portfolio" class="btn sm developer-link" href="${developer.portfolio}" target="_blank" rel="noopener noreferrer">${icon('link', 15)} Portfolio</a>
    <a id="${place}-developer-github" class="btn sm developer-link" href="${developer.github}" target="_blank" rel="noopener noreferrer">GitHub profile</a>`
}

function cardHTML(c: Card | SavedCard): string {
  const hue = [...c.title].reduce((h, ch) => (h * 31 + ch.charCodeAt(0)) % 360, 7)
  const color = 'color' in c ? c.color : null
  const params = 'params' in c ? c.params : null
  const open = `data-action="open-page" data-id="${esc(c.id)}" data-params="${esc(params ?? '')}"`
  if (c.kind === 'mood') return `<button class="mood-tile" ${open} style="--mood:${/^#[0-9a-f]{6}$/i.test(color ?? '') ? color : 'var(--accent)'}">${esc(c.title)}</button>`
  return `<button class="media-card glass${c.kind === 'artist' ? ' round-card' : ''}" ${open} aria-label="Open ${esc(c.title)}">
    ${coverHTML({ title: c.title, hue, artwork: providerArtwork(c.thumbnailUrl) }, 'card-cover')}
    <h4>${esc(c.title)}</h4>${c.subtitle ? `<p>${esc(c.subtitle)}</p>` : ''}
  </button>`
}
function shelfHTML(s: Shelf, ctx: string): string {
  const cards = !s.cards.length ? '' : s.cards[0].kind === 'mood'
    ? `<div class="mood-grid">${s.cards.slice(0, 24).map(cardHTML).join('')}</div>`
    : `<div class="card-grid">${s.cards.slice(0, 24).map(cardHTML).join('')}</div>`
  const tracks = s.tracks.length ? `<div class="glass rows-in" style="padding:8px">${s.tracks.slice(0, 20).map((t, i) => rowHTML(t, i, ctx)).join('')}</div>` : ''
  return `${s.title ? `<h3 class="section-title">${esc(s.title)}</h3>` : ''}${cards}${tracks}`
}

/** Fresh songs when nothing has been played yet: this year's releases, not evergreen lists. */
const YEAR = new Date().getFullYear()
const POPULAR = [`New Hindi songs ${YEAR}`, `Trending Punjabi songs ${YEAR}`, `Latest Bollywood hits ${YEAR}`, `New Hindi movie songs ${YEAR}`, `Trending Haryanvi songs ${YEAR}`, `New English pop hits ${YEAR}`, `Viral Hindi songs ${YEAR}`]
const isVideoId = (id: string) => /^[\w-]{11}$/.test(id)
let homeLoading = false
/** This year's songs for Home's "New for you" row. */
let newHomeSongs: Track[] = []
let homeRecommendationSeed: string | null = null
let homeRecommendationsDirty = false
let historyRevision = 0
async function refreshListeningActivity() {
  const revision = ++historyRevision
  const history = await api.getPlaylist('history').catch(() => null)
  if (revision !== historyRevision || !history) return
  if (homeFeed) {
    homeFeed.recent = history.tracks.slice(0, 16)
    const nextSeed = homeFeed.recent.find((track) => isVideoId(track.id))?.id ?? null
    if (nextSeed !== homeRecommendationSeed) {
      homeRecommendationsDirty = true
      homeFeed.seed = null
      homeFeed.picks = []
      homeFeed.shelves = []
    }
  }
  recentTracks = history.tracks.slice(0, 40)
  if ($('dialog[open]')) return
  if (route.name === 'home' || route.name === 'history' || route.name === 'top') void render()
  const list = $('#fpList')
  if (list && fpTab === 'recent') list.innerHTML = fpRowsHTML()
}
/** Songs related to the last one played, else the day's popular songs (HomeScreen.kt). Fills the open Home screen when ready. */
async function loadHomeFeed() {
  if (homeLoading) return
  homeLoading = true
  homeRecommendationsDirty = false
  try {
    const revision = historyRevision
    const recent = (await api.getPlaylist('history').catch(() => null))?.tracks ?? []
    const currentRecent = () => revision === historyRevision ? recent.slice(0, 16)
      : homeFeed?.recent ?? recentTracks?.slice(0, 16) ?? []
    const seed = currentRecent().find((t) => isVideoId(t.id)) ?? null
    homeRecommendationSeed = seed?.id ?? null
    homeFeed = { seed, picks: homeFeed?.picks ?? [], shelves: homeFeed?.shelves ?? [], recent: currentRecent() }
    const start = new Date(YEAR, 0, 0).getTime()
    const fresh = POPULAR[Math.floor((Date.now() - start) / 86_400_000) % POPULAR.length]
    const [shelves, latest] = await Promise.all([
      seed || backendMode !== 'tauri' ? api.related(seed?.id ?? '').catch(() => [] as Shelf[]) : Promise.resolve([] as Shelf[]),
      api.search(fresh).then((r) => r?.tracks ?? []).catch(() => [] as Track[]),
      exploreData ? null : api.explore().then((data) => { exploreData = data }).catch(() => undefined),
    ])
    const related = shelves.find((s) => s.tracks.length)?.tracks ?? []
    const based = related.length > 0
    newHomeSongs = latest.slice(0, 20)
    let picks = based ? related : latest
    if (homeFeed && !homeRecommendationsDirty) homeFeed = { seed: based ? seed : null, picks: picks.slice(0, 48), shelves: shelves.filter((s) => s.cards.length), recent: currentRecent() }
  } finally { homeLoading = false }
  if (route.name === 'home' && !$('dialog[open]')) void render()
}

/** A row of cards that scrolls sideways; its arrows show on hover (Common.kt Shelf). */
const shelfRow = (cards: string) => `<div class="shelf"><button class="shelf-arrow" data-action="shelf" data-dir="-1" aria-label="Scroll back" tabindex="-1">${icon('chevL', 18)}</button><div class="card-row">${cards}</div><button class="shelf-arrow next" data-action="shelf" data-dir="1" aria-label="Scroll on" tabindex="-1">${icon('chevR', 18)}</button></div>`
/** Same page as the original's HomeScreen.kt: four tiles, recent songs, all the picks, then every related shelf. */
async function screenHome(): Promise<string> {
  homeData ??= await api.getHome().catch(() => null)
  if (!homeFeed || homeRecommendationsDirty) void loadHomeFeed()
  const local = homeData?.quickPicks ?? []
  const h = { picks: homeFeed?.picks.length ? homeFeed.picks : local, recent: homeFeed?.recent ?? [], shelves: homeFeed?.shelves ?? [] }
  const trending = trendingTracks()
  const releases = (exploreData ?? []).filter((x) => x.cards.length && !x.cards.every((c) => c.kind === 'mood'))
  const madeFor = homeFeed?.seed ? `Because you played ${homeFeed.seed.title}` : 'Picked for you'
  const songCard = (t: Track, ctx: string) => `<div class="mini-wrap"><button class="media-card" data-action="play-track" data-id="${esc(t.id)}" data-ctx="${ctx}" aria-label="Play ${esc(t.title)}">${coverHTML(t, 'card-cover', true)}<h4>${esc(t.title)}</h4><p>${esc(t.artist)}</p></button>
    <button class="mini-dots" data-action="row-menu" data-id="${esc(t.id)}" aria-haspopup="menu" aria-label="More actions for ${esc(t.title)}">${icon('dots', 18)}</button></div>`
  // Spotify-style shortcuts: what you played last, one click away.
  const jump = h.recent.slice(0, 8)
  const shortcut = (t: Track) => `<button class="jump-tile" data-action="play-track" data-id="${esc(t.id)}" data-ctx="home-recent" aria-label="Play ${esc(t.title)}">${coverHTML(t)}<span>${esc(t.title)}</span><i class="jump-play" aria-hidden="true">${icon('playT', 16)}</i></button>`
  const tile = (hash: string, ic: string, label: string) => `<button class="quick-card glass" data-action="nav" data-hash="${hash}">${icon(ic, 24)}<span>${label}</span></button>`
  const section = (title: string, sub: string, body: string, more = '') => `<section class="home-shelf"><div class="activity-heading"><div><h3 class="section-title">${esc(title)}</h3>${sub ? `<p class="section-sub">${esc(sub)}</p>` : ''}</div>${more}</div>${body}</section>`
  return `
    <section class="home-welcome" aria-labelledby="home-greeting">
      <h2 class="screen-title" id="home-greeting">${esc(greeting())}</h2>
      ${jump.length ? `<div class="activity-heading"><h3 class="section-title" id="listening-activity">Jump back in</h3><a id="home-history-link" class="btn sm developer-link" href="#/history">View history</a></div><div class="jump-grid">${jump.map(shortcut).join('')}</div>` : `<div class="quick-row">${tile('#/favorites', 'heart', 'Favorites')}${tile('#/history', 'history', 'History')}${tile('#/downloads', 'download', 'Downloads')}${tile('#/playlists', 'playlist', 'Playlists')}</div>`}
    </section>
    ${trending.length ? section('Trending now', 'What India is playing this week', shelfRow(trending.slice(0, 20).map((t) => songCard(t, 'trending')).join('')), '<a class="btn sm" href="#/discover">Show all</a>') : (homeLoading ? shelfSkeletonHTML() : '')}
    ${newHomeSongs.length ? section('New for you', `Fresh releases from ${YEAR}`, shelfRow(newHomeSongs.map((t) => songCard(t, 'home-new')).join(''))) : ''}
    ${releases.slice(0, 2).map((x) => section(x.title, '', shelfRow(x.cards.map(cardHTML).join('')))).join('')}
    ${section('Quick picks', madeFor, `<div class="qp-grid">${h.picks.slice(0, 16).map((t, i) => rowHTML(t, i, 'home-quick')).join('') || (homeLoading ? skeletonRowsHTML(6) : '<p class="section-sub" style="padding:14px">Play a song and your picks will show up here.</p>')}</div>`)}
    ${h.shelves.map((x) => section(x.title, '', shelfRow(x.cards.map(cardHTML).join('')))).join('')}
    ${jump.length ? `<div class="quick-row">${tile('#/favorites', 'heart', 'Favorites')}${tile('#/history', 'history', 'History')}${tile('#/downloads', 'download', 'Downloads')}${tile('#/playlists', 'playlist', 'Playlists')}</div>` : ''}
    <section class="home-developer-strip glass" aria-label="About the developer">
      <img src="${developer.avatar}" alt="" width="42" height="42" decoding="async">
      <div><strong>${developer.name}</strong><p>${developer.role}</p></div>
      <nav class="home-developer-links" aria-label="Developer links">${developerLinks('home')}<a id="home-developer-about" class="btn sm developer-link" href="#/settings/about">About the developer</a></nav>
    </section>`
}

/* --------------------------------------------------------------- discover */
/* Genre tiles: exact titles/subtitles/queries/colours from DiscoverScreen.kt
   (shared with Android's DiscoveryCategories.kt). */
const GENRE_INDIAN = [
  { title: 'Bollywood', art: 'bollywood', sub: 'Hindi hits & favourites', q: 'Bollywood Hindi hit songs', color: '#ECA5A8' },
  { title: 'Punjabi', art: 'punjabi', sub: 'New hits, big energy', q: 'Punjabi hit songs', color: '#A7BFEF' },
  { title: 'South Indian', art: 'south', sub: 'Tamil, Telugu & more', q: 'Tamil Telugu Malayalam hit songs', color: '#A5DCC2' },
  { title: 'Indian indie', art: 'indie', sub: 'Fresh voices to discover', q: 'Indian indie music', color: '#D6B3ED' },
]
const GENRE_GLOBAL = [
  { title: 'Pop', art: 'pop', sub: 'Hits on repeat', q: 'Pop hit songs', color: '#E8BF84' },
  { title: 'Rock', art: 'rock', sub: 'Guitars & anthems', q: 'Rock essentials songs', color: '#9FBDE7' },
  { title: 'Hip-hop', art: 'hiphop', sub: 'Beats, bars & rhythm', q: 'Hip hop hit songs', color: '#D1ACDB' },
  { title: 'Lo-fi & chill', art: 'lofi', sub: 'Slow down, tune in', q: 'Lofi chill songs', color: '#9AD0C9' },
]
const MOODS = [
  ['Workout', '#FF5E62', 'workout'], ['Chill', '#9AD0C9', 'chill'], ['Focus', '#A7BFEF', 'focus'], ['Party', '#D1ACDB', 'party'],
  ['Romance', '#ECA5A8', 'romance'], ['Sleep', '#4472CF', 'sleep'], ['Commute', '#FFB300', 'commute'], ['Energy', '#00E676', 'energy'],
]
const tileArt = (art?: string) => art ? `<img class="tile-art" src="/art/${art}.webp" alt="" width="72" height="72" loading="lazy" decoding="async">` : ''
const genreTileHTML = (g: { title: string; sub: string; q: string; color: string; art?: string }) =>
  `<button class="genre-tile" data-action="search-chip" data-q="${esc(g.q)}" style="background:linear-gradient(180deg, ${g.color}, color-mix(in srgb, ${g.color} 55%, var(--panel)))" aria-label="Search ${esc(g.title)}">
    <b>${esc(g.title)}</b><small>${esc(g.sub)}</small>${tileArt(g.art)}
  </button>`

function skeletonRowsHTML(n: number) {
  return Array.from({ length: n }, () =>
    `<div class="sk-row"><span class="sk" style="width:20px;height:12px"></span><span class="sk sk-art"></span><span><span class="sk sk-a" style="display:block;width:180px"></span><span class="sk sk-b" style="display:block"></span></span><span class="sk" style="width:40px;height:11px"></span></div>`).join('')
}
function shelfSkeletonHTML() {
  return `<div class="sk-shelf">${Array.from({ length: 6 }, () => '<div class="sk-card"><div class="sk sk-art"></div><div class="sk sk-a"></div><div class="sk sk-b"></div></div>').join('')}</div>`
}

async function screenDiscover(): Promise<string> {
  let failed = false
  if (!exploreData) exploreData = await api.explore().catch(() => { failed = true; return null })
  const trending = trendingTracks()
  const featured = trending[0]
  const cards = (exploreData ?? []).filter((s) => s.cards.length)
  return `<h2 class="screen-title">A little different. A lot to love.</h2>
    <p class="lede">Explore new releases, trending tracks and a mood for every moment.</p>
    ${failed ? `<div class="empty" style="padding:26px"><h3>Could not load new music</h3><p>Check your internet connection.</p><button class="btn primary" data-action="retry">Try again</button></div>` : ''}
    ${featured ? `<div class="featured glass">
      ${coverHTML(featured, 'f-art')}
      <div style="flex:1;min-width:220px">
        <span class="f-label">TRENDING</span>
        <h3>${esc(featured.title)}</h3><p class="section-sub">${esc(featured.artist)}</p>
        <button class="btn primary" data-action="play-track" data-id="${esc(featured.id)}" data-ctx="trending">${icon('playT', 16)} Play</button>
      </div>
    </div>
    <h3 class="section-title">Trending</h3><div class="glass rows-in" style="padding:8px">${trending.slice(1, 13).map((t, i) => rowHTML(t, i, 'trending')).join('')}</div>` : ''}
    ${cards.map((s) => shelfHTML(s, 'trending')).join('')}
    <h3 class="section-title">Sounds of India</h3><div class="genre-grid">${GENRE_INDIAN.map(genreTileHTML).join('')}</div>
    <h3 class="section-title">Explore your sound</h3><div class="genre-grid">${GENRE_GLOBAL.map(genreTileHTML).join('')}</div>`
}
const trendingTracks = (): Track[] => [...(exploreData ?? [])].sort((a, b) => Number(/trend/i.test(b.title)) - Number(/trend/i.test(a.title))).find((s) => s.tracks.length)?.tracks ?? []

/* ------------------------------------------- album / artist / playlist / mood page */
async function screenPage(id: string, params: string): Promise<string> {
  const key = `${id}|${params}`
  if (pageData?.key !== key) {
    const [page, saved] = await Promise.all([
      api.page(id, params || null).then((p) => ({ page: p, error: '' })).catch((e) => ({ page: null, error: errMsg(e) })),
      savedCards ?? api.savedCards().catch(() => [] as SavedCard[]),
    ])
    pageData = { key, ...page }
    savedCards = saved
  }
  const p = pageData.page
  if (!p) return `<div class="empty">${bigArt('music')}<h3>This page did not open</h3><p>${esc(pageData.error)}</p><button class="btn primary" data-action="retry">Try again</button></div>`
  const isSaved = (savedCards ?? []).some((c) => c.id === p.id)
  const label = { album: 'Album', artist: 'Artist', playlist: 'Playlist', mood: 'Mood' }[p.kind]
  const hue = p.tracks[0]?.hue ?? 265
  const btn = (action: string, ic: string, text: string, primary = false) => `<button class="btn${primary ? ' primary' : ''}" data-action="${action}">${icon(ic, 16)} ${text}</button>`
  return `<div class="pl-head">
      ${p.kind === 'mood' ? '' : coverHTML({ title: p.title, hue, artwork: providerArtwork(p.thumbnailUrl) }, p.kind === 'artist' ? 'pl-cover round' : 'pl-cover')}
      <div style="min-width:260px;flex:1">
        <p class="section-sub" style="text-transform:uppercase;letter-spacing:1px;font-weight:700">${label}</p>
        <h2>${esc(p.title)}</h2>
        <p class="lede" style="margin:0 0 6px">${esc(p.subtitle ?? '')}</p>
        ${p.tracks.length ? `<p class="section-sub">${p.tracks.length} song${p.tracks.length === 1 ? '' : 's'} · ${fmtLong(p.tracks.reduce((s, t) => s + t.duration, 0))}</p>` : ''}
        <div style="display:flex;gap:10px;margin-top:12px;flex-wrap:wrap">
          ${p.tracks.length ? btn('page-play', 'playT', 'Play', true) + btn('page-shuffle', 'shuffle', 'Shuffle') + btn('page-enqueue', 'queue', 'Enqueue') : ''}
          ${p.shuffle ? btn('page-seed-shuffle', 'shuffle', 'Shuffle', !p.tracks.length) : ''}
          ${p.radio ? btn('page-seed-radio', 'discover', 'Radio') : ''}
          ${p.kind === 'album' ? btn('page-save', isSaved ? 'check' : 'plus', isSaved ? 'Saved' : 'Save to library') : ''}
          ${p.kind === 'artist' ? btn('page-save', isSaved ? 'check' : 'plus', isSaved ? 'Following' : 'Follow') : ''}
          ${p.kind === 'playlist' && p.tracks.length ? btn('page-import', 'plus', 'Add to my playlists') : ''}
        </div>
      </div>
    </div>
    ${p.tracks.length > 100 ? `<div class="glass" style="padding:6px">${virtualListHTML('pageVList', '62vh')}</div>`
      : p.tracks.length ? `<div class="glass rows-in" style="padding:8px">${p.tracks.map((t, i) => rowHTML(t, i, 'page')).join('')}</div>` : ''}
    ${p.shelves.map((s) => shelfHTML(s, 'page')).join('')}
    ${p.description ? `<h3 class="section-title">About</h3><p class="section-sub" style="white-space:pre-line;max-width:760px">${esc(p.description)}</p>` : ''}`
}

function searchResultsHTML() {
  const { q, tab, results, videos, link } = searchState
  const linkBanner = link ? `<div class="link-banner glass" role="status">
      <span class="q-ic" style="width:42px;height:42px;border-radius:12px;display:grid;place-items:center;background:color-mix(in srgb,var(--accent) 20%,transparent);color:var(--accent)">${icon('link', 20)}</span>
      <div><h3>${esc(link.title)}</h3><p>${link.kind === 'spotify' ? 'Spotify' : 'YouTube'} ${esc(link.type)} · ${link.tracks.length} song${link.tracks.length === 1 ? '' : 's'} found</p></div>
      <span class="spacer"></span>
      <button class="btn primary sm" data-action="play-link">Play</button>
      <button class="btn sm" data-action="play-link-shuffle">Shuffle</button>
      <button class="icon-btn" data-action="dismiss-link" aria-label="Dismiss link result">${icon('x', 17)}</button>
    </div>` : ''
  if (!q && !link) {
    const trending = trendingTracks().length ? trendingTracks() : homeData?.trending ?? []
    const hist = searchHistory.slice(0, 12)
    return `${linkBanner}
      ${hist.length ? `<h3 class="section-title" style="margin-top:6px">Recent searches</h3>
      <div class="glass rows-in" style="padding:6px">${hist.map((h) => `<div class="hist-row">
          <button class="hist-pick" data-action="search-chip" data-q="${esc(h)}">${icon('history', 16)}<span>${esc(h)}</span></button>
          <button class="icon-btn" data-action="search-hist-remove" data-q="${esc(h)}" aria-label="Remove ${esc(h)} from history">${icon('x', 14)}</button>
        </div>`).join('')}</div>
      <div class="toolbar" style="margin-top:8px"><span class="spacer"></span><button class="btn sm" data-action="search-hist-clear" ${!searchHistory.length ? 'disabled' : ''}>Clear search history</button></div>` : ''}
      <h3 class="section-title" style="margin-top:6px">Browse all</h3>
      <div class="browse-grid">${[...GENRE_INDIAN, ...GENRE_GLOBAL].map((g) => `<button class="browse-tile" data-action="search-chip" data-q="${esc(`${g.q} ${YEAR}`)}" style="--tile:${g.color}"><b>${esc(g.title)}</b><small>${esc(g.sub)}</small>${tileArt(g.art)}</button>`).join('')}${MOODS.map(([m, c, a]) => `<button class="browse-tile" data-action="search-chip" data-q="${esc(`${m} songs ${YEAR}`)}" style="--tile:${c}"><b>${esc(m)}</b>${tileArt(a)}</button>`).join('')}</div>
      <h3 class="section-title">Trending now</h3>
      <div class="glass rows-in" style="padding:8px">${trending.slice(0, 12).map((t, i) => rowHTML(t, i, trendingTracks().length ? 'trending' : 'home-trending')).join('')}</div>
      <p class="section-sub" style="margin-top:14px">Search for songs, artists, albums and playlists, or paste a YouTube or Spotify link.</p>`
  }
  const error = tabErrors.get(tab) ?? searchState.error
  if (link || parseLink(q)) {
    return error ? `${linkBanner}${searchErrorHTML(error)}`
      : (linkBanner || '<div class="empty" role="status"><h3>Opening link…</h3></div>')
  }
  const kind = searchKinds[tab]
  const mine = tab === 'playlists' ? (playlistsData ?? []).filter((p) => p.title.toLowerCase().includes(q.trim().toLowerCase())) : []
  const items = tab === 'songs' ? results?.tracks : tab === 'videos' ? videos : searchCards[kind]
  const count = items?.length ?? 0
  const more = searchCursors.get(tab)
  if (!count && error) return searchErrorHTML(error)
  if (!items && !mine.length) return '<div class="empty" role="status"><h3>Searching…</h3></div>'
  const cards = mine.length || (kind !== 'song' && kind !== 'video' && count)
  return `
    ${mine.length ? `<h3 class="section-title">Your playlists</h3><div class="card-grid">${mine.map(playlistCardHTML).join('')}</div>` : ''}
    ${count && (tab === 'songs' || tab === 'videos') ? `<div class="plain-list">${virtualListHTML('searchVList', `min(56vh, ${count * (settings.compactRows ? 48 : 56)}px)`)}</div>` : ''}
    ${cards && kind !== 'song' && kind !== 'video' && count ? `<div class="card-grid">${(searchCards[kind] ?? []).map(cardHTML).join('')}</div>` : ''}
    ${!count && !cards && !more ? `<div class="empty">${bigArt('search')}<h3>No ${esc(tab)} for “${esc(q)}”</h3><p>Try a different search.</p></div>` : ''}
    ${error ? searchErrorHTML(error) : more ? `<div class="toolbar search-more"><button class="btn" data-action="search-more" ${pendingTabs.has(tab) ? 'disabled' : ''}>${pendingTabs.has(tab) ? 'Loading…' : 'Load more'}</button></div>` : ''}
  `
}

const searchErrorHTML = (error: string) => `<div class="empty"><h3>Search failed</h3><p>${esc(error)}</p><button class="btn primary" data-action="search-retry">Retry search</button></div>`

function mountSearchVirtual() {
  const el = $('#searchVList')
  const videos = searchState.tab === 'videos'
  const tracks = videos ? searchState.videos : searchState.results?.tracks
  if (el && tracks) mountVirtual(el, tracks, videos ? 'search-videos' : 'search')
}

const searchKinds: Record<string, string> = { songs: 'song', videos: 'video', albums: 'album', artists: 'artist', playlists: 'playlist' }
const searchCursors = new Map<string, string>()
const tabErrors = new Map<string, string>()
const pendingTabs = new Set<string>()
let queryRevision = 0

function selectSearchQuery(q: string) {
  if (searchState.q === q) return
  queryRevision++
  pendingTabs.clear()
  searchCursors.clear()
  tabErrors.clear()
  Object.assign(searchState, { q, results: null, videos: null, error: null, link: null })
  for (const key of Object.keys(searchCards)) searchCards[key] = null
  saveSearchHistory(q)
}

function paintSearchResults() {
  const host = $('#searchResults')
  if (host && route.name === 'search') {
    const scrollTop = $('#searchVList')?.scrollTop ?? 0
    const focusedAction = (document.activeElement as HTMLElement | null)?.dataset.action
    clearVirtual()
    const chips = $('.chip-row[aria-label="Result type"]')
    if (chips) chips.hidden = !searchState.q
    host.innerHTML = searchResultsHTML()
    mountSearchVirtual()
    const list = $('#searchVList')
    if (list && scrollTop) {
      list.scrollTop = scrollTop
      list.dispatchEvent(new Event('scroll'))
    }
    if (focusedAction === 'search-more' || focusedAction === 'search-retry') {
      ($('[data-action="search-more"], [data-action="search-retry"]', host) ?? list)?.focus({ preventScroll: true })
    }
  }
}

async function loadSearchTab(more = false) {
  const { q, tab } = searchState
  const kind = searchKinds[tab]
  if (!kind || !q.trim() || parseLink(q) || pendingTabs.has(tab) || tabErrors.has(tab)) return
  const cursor = more ? searchCursors.get(tab) : null
  const existing = kind === 'song' ? searchState.results?.tracks : kind === 'video' ? searchState.videos : searchCards[kind]
  if (more ? !cursor : existing != null) return
  const revision = queryRevision
  pendingTabs.add(tab)
  if (more) {
    const button = $('[data-action="search-more"]') as HTMLButtonElement | null
    if (button) { button.setAttribute('aria-disabled', 'true'); button.textContent = 'Loading…' }
  }
  try {
    const page = await api.searchPage(q, kind, cursor ?? null)
    if (revision !== queryRevision) return
    const tracks = appendSearchItems(kind === 'song' ? searchState.results?.tracks : searchState.videos, page.tracks)
    if (kind === 'song') searchState.results = { tracks, albums: [], playlists: [], artists: [] }
    else if (kind === 'video') searchState.videos = tracks
    else searchCards[kind] = appendSearchItems(searchCards[kind], page.cards)
    const total = kind === 'song' || kind === 'video' ? tracks.length : searchCards[kind]?.length ?? 0
    if (page.next && page.next !== cursor && total < 500) searchCursors.set(tab, page.next)
    else searchCursors.delete(tab)
  } catch (error) {
    if (revision === queryRevision) tabErrors.set(tab, errMsg(error))
  } finally {
    if (revision === queryRevision) {
      pendingTabs.delete(tab)
      if (searchState.tab === tab) paintSearchResults()
    }
  }
}

function appendSearchItems<T extends { id: string }>(existing: T[] | null | undefined, incoming: T[]): T[] {
  const items = new Map((existing ?? []).map((item) => [item.id, item]))
  for (const item of incoming) {
    if (items.size >= 500) break
    if (!items.has(item.id)) items.set(item.id, item)
  }
  return [...items.values()]
}

function sugDropHTML(): string {
  if (!sugOpen || !suggestions.length) return ''
  return `<div class="sug-drop glass" role="listbox" aria-label="Search suggestions">
    ${suggestions.map((s) => `<button class="sug-item" role="option" data-action="sug-pick" data-q="${esc(s)}">${icon('search', 15)}<span>${esc(s)}</span></button>`).join('')}
  </div>`
}

async function screenSearch(): Promise<string> {
  const q = route.query.get('q') ?? searchState.q ?? ''
  selectSearchQuery(q)
  if (!q) {
    await Promise.all([
      homeData ? null : api.getHome().then((data) => { homeData = data }).catch(() => undefined),
      exploreData ? null : api.explore().then((data) => { exploreData = data }).catch(() => undefined),
    ])
  }
  const chips: Array<[string, string]> = [['songs', 'Songs'], ['videos', 'Videos'], ['albums', 'Albums'], ['artists', 'Artists'], ['playlists', 'Playlists']]
  return `
    ${q ? '' : '<h2 class="screen-title">Search</h2><p class="lede">Type above, or paste a YouTube or Spotify link.</p>'}
    <div class="chip-row" role="group" aria-label="Result type" ${q ? '' : 'hidden'}>
      ${chips.map(([id, label]) => `<button class="chip" data-action="search-tab" data-tab="${id}" aria-pressed="${searchState.tab === id}">${label}</button>`).join('')}
    </div>
    <div id="searchResults">${searchResultsHTML()}</div>`
}

/** Links to a playlist, album or artist open their page. */
function pageOfLink(link: NonNullable<ReturnType<typeof parseLink>>): string | null {
  if (link.kind !== 'youtube') return null
  const id = link.type === 'playlist' ? `VL${link.id}` : link.type === 'artist' || link.type === 'page' ? link.id : ''
  return id ? `#/page/${encodeURIComponent(id)}` : null
}

let searchSeq = 0
function saveSearchHistory(q: string) {
  const v = q.trim()
  if (!v || parseLink(v)) return
  searchHistory = [v, ...searchHistory.filter((h) => h.toLowerCase() !== v.toLowerCase())].slice(0, 30)
  try { localStorage.setItem('k4.searchHistory', JSON.stringify(searchHistory)) } catch { /* ignore */ }
}
function dismissSearchSuggestions() {
  window.clearTimeout(sugDebounce)
  sugSeq++
  suggestions = []
  sugOpen = false
  paintSugDrop()
}
async function runSearch(q: string, openPage = true) {
  window.clearTimeout(searchDebounce)
  selectSearchQuery(q)
  const revision = queryRevision
  const seq = ++searchSeq
  const stale = () => seq !== searchSeq || revision !== queryRevision
  searchState.error = null
  topSearchValue = q
  // UI-AUDIT-2 C13 follow-up: submitting the search must also cancel any
  // pending/in-flight suggestion fetch and repaint the drop, or the last
  // painted suggestions stay on screen as a ghost that the sugOpen-gated
  // Escape and outside-click closers can no longer remove.
  dismissSearchSuggestions()
  const link = parseLink(q)
  const page = link && pageOfLink(link)
  // Only an explicit submit opens the page. The mount-triggered re-run (Back
  // button returning to Search) must stay on Search, or Back can never land.
  if (page && openPage) { go(page); return }
  try {
    if (link) {
      const r = await api.resolveLink(q.trim())
      if (stale()) return
      searchState.link = { kind: r.kind, type: r.type, title: r.title, tracks: r.tracks, url: q.trim() }
    } else searchState.link = null
    if (!link) {
      void loadSearchTab()
      return
    }
  } catch (e) {
    if (stale()) return
    searchState.error = errMsg(e)
    toast(`Search failed: ${errMsg(e)}`)
  }
  if (!stale()) paintSearchResults()
}

let sugSeq = 0
let sugDebounce: number | undefined
function fetchSuggestions(value: string) {
  window.clearTimeout(sugDebounce)
  const seq = ++sugSeq
  const v = value.trim()
  if (!v || parseLink(v)) { suggestions = []; sugOpen = false; paintSugDrop(); return }
  sugDebounce = window.setTimeout(async () => {
    try {
      const list = await api.suggestions(v)
      if (seq !== sugSeq || searchState.q !== value && topSearchValue !== value) return
      suggestions = list.slice(0, 8)
      sugOpen = suggestions.length > 0
      paintSugDrop()
    } catch { suggestions = []; sugOpen = false; paintSugDrop() }
  }, 220)
}
function paintSugDrop() {
  const html = sugDropHTML()
  const host = $('#sugListTop')
  if (host) host.innerHTML = html
  const open = sugOpen && !!suggestions.length
  $('#topSearch')?.setAttribute('aria-expanded', String(open))
}

function sortedLibrary(): Track[] {
  const items = [...(libraryData ?? [])]
  if (librarySort === 'title') items.sort((a, b) => a.title.localeCompare(b.title))
  else if (librarySort === 'artist') items.sort((a, b) => a.artist.localeCompare(b.artist) || a.title.localeCompare(b.title))
  else if (librarySort === 'duration') items.sort((a, b) => a.duration - b.duration)
  // 'index' keeps the backend order (dateAdded desc).
  if (libraryDir === 'asc') items.reverse()
  return items
}

async function screenLibrary(): Promise<string> {
  libraryData ??= await api.getLibrary().catch(() => null)
  playlistsData ??= await api.getPlaylists().catch(() => null)
  const all = libraryData ?? []
  const total = all.reduce((s, t) => s + t.duration, 0)
  // Tab order from LibraryScreen.kt: Songs, Playlists, Artists, Albums, Local.
  const tabs: Array<[string, string]> = [['songs', 'Songs'], ['playlists', 'Playlists'], ['artists', 'Artists'], ['albums', 'Albums'], ['local', 'Local']]
  const playRow = (playAction: string, shuffleAction: string, extra = '') => `<div class="toolbar">
      <button class="btn primary" data-action="${playAction}">${icon('playT', 16)} Play</button>
      <button class="btn" data-action="${shuffleAction}">${icon('shuffle', 16)} Shuffle</button>
      <button class="btn" data-action="enqueue-library">${icon('queue', 16)} Enqueue</button>${extra}
    </div>`
  const sortRow = (id: string) => `<div class="sort-row">
      <label class="sr" for="${id}">Sort order</label>
      <select class="select" id="${id}" data-lib-sort aria-label="Sort songs">
        ${[['index', 'Date added'], ['title', 'Title'], ['artist', 'Artist'], ['duration', 'Duration']].map(([v, l]) => `<option value="${v}" ${librarySort === v ? 'selected' : ''}>${l}</option>`).join('')}
      </select>
      <button class="icon-btn" data-action="sort-dir" aria-label="Reverse sort order" title="Reverse">${icon(libraryDir === 'desc' ? 'chevD' : 'chevU', 17)}</button>
    </div>`
  let body = ''
  if (libraryTab === 'songs') {
    const items = sortedLibrary()
    body = `${items.length ? `<div class="lib-head">
        <span aria-live="polite"><b>${items.length}</b> songs · ${fmtLong(total)}</span><span class="spacer"></span>
        ${sortRow('libSort')}
      </div>
      ${playRow('play-library', 'play-library-shuffle')}
      <div class="glass" style="padding:6px;flex:1;min-height:0;display:flex;flex-direction:column">${virtualListHTML('libVList')}</div>`
      : `<div class="empty">${bigArt('music')}<h3>No songs in your library yet</h3><p>Play, favorite or download a song and it will show up here.</p><button class="btn primary" data-action="nav" data-hash="#/search">Find music</button></div>`}`
  } else if (libraryTab === 'playlists') {
    const pls = playlistsData ?? []
    const builtins = pls.filter((p) => (p as { kind?: string }).kind === 'built-in' || ['favorites', 'downloads', 'history'].includes(p.id))
    const users = pls.filter((p) => !(p as { kind?: string }).kind && !['favorites', 'downloads', 'history'].includes(p.id))
    // BuiltInCards first (LibraryScreen.kt): Favorites ♥, Downloads ⬇, Top ★, History ⟲.
    const builtinCard = (id: string, title: string, glyph: string) =>
      `<button class="media-card glass builtin-card" data-action="nav" data-hash="#/${id}" aria-label="Open ${esc(title)}">
        <span class="bc-glyph" aria-hidden="true">${glyph}</span>
        <h4>${esc(title)}</h4><p>Built in</p>
      </button>`
    body = `<div class="toolbar">
        <button class="btn primary sm" data-action="new-playlist">${icon('plus', 15)} New playlist</button>
        <button class="btn sm" data-action="import-playlist">${icon('link', 15)} Import playlist</button>
      </div>
      <div class="card-grid">
        ${builtinCard('favorites', 'Favorites', icon('heart', 26))}
        ${builtinCard('downloads', 'Downloads', icon('download', 26))}
        ${builtinCard('top', 'Most played', '<span class="star">★</span>')}
        ${builtinCard('history', 'History', icon('history', 26))}
        ${users.map(playlistCardHTML).join('')}
      </div>${builtins.length || users.length ? '' : ''}`
  } else if (libraryTab === 'local') {
    const items = all.filter((t) => t.id.startsWith('local:'))
    body = `<div class="lib-head">
        <span aria-live="polite"><b>${items.length}</b> local songs</span><span class="spacer"></span>
        <span class="local-actions">
          <button class="btn sm" data-action="open-music-folder" title="Music\\K4 Audio">${icon('folder', 15)} Open music folder</button>
          <button class="btn sm" data-action="pick-folder">${icon('plus', 15)} Add folder</button>
          <button class="btn sm" data-action="scan">${icon('search', 15)} Scan</button>
        </span>
      </div>
      ${items.length ? `<div class="glass rows-in" style="padding:8px">${items.map((t, i) => rowHTML(t, i, 'library')).join('')}</div>`
        : `<div class="empty">${bigArt('folder')}<h3>No local songs yet</h3><p>Add a music folder in Settings → Library &amp; storage to see your files here.</p></div>`}`
  } else if (libraryTab === 'albums') {
    const byAlbum = new Map<string, Track[]>()
    for (const t of sortedLibrary()) { const k = t.album ?? 'Unknown album'; byAlbum.set(k, [...(byAlbum.get(k) ?? []), t]) }
    savedCards ??= await api.savedCards().catch(() => null)
    const mine = (savedCards ?? []).filter((c) => c.kind === 'album')
    const albums = [...byAlbum.entries()].map(([title, tracks]) => ({ id: `album:${title}`, title, description: `${tracks[0]?.artist ?? ''} · ${tracks.length} song${tracks.length === 1 ? '' : 's'}`, hue: tracks[0]?.hue ?? 265, artwork: tracks.find((t) => t.artwork)?.artwork, tracks }))
    body = `${mine.length ? `<h3 class="section-title">Saved albums</h3><div class="card-grid">${mine.map(cardHTML).join('')}</div><h3 class="section-title">From your songs</h3>` : ''}<div class="lib-head"><span><b>${albums.length}</b> albums</span><span class="spacer"></span>${sortRow('libSortAlbums')}</div>
      ${albums.length ? `<div class="card-grid">${albums.map(playlistCardHTML).join('')}</div>` : '<div class="empty"><h3>No albums</h3></div>'}`
  } else {
    const byArtist = new Map<string, Track[]>()
    for (const t of sortedLibrary()) byArtist.set(t.artist, [...(byArtist.get(t.artist) ?? []), t])
    savedCards ??= await api.savedCards().catch(() => null)
    const mine = (savedCards ?? []).filter((c) => c.kind === 'artist')
    const artists = [...byArtist.entries()]
    body = `${mine.length ? `<h3 class="section-title">Following</h3><div class="card-grid">${mine.map(cardHTML).join('')}</div><h3 class="section-title">From your songs</h3>` : ''}<div class="lib-head"><span><b>${artists.length}</b> artists</span><span class="spacer"></span>${sortRow('libSortArtists')}</div>
      ${artists.length ? `<div class="card-grid">${artists.map(([name, tracks]) => `<button class="media-card glass round-card" ${tracks.find((t) => t.artistIds?.length === 1)?.artistIds?.[0] ? `data-action="open-page" data-id="${esc(tracks.find((t) => t.artistIds?.length === 1)!.artistIds![0])}"` : `data-action="search-chip" data-q="${esc(name)}"`}>${coverHTML({ title: name, hue: tracks[0]?.hue ?? 265, artwork: tracks.find((t) => t.artwork)?.artwork }, 'card-cover')}<h4>${esc(name)}</h4><p>${tracks.length} song${tracks.length === 1 ? '' : 's'}</p></button>`).join('')}</div>` : '<div class="empty"><h3>No artists</h3></div>'}`
  }
  return `<h2 class="screen-title">Library</h2>
    <div class="chip-row" role="group" aria-label="Library views">
      ${tabs.map(([id, label]) => `<button class="chip" data-action="library-tab" data-tab="${id}" aria-pressed="${libraryTab === id}">${label}</button>`).join('')}
    </div>${body}`
}

async function screenPlaylists(): Promise<string> {
  playlistsData ??= await api.getPlaylists().catch(() => null)
  const pls = playlistsData ?? []
  return `<h2 class="screen-title">Playlists</h2>
    <p class="lede">${pls.length} playlists · built-in and yours.</p>
    <div class="toolbar"><button class="btn primary sm" data-action="import-playlist">${icon('link', 16)} Import playlist</button><button class="btn sm" data-action="new-playlist">${icon('plus', 16)} New playlist</button></div>
    ${pls.length ? `<div class="card-grid">${pls.map(playlistCardHTML).join('')}</div>` : '<div class="empty"><h3>No playlists yet</h3><p>Create your first playlist to get started.</p></div>'}`
}

/* --------------------------------------------------------------- built-in screens */
/* BuiltInScreen.kt: title + count + play row + rows, with the original empty hints. */
const BUILTIN_META: Record<string, { title: string; ic: string; empty: string }> = {
  favorites: { title: 'Favorites', ic: 'heart', empty: 'No liked songs yet. Tap the heart on any song to keep it here.' },
  downloads: { title: 'Downloads', ic: 'download', empty: 'Download songs to play them offline, even without internet.' },
  history: { title: 'History', ic: 'history', empty: 'Songs you listen to will show up here.' },
  top: { title: 'Most played', ic: 'music', empty: 'Songs you play the most will show up here.' },
  local: { title: 'Local songs', ic: 'folder', empty: 'Add a music folder in Settings → Library & storage to see your files here.' },
}

let downloadsNow: Awaited<ReturnType<typeof api.getDownloadsState>> | null = null
const dismissed = new Set<string>()
/** Running and failed downloads, with cancel and retry (SettingsScreen.kt DownloadFailures). */
async function downloadsHTML(): Promise<string> {
  downloadsNow = await api.getDownloadsState().catch(() => null)
  const failed = (downloadsNow?.failed ?? []).filter((f) => !dismissed.has(f.id))
  const row = (t: Track, text: string, buttons: string, bar = '') => `<div class="dl-row">${coverHTML(t)}<div><b>${esc(t.title)}</b><p>${esc(text)}</p>${bar}</div>${buttons}</div>`
  return (downloadsNow?.transfers.length ? `<h3 class="section-title">Downloading</h3>${downloadsNow.transfers.map((d) => row(d.track, d.totalBytes ? `${fmtBytes(d.bytes)} of ${fmtBytes(d.totalBytes)}` : 'Preparing…',
    `<button class="btn sm" data-action="menu-dl-cancel" data-id="${esc(d.track.id)}">Cancel</button>`, `<progress ${d.totalBytes ? `max="${d.totalBytes}" value="${d.bytes}"` : ''} data-dl-bar="${esc(d.track.id)}"></progress>`)).join('')}` : '')
    + (failed.length ? `<h3 class="section-title">Could not download</h3>${failed.map((f) => row(f.track, f.message, `<button class="btn sm" data-action="dl-retry" data-id="${esc(f.id)}">Try again</button><button class="btn sm" data-action="dl-dismiss" data-id="${esc(f.id)}">Hide</button>`)).join('')}` : '')
}

async function screenBuiltin(kind: string): Promise<string> {
  const meta = BUILTIN_META[kind] ?? BUILTIN_META.favorites
  libraryData ??= await api.getLibrary().catch(() => null)
  let items: Track[] = []
  if (kind === 'history') {
    const p = await loadPlaylist('history').catch(() => null)
    items = p?.tracks ?? []
  } else if (kind === 'favorites') items = (libraryData ?? []).filter((t) => t.liked)
  else if (kind === 'downloads') items = (libraryData ?? []).filter((t) => t.downloaded)
  else if (kind === 'top') items = await api.getLibrarySorted({ sort: 'playTime' }).then((r) => r.slice(0, 50)).catch(() => [])
  else if (kind === 'local') items = (libraryData ?? []).filter((t) => t.id.startsWith('local:'))
  builtinTracks = items
  const moving = kind === 'downloads' ? await downloadsHTML() : ''
  const ctx = `builtin:${kind}`
  const playRow = items.length ? `<div class="toolbar">
      <button class="btn primary" data-action="play-builtin" data-kind="${kind}">${icon('playT', 16)} Play</button>
      <button class="btn" data-action="play-builtin-shuffle" data-kind="${kind}">${icon('shuffle', 16)} Shuffle</button>
      <button class="btn" data-action="enqueue-builtin" data-kind="${kind}">${icon('queue', 16)} Enqueue</button>
    </div>` : ''
  return `<h2 class="screen-title">${esc(meta.title)}</h2>
    <p class="lede">${items.length} song${items.length === 1 ? '' : 's'}</p>
    ${moving}${playRow}
    ${items.length > 60 ? `<div class="glass" style="padding:6px">${virtualListHTML('builtinVList', '66vh')}</div>`
      : items.length ? `<div class="glass rows-in" style="padding:8px">${items.map((t, i) => rowHTML(t, i, ctx)).join('')}</div>`
      : `<div class="empty">${bigArt(meta.ic)}<h3>${esc(meta.title)}</h3><p>${esc(meta.empty)}</p></div>`}`
}

async function loadPlaylist(id: string): Promise<Playlist | null> {
  if (id.startsWith('album:')) {
    const fromSearch = playlistsData?.find((p) => p.id === id)
    if (fromSearch?.tracks.length) return fromSearch
    libraryData ??= await api.getLibrary().catch(() => null)
    const name = id.slice(6)
    const tracks = (libraryData ?? []).filter((t) => (t.album ?? 'Unknown album') === name)
    return tracks.length ? { id, title: name, description: tracks[0]?.artist, hue: tracks[0]?.hue ?? 265, tracks } : null
  }
  playlistsData ??= await api.getPlaylists().catch(() => null)
  const cached = (playlistsData ?? []).find((p) => p.id === id)
  if (cached?.tracks.length) return cached
  return api.getPlaylist(id).catch(() => cached ?? null)
}

async function screenPlaylist(id: string): Promise<string> {
  const p = await loadPlaylist(id)
  if (!p) return `<div class="empty">${bigArt('list')}<h3>Playlist not found</h3><p>It may have been deleted or the backend has not loaded it yet.</p><button class="btn primary" data-action="nav" data-hash="#/library">Back to Library</button></div>`
  const total = p.tracks.reduce((s, t) => s + t.duration, 0)
  const builtIn = (p as { kind?: string }).kind === 'built-in' || ['favorites', 'downloads', 'history'].includes(p.id)
  // UI-AUDIT-2 C2: playlistsData also contains the built-ins, so this used to be
  // true for Favorites/Downloads/History — offering Rename/Delete and row menus
  // whose actions send Number('favorites') = NaN to the backend.
  const customPl = !builtIn && (playlistsData ?? []).some((x) => x.id === id)
  const renameDelete = customPl
    ? `<button class="btn" data-action="rename-playlist" data-id="${esc(p.id)}">Rename</button>
       <button class="btn danger" data-action="delete-playlist" data-id="${esc(p.id)}">Delete</button>`
    : ''
  return `<div class="pl-head">
      ${coverHTML(p, 'pl-cover')}
      <div style="min-width:260px;flex:1">
        <h2>${esc(p.title)}</h2>
        ${p.description && !/^\d+ songs?$/.test(p.description) ? `<p class="lede" style="margin:0 0 6px">${esc(p.description)}</p>` : ''}
        <p class="section-sub">${p.tracks.length} song${p.tracks.length === 1 ? '' : 's'} · ${fmtLong(total)}</p>
        <div style="display:flex;gap:10px;margin-top:12px;flex-wrap:wrap">
          <button class="btn primary" data-action="play-playlist" data-id="${esc(p.id)}">${icon('playT', 16)} Play</button>
          <button class="btn" data-action="play-playlist-shuffle" data-id="${esc(p.id)}">${icon('shuffle', 16)} Shuffle</button>
          <button class="btn" data-action="enqueue-playlist" data-id="${esc(p.id)}">${icon('queue', 16)} Enqueue</button>
          ${renameDelete}
        </div>
      </div>
    </div>
    ${p.tracks.length > 60 ? `<div class="glass" style="padding:6px">${virtualListHTML('plVList', '58vh')}</div>`
      : p.tracks.length
      ? `<div class="glass rows-in" style="padding:8px">${p.tracks.map((t, i) => customPl
          ? rowHTML(t, i, `playlist:${p.id}`, String(i + 1), { id: p.id, index: i })
          : rowHTML(t, i, `playlist:${p.id}`)).join('')}</div>`
      : `<div class="empty">${bigArt('music')}<h3>No songs yet</h3><p>Add songs from search or your library.</p></div>`}`
}

function screenQueue(): string {
  const q = player?.queue ?? []
  const idx = player?.queueIndex ?? -1
  const rows = q.map((t, i) => `<div class="trow queue-row ${i === idx ? 'now' : ''}" data-drop="q:${i}">
      <span class="row-handle" tabindex="0" role="button" aria-label="Move this song with the arrow keys" data-drag="q:${i}" title="Drag to move">${icon('handle', 16)}</span>
      <button class="row-play" data-action="play-queue" data-idx="${i}" aria-label="Play ${esc(t.title)} by ${esc(t.artist)}">
      <span class="q-pos">${i === idx && player?.playing ? '<span class="eq" aria-hidden="true"><i></i><i></i><i></i></span>' : i + 1}</span>
      ${coverHTML(t)}
      <span class="meta"><span class="t-title">${esc(t.title)}</span><br><span class="t-artist">${esc(t.artist)}</span></span>
      </button>
      <button class="icon-btn" data-action="queue-move" data-dir="up" data-idx="${i}" aria-label="Move ${esc(t.title)} up in queue" ${i === 0 ? 'disabled' : ''}>${icon('chevU', 17)}</button>
      <button class="icon-btn" data-action="queue-move" data-dir="down" data-idx="${i}" aria-label="Move ${esc(t.title)} down in queue" ${i === q.length - 1 ? 'disabled' : ''}>${icon('chevD', 17)}</button>
      <button class="icon-btn" data-action="queue-remove" data-idx="${i}" aria-label="Remove ${esc(t.title)} from queue">${icon('x', 16)}</button>
    </div>`).join('')
  return `<h2 class="screen-title">Queue</h2>
    <p class="lede">${q.length} song${q.length === 1 ? '' : 's'} lined up${idx >= 0 ? ` · now playing #${idx + 1}` : ''}.</p>
    <div class="toolbar">
      <button class="btn sm" data-action="shuffle-queue">${icon('shuffle', 15)} Shuffle queue</button>
      <span class="spacer"></span>
      <button class="btn sm danger" data-action="queue-clear" ${!q.length ? 'disabled' : ''}>Clear queue</button>
    </div>
    ${q.length ? `<div class="glass rows-in" style="padding:8px">${rows}</div>`
      : `<div class="empty">${bigArt('queue')}<h3>Your queue is empty</h3><p>Play any song and it will line up here.</p><button class="btn primary" data-action="nav" data-hash="#/home">Browse Home</button></div>`}`
}

/* Right-side "Up next" panel (QueuePanel.kt): toggled from the player pill. */
function queuePanelHTML(): string {
  const q = player?.queue ?? []
  const idx = player?.queueIndex ?? -1
  const rows = q.map((t, i) => `<div class="trow queue-row ${i === idx ? 'now' : ''}" data-drop="q:${i}">
      <span class="row-handle" tabindex="0" role="button" aria-label="Move this song with the arrow keys" data-drag="q:${i}" title="Drag to move">${icon('handle', 16)}</span>
      <button class="row-play" data-action="play-queue" data-idx="${i}" aria-label="Play ${esc(t.title)} by ${esc(t.artist)}">
      <span class="q-pos">${i === idx && player?.playing ? '<span class="eq" aria-hidden="true"><i></i><i></i><i></i></span>' : i + 1}</span>
      ${coverHTML(t)}
      <span class="meta"><span class="t-title">${esc(t.title)}</span><br><span class="t-artist">${esc(t.artist)}</span></span>
      </button>
      <button class="icon-btn" data-action="row-menu" data-id="${esc(t.id)}" aria-label="Actions for ${esc(t.title)}" aria-haspopup="menu">${icon('dots', 18)}</button>
      <button class="icon-btn" data-action="queue-remove" data-idx="${i}" aria-label="Remove ${esc(t.title)} from queue">${icon('x', 16)}</button>
    </div>`).join('')
  return `<aside class="qpanel glass" aria-label="Up next"><div class="panel-resize" role="separator" aria-orientation="vertical" aria-label="Resize panel" tabindex="0"></div>
    <div class="qp-head">
      <h3>Up next</h3>
      <span class="section-sub">${q.length}</span>
      <span class="spacer"></span>
      <button class="btn sm" data-action="nav" data-hash="#/queue" title="Open full queue">Open</button>
      <button class="icon-btn" data-action="queue-panel" aria-label="Close queue panel">${icon('x', 16)}</button>
    </div>
    ${q.length ? `<div class="qp-list">${rows}</div>` : '<p class="section-sub qp-empty">Nothing lined up yet.</p>'}
  </aside>`
}

/** "[01:23.45]words" lines in time order; one line can carry several times. */
async function loadLyrics(refresh = false) {
  const t = player?.track
  if (!t || (!refresh && lyrics?.id === t.id)) return
  const before = lyrics?.id === t.id ? lyrics.data : { plain: '', synced: '' }
  const loading = { id: t.id, loading: true, data: before, lines: parseLrc(before.synced) }
  lyrics = loading
  paintLyrics()
  const data = await api.lyrics(t, refresh).catch(() => before)
  if (lyrics !== loading) return
  lyrics = { id: t.id, loading: false, data, lines: parseLrc(data.synced) }
  paintLyrics()
  if (refresh) toast(data.plain || data.synced ? 'Lyrics updated' : 'No lyrics found')
}
/** Hindi lyrics can be read as written, in Roman letters (Hinglish, on the device) or as an English meaning. */
type LyricsView = 'original' | 'hinglish' | 'english'
let lyricsView: LyricsView = (localStorage.getItem('k4.lyricsView') as LyricsView | null) ?? 'original'
const LYRICS_VIEW_LABEL: Record<LyricsView, string> = { original: 'हिंदी', hinglish: 'Hinglish', english: 'English' }
const translated = new Map<string, string[] | 'loading' | 'failed'>()
const lyricsNeedView = () => lyrics ? hasDevanagari(lyrics.data.plain + lyrics.data.synced) : false
function viewLines(lines: string[], key: string): string[] {
  if (lyricsView === 'original' || !lyricsNeedView()) return lines
  if (lyricsView === 'hinglish') return lines.map(romanize)
  const done = translated.get(key)
  if (Array.isArray(done)) return done
  if (!done) {
    translated.set(key, 'loading')
    void api.translateLyrics(lines).then((out) => { translated.set(key, out) })
      .catch((e) => { translated.set(key, 'failed'); toast(errMsg(e)) })
      .finally(() => { if (lyrics && key.startsWith(lyrics.id)) paintLyrics() })
  }
  return lines.map(romanize) // readable while the meaning is on its way
}
function lyricsBodyHTML(): string {
  if (!lyrics || (lyrics.loading && !lyrics.data.plain && !lyrics.lines.length)) return '<div class="fp-empty" role="status" aria-label="Looking for lyrics"><span class="fp-spin"></span></div>'
  if (lyrics.lines.length && settings.isShowingSynchronizedLyrics) {
    const shown = viewLines(lyrics.lines.map((l) => l.text), `${lyrics.id}|synced`)
    return lyrics.lines.map((l, i) => `<button class="line" data-action="lyric-seek" data-value="${l.at}" data-line="${i}">${esc(shown[i] ?? l.text) || '♪'}</button>`).join('')
  }
  const plain = viewLines((lyrics.data.plain || lyrics.lines.map((l) => l.text).join('\n')).split('\n'), `${lyrics.id}|plain`).join('\n')
  return plain ? `<p class="lyrics-plain">${esc(plain)}</p>` : '<div class="fp-empty">Lyrics not available</div>'
}
function paintLyrics() {
  $$('[data-lyrics-view]').forEach((b) => { b.hidden = !lyricsNeedView() })
  for (const box of $$('.lyrics-box')) { box.innerHTML = lyricsBodyHTML(); box.scrollTop = 0 }
  lastLine = -2
  followLyrics()
}
/** Marks the line being sung, scrolls it to the middle and fades the others by distance (PlayerLyrics.kt). */
function followLyrics() {
  if (!lyrics?.lines.length || !settings.isShowingSynchronizedLyrics) return
  const boxes = $$('.lyrics-box')
  if (!boxes.length) return
  const pos = (player?.position ?? 0) + 0.3
  let line = -1
  for (let i = 0; i < lyrics.lines.length && lyrics.lines[i].at <= pos; i++) line = i
  if (line === lastLine) return
  lastLine = line
  const reduced = settings.reduceMotion || matchMedia('(prefers-reduced-motion: reduce)').matches
  for (const box of boxes) {
    const els = $$('.line', box)
    els.forEach((el, i) => { el.dataset.off = String(Math.min(3, line < 0 ? i + 1 : Math.abs(i - line))); el.classList.toggle('active', i === line) })
    const el = els[Math.max(0, line)]
    // Scrolls the box only; scrollIntoView would move the whole page with it.
    if (el) box.scrollTo({ top: el.offsetTop - box.clientHeight / 2 + el.clientHeight / 2, behavior: reduced ? 'auto' : 'smooth' })
  }
}
const lyricsWanted = () => lyricsPanelOn || (route.name === 'now-playing' && fpView === 'lyrics')
const lyricsToolsHTML = () => `<button class="lt-btn" data-action="lyrics-refetch" aria-label="Look for lyrics again" title="Look again">${icon('sync', 16)}</button>
  <button class="lt-btn" data-action="lyrics-edit" aria-label="Edit lyrics" title="Edit lyrics">${icon('pencil', 16)}</button>
  <button class="lt-chip" data-action="lyrics-sync" aria-pressed="${settings.isShowingSynchronizedLyrics}">Synced</button>
  <button class="lt-chip" data-action="lyrics-view" data-lyrics-view ${lyricsNeedView() ? '' : 'hidden'} aria-label="Lyrics language: ${LYRICS_VIEW_LABEL[lyricsView]}" title="Hindi, Hinglish (Roman letters) or English meaning">${LYRICS_VIEW_LABEL[lyricsView]}</button>`

/* ------------------------------------------------- full player (port of NowPlaying.kt) */
/* Keep this look: it is the original app's player, on purpose not restyled with the rest. */
let fpView: 'lyrics' | 'list' | 'cover' = 'lyrics'
let fpTab: 'recent' | 'next' = 'recent'
let lyricsPanelOn = false
let recentTracks: Track[] | null = null
let abLoop: { a: number | null; b: number | null } = { a: null, b: null }
const abText = () => (abLoop.a === null ? 'A–B' : abLoop.b === null ? `A ${fmt(abLoop.a)} → B` : `${fmt(abLoop.a)} – ${fmt(abLoop.b)}`)
function paintAb() { $$('.fp-ab').forEach((b) => { b.textContent = abText(); b.classList.toggle('on', abLoop.a !== null) }) }
async function cycleAb() { abLoop = await api.cycleAbLoop(); paintAb() }
async function loadRecent() {
  recentTracks = (await api.getPlaylist('history').catch(() => null))?.tracks.slice(0, 40) ?? []
  const box = $('#fpList')
  if (box && fpTab === 'recent') box.innerHTML = fpRowsHTML()
}
const fpTime = () => new Date().toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' })
const fpDate = () => new Date().toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' })
let clockTimer: number | undefined
function updateFullPlayerClock() {
  window.clearTimeout(clockTimer)
  if (document.hidden || route.name !== 'now-playing') return
  const clock = $('.fp-clock')
  if (!clock) return
  clock.firstElementChild!.textContent = fpTime()
  clock.lastElementChild!.textContent = fpDate()
  clockTimer = window.setTimeout(updateFullPlayerClock, 60_000 - Date.now() % 60_000)
}

const bySub = (t: Track) => [t.artist, t.album && t.album !== t.title ? t.album : ''].filter(Boolean).join(' · ')
const cssUrl = (u: string) => `url("${u.replace(/["\\\n]/g, encodeURIComponent)}")`
function fpRowsHTML(): string {
  const recent = fpTab === 'recent'
  const items = recent ? recentTracks : player?.queue ?? []
  if (items === null) return '<div class="fp-empty" role="status"><span class="fp-spin"></span></div>'
  if (!items.length) return `<div class="fp-empty">${recent ? 'Your recent listening will show here.' : 'Nothing is queued.'}</div>`
  return items.map((t, i) => {
    const now = recent ? player?.track?.id === t.id : player?.queueIndex === i
    return `<div class="fp-row${now ? ' now' : ''}" ${recent ? '' : `data-q="${i}" data-drop="q:${i}"`}>
      ${recent ? '' : `<button class="fp-handle" type="button" data-drag="q:${i}" data-q="${i}" aria-label="Move ${esc(t.title)} (arrow keys)" title="Drag to move">${icon('handle', 16)}</button>`}
      <button class="fp-pick" data-action="${recent ? 'fp-recent' : 'play-queue'}" data-idx="${i}" aria-label="Play ${esc(t.title)}">
        ${coverHTML(t)}<span><b>${esc(t.title)}</b><small>${esc(t.artist)}</small></span></button>
      ${recent || now ? '' : `<button class="lt-btn fp-remove" data-action="queue-remove" data-idx="${i}" aria-label="Remove ${esc(t.title)} from queue">${icon('x', 15)}</button>`}
      <button class="lt-btn" data-action="row-menu" data-id="${esc(t.id)}" aria-haspopup="menu" aria-label="More actions for ${esc(t.title)}">${icon('dots', 17)}</button>
    </div>`
  }).join('')
}

function fullPlayerHTML(enter: boolean): string {
  if (route.name !== 'now-playing') return ''
  const t = player?.track
  const dur = player?.duration || t?.duration || 0
  const pos = player?.position || 0
  const vol = player?.muted ? 0 : Math.round((player?.volume ?? 0.8) * 100)
  const dis = t ? '' : 'disabled'
  const view = (v: typeof fpView, label: string, glyph: string) => `<button role="tab" data-action="fp-view" data-mode="${v}" aria-selected="${fpView === v}" aria-label="${label}" title="${label}">${glyph}</button>`
  const pane = fpView === 'lyrics'
    ? `<div class="fp-tools">${t ? lyricsToolsHTML() : ''}</div><div class="lyrics-box fp-lyrics" aria-label="Lyrics">${lyricsBodyHTML()}</div>`
    : `<h3>${fpTab === 'recent' ? 'Recently played' : 'Up next'}</h3><p>${fpTab === 'recent' ? 'What played on this PC lately' : 'What plays after this'}</p>
       <div class="fp-tabs"><button class="lt-chip" data-action="fp-tab" data-mode="recent" aria-pressed="${fpTab === 'recent'}">Recent</button><button class="lt-chip" data-action="fp-tab" data-mode="next" aria-pressed="${fpTab === 'next'}">Up next</button></div>
       <div class="fp-list${fpTab === 'next' ? ' boxed' : ''}" id="fpList">${fpRowsHTML()}</div>`
  return `<section class="fp${fpView === 'cover' ? ' cover-only' : ''}${enter ? ' enter' : ''}" aria-label="Full player">
    <div class="fp-bg" style="${t?.artwork ? esc(`background-image:${cssUrl(sizedArtwork(t.artwork, 120))}`) : ''}"></div><div class="fp-tint"></div><div class="fp-dark"></div>
    <button class="fp-close" data-action="fp-close" aria-label="Close player">${icon('x', 15)}</button>
    <div class="fp-clock"><b>${fpTime()}</b><span>${fpDate()}</span></div>
    <div class="fp-main">
      <div class="fp-left">
        ${coverHTML(t ?? { title: '♪', hue: 265 }, 'fp-cover')}
        <div class="fp-title"><div><h2 class="np-title">${esc(t?.title ?? 'Nothing playing')}</h2><p class="np-artist">${esc(t ? bySub(t) : '')}</p></div>
          ${t ? `<button class="fp-heart like-btn ${t.liked ? 'liked' : ''}" data-action="like" data-id="${esc(t.id)}" aria-pressed="${!!t.liked}" aria-label="Favorite current track" title="Favorite (L)">${icon('heart', 20)}</button>` : ''}</div>
        <input class="seek-input fp-range" type="range" min="0" max="${Math.max(1, Math.round(dur))}" step="1" value="${Math.round(pos)}" style="--fill:${dur ? (pos / dur) * 100 : 0}%" data-seek aria-label="Seek" ${dis}>
        <div class="fp-times"><span data-pb="pos">${fmt(pos)}</span><span data-pb="left">-${fmt(Math.max(0, dur - pos))}</span></div>
        <div class="fp-transport" role="group" aria-label="Playback controls">
          <button class="fp-t dim ${player?.shuffle ? 'active' : ''}" data-action="shuffle" aria-pressed="${!!player?.shuffle}" aria-label="Shuffle" title="Shuffle (S)">${icon('shuffle', 20)}</button>
          <button class="fp-t" data-action="prev" aria-label="Previous track" title="Previous (Ctrl+←)" ${dis}>${icon('prev', 30)}</button>
          <button class="fp-play" data-action="toggle-play" aria-label="${player?.playing ? 'Pause' : 'Play'}" ${dis}>${icon(player?.playing ? 'pause' : 'playT', 42)}</button>
          <button class="fp-t" data-action="next" aria-label="Next track" title="Next (Ctrl+→)" ${dis}>${icon('next', 30)}</button>
          <button class="fp-t dim ${player?.repeat && player.repeat !== 'off' ? 'active' : ''}" data-action="repeat" aria-label="Repeat: ${player?.repeat ?? 'off'}" title="Repeat options (R)" aria-haspopup="dialog">${icon(player?.repeat === 'one' ? 'repeat1' : player?.repeat === 'all' ? 'repeatAll' : 'repeat', 20)}</button>
        </div>
        <div class="fp-vol"><button data-action="mute" aria-label="${player?.muted ? 'Unmute' : 'Mute'}">${icon('vol', 14)}</button>
          <input class="vol-input fp-range knob" type="range" min="0" max="100" value="${vol}" style="--fill:${vol}%" data-volume aria-label="Volume">${icon('vol', 18)}</div>
      </div>
      ${fpView === 'cover' ? '' : `<div class="fp-pane">${pane}</div>`}
    </div>
    <div class="fp-foot">
      <button class="fp-ab ${abLoop.a !== null ? 'on' : ''}" data-action="ab-loop" title="A-B loop (B)">${abText()}</button>
      <button class="lt-btn" data-action="device-menu" aria-haspopup="menu" aria-label="Audio output device" title="Audio output">${icon('device', 19)}</button>
      <div class="fp-switch" role="tablist" aria-label="Player view">${view('lyrics', 'Lyrics', 'Aa')}${view('list', 'Up next', icon('list', 16))}${view('cover', 'Cover', icon('picture', 16))}</div>
    </div>
  </section>`
}

/** Lyrics beside the page ("Aa" in the mini player), as in LyricsPanel.kt. */
function lyricsPanelHTML(): string {
  return `<aside class="qpanel lpanel glass" aria-label="Lyrics"><div class="panel-resize" role="separator" aria-orientation="vertical" aria-label="Resize panel" tabindex="0"></div><div class="qp-head"><h3>Lyrics</h3><span class="spacer"></span>${lyricsToolsHTML()}</div>
    <div class="lyrics-box">${lyricsBodyHTML()}</div></aside>`
}

/* --------------------------------------------------------------- settings */
/* Settings pages: exact order/subtitles from SettingsScreen.kt. */
const SET_PAGES: Array<{ id: string; label: string; ic: string; group: string; draw: () => string }> = [
  { id: 'appearance', label: 'Theme', ic: 'palette', group: 'Look', draw: () => settingsAppearance() },
  { id: 'themes', label: 'Colour themes', ic: 'layers', group: 'Look', draw: () => settingsThemes() },
  { id: 'text', label: 'Text and size', ic: 'list', group: 'Look', draw: () => settingsText() },
  { id: 'glass', label: 'Glass and animations', ic: 'zap', group: 'Look', draw: () => settingsGlass() },
  { id: 'player', label: 'Playback', ic: 'playT', group: 'Sound', draw: () => settingsPlayer() },
  { id: 'effects', label: 'Equalizer', ic: 'sliders', group: 'Sound', draw: () => settingsEffects() },
  { id: 'speed', label: 'Speed and pitch', ic: 'history', group: 'Sound', draw: () => settingsSpeed() },
  { id: 'sources', label: 'YouTube and sources', ic: 'discover', group: 'Sound', draw: () => settingsSources() },
  { id: 'import', label: 'Import playlists', ic: 'link', group: 'My music', draw: () => settingsImport() },
  { id: 'library', label: 'Songs on this PC', ic: 'folder', group: 'My music', draw: () => settingsLibrary() },
  { id: 'transfer', label: 'Phone transfer', ic: 'device', group: 'My music', draw: () => settingsTransfer() },
  { id: 'backup', label: 'Backup', ic: 'shield', group: 'My music', draw: () => settingsBackup() },
  { id: 'storage', label: 'Storage and history', ic: 'download', group: 'My music', draw: () => settingsStorage() },
  { id: 'system', label: 'Start and close', ic: 'gear', group: 'App', draw: () => settingsSystem() },
  { id: 'layout', label: 'Window', ic: 'panelR', group: 'App', draw: () => settingsLayout() },
  { id: 'dock', label: 'Music dock', ic: 'music', group: 'App', draw: () => settingsDock() },
  { id: 'advanced', label: 'Fix problems', ic: 'search', group: 'App', draw: () => settingsAdvanced() },
  { id: 'about', label: 'About', ic: 'info', group: 'App', draw: () => settingsAbout() },
]
const setGroup = (id: string) => SET_PAGES.find((p) => p.id === id) ?? SET_PAGES[0]
/** "More options" blocks stay open while the page redraws. */
const moreOpen = new Set<string>()
const more = (id: string, label: string, body: string) => `<details class="more" data-more="${id}" ${moreOpen.has(id) ? 'open' : ''}><summary>${label}${icon('chevD', 16)}</summary>${body}</details>`
/** Old hashes (#/settings/playback, #/settings/audio, #/settings/sources, …) keep working. */
const normalizeSetPage = (p: string) =>
  p === 'playback' ? 'player'
  : p === 'audio' ? 'effects'
  : p === 'shortcuts' ? 'about'
  : p === 'privacy' ? 'storage'
  : p

/* Search index across ALL settings pages: "eq" -> Audio effects, etc. */
const SET_INDEX: Array<{ page: string; label: string; hint: string; kw: string }> = [
  { page: 'themes', label: 'Colour scheme', hint: 'Themes & previews', kw: 'theme scheme color colour dark light spicetify ini import' },
  { page: 'appearance', label: 'Theme mode', hint: 'Match Windows, dark, light', kw: 'theme mode system windows' },
  { page: 'appearance', label: 'Accent colour', hint: 'Swatches & custom', kw: 'accent tint picker colour' },
  { page: 'text', label: 'Typeface & size', hint: 'Poppins or system, 90-125%', kw: 'font typeface poppins size scale text' },
  { page: 'text', label: 'Corners & compact rows', hint: 'Radius and list density', kw: 'corners radius sharp soft round compact density rows' },
  { page: 'glass', label: 'Glass & shine', hint: 'Blur level, sheen', kw: 'glass blur transparency frosted sheen shine panels' },
  { page: 'glass', label: 'Animations', hint: 'Motion on/off & intensity', kw: 'motion animation animations reduced performance subtle' },
  { page: 'appearance', label: 'Sync accent with artwork', hint: 'Accent from the playing song cover', kw: 'sync accent artwork cover colour playing' },
  { page: 'system', label: 'Start with Windows', hint: 'Launch at login', kw: 'startup start launch login boot windows' },
  { page: 'system', label: 'Start minimized', hint: 'Open in the tray, window hidden', kw: 'start minimized tray silent hidden window' },
  { page: 'system', label: 'Tray', hint: 'Minimize to tray on close', kw: 'tray minimize close window system' },
  { page: 'player', label: 'Resume on start', hint: 'Restore queue & playback', kw: 'resume start launch restore position' },
  { page: 'system', label: 'Discord presence', hint: 'Show what you play', kw: 'discord rich presence' },
  { page: 'sources', label: 'Smart fallback', hint: 'JioSaavn fallback when YouTube fails', kw: 'smart fallback saavn jiosaavn source' },
  { page: 'sources', label: 'YouTube sign-in', hint: 'Chrome, Edge, Firefox cookies', kw: 'youtube cookies sign-in bot chrome edge firefox yt-dlp' },
  { page: 'player', label: 'Audio output', hint: 'Speakers, headphones, HDMI', kw: 'device output speakers headphones hdmi wasapi audio' },
  { page: 'player', label: 'Audio quality', hint: 'High, balanced, data saver', kw: 'quality bitrate 320 160 96 data saver streaming' },
  { page: 'sources', label: 'Persistent queue', hint: 'Save queue across restarts', kw: 'persistent queue save restart' },
  { page: 'player', label: 'Skip silence & normalization', hint: 'DSP switches on the live player', kw: 'silence skip normalize loudness dynaudnorm volume' },
  { page: 'speed', label: 'Speed & pitch', hint: '0.5x to 2x sliders', kw: 'speed tempo rate pitch rubberband' },
  { page: 'player', label: 'Sleep timer', hint: 'Pause after N minutes', kw: 'sleep timer pause minutes' },
  { page: 'effects', label: 'Equalizer', hint: '10 bands, presets, +12 dB', kw: 'eq equalizer bands presets bass treble dsp' },
  { page: 'effects', label: 'Bass boost & wide stage', hint: 'Low shelf & stereo width', kw: 'bass boost wide stage stereo width' },
  { page: 'effects', label: 'Reverb', hint: 'None, small room, large hall', kw: 'reverb room hall echo dsp' },
  { page: 'layout', label: 'Compact sidebar & playlists', hint: 'Sidebar arrangement', kw: 'sidebar compact collapse playlists layout view' },
  { page: 'glass', label: 'Panel transparency', hint: 'Glass, tint, pure black', kw: 'transparency opacity oled black tint panel glass artist glow' },
  { page: 'glass', label: 'Hardware acceleration', hint: 'GPU or CPU drawing', kw: 'hardware acceleration gpu glitch blank performance' },
  { page: 'appearance', label: 'Background', hint: 'Covers, scenes, your picture', kw: 'background wallpaper picture alpine aurora liquid neon blurred black' },
  { page: 'layout', label: 'Menu position & buttons', hint: 'Side or bottom', kw: 'navigation menu bottom side hide buttons' },
  { page: 'dock', label: 'Music dock', hint: 'Position, artwork and animations', kw: 'music island dock floating desktop taskbar top centre left right cover motion hover' },
  { page: 'dock', label: 'Dock visibility', hint: 'Fullscreen and idle behavior', kw: 'dock hide fullscreen maximized idle games' },
  { page: 'dock', label: 'Next song announcement', hint: 'Show the next track near the end of a song', kw: 'up next song announce notification dock artwork' },
  { page: 'about', label: 'Keyboard shortcuts', hint: 'Every shortcut', kw: 'keyboard shortcuts keys hotkeys' },
  { page: 'import', label: 'Import playlists', hint: 'Spotify, YouTube, file', kw: 'import playlist spotify youtube csv m3u link' },
  { page: 'library', label: 'Music folders & scan', hint: 'Local files on this PC', kw: 'folders scan local music library files' },
  { page: 'storage', label: 'Downloads & cache', hint: 'Offline files, stream cache', kw: 'download downloads offline delete cache storage' },
  { page: 'backup', label: 'Backup & restore', hint: 'Library backup bundle', kw: 'backup restore export import bundle path library.json.bak' },
  { page: 'storage', label: 'Clear search history', hint: 'Recent searches on this PC', kw: 'clear history search privacy data' },
  { page: 'transfer', label: 'Phone transfer', hint: 'QR code, likes & playlists', kw: 'phone transfer qr wifi sync mobile' },
  { page: 'advanced', label: 'Tools, paths & logs', hint: 'yt-dlp, libmpv, diagnostics', kw: 'advanced tools yt-dlp libmpv qjs logs paths diagnostics app_info log tail' },
  { page: 'advanced', label: 'Import / export settings', hint: 'JSON backup of settings', kw: 'import export backup json reset settings file' },
  { page: 'about', label: 'About & version', hint: 'Creator, links & version', kw: 'about version credits creator kartik github website' },
]
let pendingSetHighlight = ''
let sleepMinutes: number | null = null
/* 10-band EQ — exact bands, gains and preset values from AudioEffects.kt. */
const EQ_BANDS = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]
const EQ_MAX_GAIN = 12
const EQ_PRESETS: Record<string, number[]> = {
  Flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  Vocal: [-2, -2, -1, 1, 3, 4, 3, 1, 0, -1],
  Bass: [5, 4, 3, 1, 0, 0, 0, 0, 0, 0],
  'Bass Boost': [8, 7, 5, 2, 0, -1, -1, 0, 0, 0],
  Treble: [0, 0, 0, 0, 0, 1, 3, 5, 6, 6],
  Rock: [4, 3, 2, 0, -1, -1, 1, 3, 4, 4],
  Pop: [-1, 0, 2, 3, 4, 3, 1, 0, -1, -1],
  Classical: [3, 2, 1, 0, 0, 0, -1, 0, 2, 3],
  Electronic: [5, 4, 1, 0, -2, 1, 0, 2, 4, 5],
}
/* Accent dots — the exact 8 hexes from SettingsScreen.kt. */
const ACCENTS = ['#F5F5F5', '#9A9A9A', '#00D2FF', '#FF5E62', '#00E676', '#FFB300', '#FF6584', '#4472CF']
const gainsToCsv = (gains: number[]) => gains.map((g) => g.toFixed(1)).join(',')
const gainsFromCsv = (csv: string): number[] => {
  const list = csv.split(',').map((s) => Number.parseFloat(s.trim()))
  return list.length === EQ_BANDS.length && list.every((g) => Number.isFinite(g))
    ? list.map((g) => Math.max(-EQ_MAX_GAIN, Math.min(EQ_MAX_GAIN, g)))
    : [...EQ_PRESETS.Flat]
}

function switchHTML(key: keyof Settings, label: string, desc: string) {
  const on = Boolean(settings[key])
  return `<div class="ctl-row"><div class="ctl-text"><b>${label}</b>${desc ? `<p>${desc}</p>` : ''}</div>
    <button class="switch" role="switch" aria-checked="${on}" aria-label="${label}" data-action="switch" data-key="${key}"></button></div>`
}
function rangeRow(key: string, label: string, desc: string, min: number, max: number, val: number, unit = '', step = 1) {
  return `<div class="ctl-row"><div class="ctl-text"><b>${label}</b>${desc ? `<p>${desc}</p>` : ''}</div>
    <input type="range" min="${min}" max="${max}" step="${step}" value="${val}" style="--fill:${((val - min) / (max - min)) * 100}%" data-range="${key}" aria-label="${label}">
    <span class="ctl-val" data-range-val="${key}" data-unit="${unit}">${val}${unit}</span></div>`
}
function selectRow(key: keyof Settings, label: string, desc: string, options: Array<string | [string, string]>) {
  const val = String(settings[key])
  // Keep the current value visible even if it is not a preset (e.g. EQ "Custom", unknown device).
  if (!options.some((o) => (Array.isArray(o) ? o[0] : o) === val)) options = [[val, val], ...options]
  const opts = options.map((o) => Array.isArray(o)
    ? `<option value="${esc(o[0])}" ${o[0] === val ? 'selected' : ''}>${esc(o[1])}</option>`
    : `<option ${o === val ? 'selected' : ''}>${esc(o)}</option>`).join('')
  return `<div class="ctl-row"><div class="ctl-text"><b>${label}</b>${desc ? `<p>${desc}</p>` : ''}</div>
    <select class="select" data-setting="${key}" aria-label="${label}">${opts}</select></div>`
}

function infoRow(label: string, desc: string, value = '') {
  return `<div class="ctl-row"><div class="ctl-text"><b>${label}</b>${desc ? `<p>${desc}</p>` : ''}</div>${value ? `<span class="ctl-val">${esc(value)}</span>` : ''}</div>`
}
function resetSectionFooter(section: string) {
  return `<div class="set-reset"><button data-action="reset-section" data-section="${section}">Reset to default</button></div>`
}
function segRow(label: string, desc: string, opts: Array<[string, string]>, current: string, action: string, extra = '') {
  return `<div class="ctl-row"><div class="ctl-text"><b>${label}</b>${desc ? `<p>${desc}</p>` : ''}</div>
    <div class="seg" role="group" aria-label="${esc(label)}">${opts.map(([v, l]) =>
      `<button data-action="${action}" data-value="${esc(v)}" ${extra} aria-pressed="${current === v}">${esc(l)}</button>`).join('')}</div></div>`
}

function settingsAppearance() {
  const k4Scheme = settings.scheme.startsWith('k4-')
  return `<section class="set-card glass" data-set-page="appearance"><h3>Theme</h3>
    ${k4Scheme ? `
    <div class="ctl-row"><div class="ctl-text"><b>Theme</b></div><div class="seg" role="group" aria-label="Theme mode">
      ${(['system', 'dark', 'light'] as const).map((m) => `<button data-action="theme-mode" data-mode="${m}" aria-pressed="${settings.themeMode === m}">${m === 'system' ? 'Match Windows' : m[0].toUpperCase() + m.slice(1)}</button>`).join('')}
    </div></div>
    <div class="ctl-row"><div class="ctl-text"><b>Accent colour</b></div><div class="accent-row" role="group" aria-label="Accent colour">
      <button class="swatch" data-action="accent" data-color="" aria-pressed="${settings.accent === ''}" title="Scheme default" aria-label="Use scheme accent" style="background:conic-gradient(#f66,#fc3,#6f6,#3cf,#66f,#f6f,#f66)"></button>
      ${ACCENTS.map((c) => `<button class="swatch" data-action="accent" data-color="${c}" aria-pressed="${settings.accent === c}" aria-label="Accent ${c}" style="background:${c}" title="${c}"></button>`).join('')}
      <input type="color" data-accent-custom value="${esc(settings.accent) || '#F5F5F5'}" aria-label="Custom accent colour" title="Custom accent">
    </div></div>` : `<p class="hint" style="margin-top:14px">Light or dark, and the accent, come from this scheme. Choose K4 default to set them yourself.</p>`}
    ${switchHTML('syncAccentWithArtwork', 'Sync accent with artwork', 'The colour follows the song that is playing.')}
    <div class="background-picker" role="group" aria-label="Background">
      ${BACKGROUNDS.map(([id, label]) => `<button class="background-tile" data-action="background" data-value="${id}" aria-pressed="${settings.backgroundStyle === id}"${sceneImages[id] ? ` style="--scene:url('${sceneImages[id]}')"` : ''}><span>${label}</span></button>`).join('')}
    </div>
    ${settings.backgroundStyle === 'BlurredArtwork' ? rangeRow('backdropBlur', 'Background blur', 'How soft the picture is.', 0, 100, settings.backdropBlur, ' px') : ''}
    ${['BlurredArtwork', 'Image', 'Alpine', 'Aurora', 'LiquidCanvas'].includes(settings.backgroundStyle) ? rangeRow('backdropDim', 'Background dimming', 'Darkens the picture so text stays easy to read.', 0, 90, settings.backdropDim, '%') : ''}
    ${resetSectionFooter('appearance')}
  </section>`
}

function settingsSystem() {
  return `<section class="set-card glass" data-set-page="system"><h3>Start and close</h3>
    <div class="ctl-row"><div class="ctl-text"><b>Start with Windows</b><p id="startupHint">${esc(startupHint())}</p></div>
      <button class="switch" role="switch" aria-checked="${startupEnabled === true}" aria-label="Start with Windows" data-action="startup-toggle" ${startupLoaded ? '' : 'disabled'}></button></div>
    ${switchHTML('startMinimizedOnStartup', 'Start minimized', 'Waits in the tray when Windows starts it.')}
    ${switchHTML('minimizeToTray', 'Close to system tray', 'Keep playing when you click X. To exit, choose Quit from the tray menu.')}
    ${switchHTML('discordPresence', 'Discord presence', 'Others see the song you play.')}
    ${resetSectionFooter('system')}
  </section>`
}

function settingsPlayer() {
  return `<section class="set-card glass" data-set-page="player"><h3>Playback</h3>
    ${selectRow('audioQuality', 'Sound quality', 'Also used for downloads.', ['High', 'Balanced', 'Data saver'])}
    ${selectRow('outputDevice', 'Speaker or headphones', '', audioDevices.length ? audioDevices : ['System default'])}
    ${switchHTML('volumeNormalization', 'Same loudness for all songs', '')}
    ${switchHTML('resumePlayback', 'Go on where I stopped', '')}
    ${segRow('Sleep timer', '', [['0', 'Off'], ['15', '15 min'], ['30', '30 min'], ['45', '45 min'], ['60', '60 min'], ['90', '90 min']], String(sleepMinutes ?? 0), 'sleep-timer')}
    ${resetSectionFooter('player')}
  </section>`
}

/** The gains as one smooth line (SettingsScreen.kt EqualizerCurveView). */
function eqCurve(gains: number[]): string {
  const p = gains.map((g, i) => [(i / (gains.length - 1)) * 900, 45 - (g / EQ_MAX_GAIN) * 34])
  const line = p.slice(1).map(([x, y], i) => { const [px, py] = p[i], c = (px + x) / 2; return `C${c} ${py} ${c} ${y} ${x} ${y}` }).join('')
  return `<line x1="0" x2="900" y1="45" y2="45"/><path class="eq-fill" d="M0 45V${p[0][1]}${line}V45Z"/><path class="eq-line" d="M0 ${p[0][1]}${line}"/>`
}
function settingsEffects() {
  const gains = gainsFromCsv(settings.equalizerGains)
  return `<section class="set-card glass" data-set-page="effects"><h3>Equalizer</h3>
    ${switchHTML('equalizerEnabled', 'Equalizer', '')}
    ${settings.equalizerEnabled ? `
    ${selectRow('eqPreset', 'Preset', '', [...Object.keys(EQ_PRESETS), ...(EQ_PRESETS[settings.eqPreset] ? [] : ['Custom'])])}
    <svg class="eq-curve" viewBox="0 0 900 90" preserveAspectRatio="none" role="img" aria-label="Equalizer curve">${eqCurve(gains)}</svg>
    ${gains.map((g, i) => `<div class="eq-row">
        <span class="eq-hz">${EQ_BANDS[i] >= 1000 ? `${EQ_BANDS[i] / 1000} kHz` : `${EQ_BANDS[i]} Hz`}</span>
        <input type="range" min="-12" max="12" step="0.5" value="${g}" style="--fill:${((g + EQ_MAX_GAIN) / (2 * EQ_MAX_GAIN)) * 100}%" data-eq="${i}" aria-label="${EQ_BANDS[i]} Hz gain">
        <span class="eq-db" data-eq-val="${i}">${g > 0 ? '+' : ''}${g.toFixed(1)}</span>
      </div>`).join('')}` : '<p class="hint">Turn the equalizer on to shape the sound.</p>'}
    ${rangeRow('bassBoost', 'Bass boost', '', 0, 100, settings.bassBoost, '%')}
    ${rangeRow('wideStage', 'Wide stage', '', 0, 100, settings.wideStage, '%')}
    ${selectRow('reverb', 'Reverb', '', [['None', 'None'], ['SmallRoom', 'Small room'], ['LargeHall', 'Large hall']])}
    ${resetSectionFooter('effects')}
  </section>`
}

function settingsLayout() {
  return `<section class="set-card glass" data-set-page="layout"><h3>Window</h3>
    ${segRow('Menu position', '', [['Side', 'At the side'], ['Bottom', 'At the bottom']], settings.navPosition, 'nav-position')}
    <div class="ctl-row"><div class="ctl-text"><b>Menu buttons</b><p>Home always stays.</p></div><div class="seg" role="group" aria-label="Menu buttons">
      ${NAV.slice(1).map(([key]) => `<button data-action="nav-visible" data-value="${key}" aria-pressed="${!settings.hiddenNav.split(',').map((k) => k.trim()).includes(key)}">${key}</button>`).join('')}</div></div>
    ${switchHTML('sidebarCollapsed', 'Compact sidebar', 'Icons only.')}
    ${switchHTML('sidebarPlaylists', 'Your library in the sidebar', 'Favorites, downloads, history and playlists.')}
    ${resetSectionFooter('layout')}
  </section>`
}

function settingsDock() {
  return `<section class="set-card glass" data-set-page="dock"><h3>Music dock</h3>
    ${switchHTML('playerDockEnabled', 'Show the music dock', 'Keep player controls at the top of the screen.')}
    <h4>Position and visibility</h4>
    ${selectRow('islandPosition', 'Position on screen', '', ['Left', 'Center', 'Right'])}
    ${switchHTML('islandHideFullscreen', 'Hide in fullscreen only', 'Maximized windows keep the dock visible.')}
    ${switchHTML('islandHideIdle', 'Hide when there’s no track', 'Paused tracks keep the dock visible.')}
    <h4>Controls and appearance</h4>
    ${switchHTML('islandHoverOpen', 'Open the dock on hover', 'Turn off to open it with a click.')}
    ${switchHTML('islandArtwork', 'Show cover artwork', 'Use album art on the card and its background.')}
    ${switchHTML('islandAnimations', 'Animate the dock', 'Animate opening, closing and track changes.')}
    ${switchHTML('islandAnnounceNext', 'Announce the next song', 'Briefly show its cover, title, and artist near the end of the current song.')}
    ${resetSectionFooter('dock')}
  </section>`
}

const cacheText = () => (cacheInfo ? `${fmtBytes(cacheInfo.bytes)} in ${cacheInfo.files} song${cacheInfo.files === 1 ? '' : 's'}. It clears itself at ${fmtBytes(cacheInfo.maxBytes)}.` : 'Songs kept so they start at once next time.')
const setRow = (title: string, text: string, button: string, id = '') => `<div class="ctl-row"><div class="ctl-text"><b>${title}</b><p ${id ? `id="${id}"` : ''}>${text}</p></div>${button}</div>`
function settingsThemes() {
  return `<section class="set-card glass" data-set-page="themes"><h3>Colour themes</h3>
    <div class="scheme-grid" role="group" aria-label="Colour schemes">
      ${([...SCHEMES, ...importedTiles()] as SchemeTile[]).map((s) => {
        const btn = `<button class="scheme-btn" data-action="scheme" data-id="${esc(s.id)}" ${s.imported ? 'data-imported="true"' : ''} aria-pressed="${settings.scheme === s.id}" aria-label="Scheme ${esc(s.label)}">
        <span class="prev" style="background:${esc(s.bg)};display:block"><i style="background:${esc(s.line)}"></i><i style="background:${esc(s.card)}"></i><span class="dots"><i style="background:${esc(s.accent)}"></i><i style="background:${esc(s.card)}"></i></span></span>
        <span>${esc(s.label)}</span></button>`
        return s.imported
          ? `<div class="scheme-wrap">${btn}<button class="scheme-del" data-action="scheme-delete" data-name="${esc(s.label)}" aria-label="Remove scheme ${esc(s.label)}" title="Remove scheme">${icon('x', 12)}</button></div>`
          : btn
      }).join('')}
    </div>
    <div class="ctl-row" style="margin-top:14px"><div class="ctl-text"><b>Import color.ini</b><p>Any Spicetify theme's color.ini works here.</p></div>
      <label class="btn sm" for="colorIniFile">Import…</label>
      <input id="colorIniFile" type="file" accept=".ini" class="sr-only" aria-label="Import color.ini file"></div>
  </section>`
}

function settingsText() {
  return `<section class="set-card glass" data-set-page="text"><h3>Text and size</h3>
    ${segRow('Typeface', '', [['poppins', 'K4 (Poppins)'], ['system', 'System']], settings.uiFont, 'ui-choice', 'data-key="uiFont"')}
    ${segRow('Size', '', [['90', 'Compact'], ['100', 'Default'], ['110', 'Large'], ['125', 'Extra large']], String(settings.uiScale), 'ui-choice', 'data-key="uiScale"')}
    ${segRow('Corners', '', [['8', 'Sharp'], ['22', 'Soft'], ['34', 'Round']], String(settings.cornerRadius), 'ui-choice', 'data-key="cornerRadius"')}
    ${switchHTML('compactRows', 'Compact song rows', '')}
  </section>`
}

function settingsGlass() {
  return `<section class="set-card glass" data-set-page="glass"><h3>Glass and animations</h3>
    ${switchHTML('glass', 'Glassmorphism', 'Turn off on a slow PC.')}
    ${segRow('Blur level', '', [['1', 'Subtle'], ['2', 'Standard']], String(settings.blurLevel === 1 ? 1 : 2), 'blur-level')}
    ${segRow('Glass shine', '', [['0', 'Off'], ['40', 'Soft'], ['70', 'Liquid'], ['100', 'Vivid']], String(settings.sheen ? settings.glassStrength : 0), 'look-number', 'data-key="glassStrength"')}
    ${rangeRow('panelOpacity', 'Panel transparency', 'Lower lets more of the background through.', 15, 100, settings.panelOpacity, '%')}
    ${segRow('Ready-made levels', '', [['35', 'Glassy'], ['60', 'Balanced'], ['78', 'Frosted'], ['100', 'Solid']], String(settings.panelOpacity), 'look-number', 'data-key="panelOpacity"')}
    ${switchHTML('tintPanels', 'Tint panels with the cover', 'A faint wash of the song\'s colour.')}
    ${switchHTML('artistGlow', 'Glow around artists', '')}
    ${switchHTML('oledBlack', 'Pure black panels', 'For OLED screens.')}
    ${switchHTML('kineticLyrics', 'Moving lyrics', 'The sung line grows a little.')}
    ${switchHTML('hardwareAcceleration', 'Hardware acceleration', 'Turn off if you see glitches or a blank window. Works after a restart.')}
    ${switchHTML('reduceMotion', 'Animations off', '')}
    ${switchHTML('microAnimations', 'Interface animations', 'Animate controls, lists and page changes.')}
    ${segRow('Animation intensity', '', [['full', 'Full'], ['subtle', 'Subtle']], settings.motionIntensity === 'subtle' ? 'subtle' : 'full', 'motion-level')}
  </section>`
}

function settingsSpeed() {
  return `<section class="set-card glass" data-set-page="speed"><h3>Speed and pitch</h3>
    ${rangeRow('speed', 'Speed', '', 0.5, 2, settings.speed, 'x', 0.05)}
    ${rangeRow('pitch', 'Pitch', '', 0.5, 2, settings.pitch, 'x', 0.05)}
    ${switchHTML('skipSilence', 'Skip silence', '')}
  </section>`
}

function settingsSources() {
  return `<section class="set-card glass" data-set-page="sources"><h3>YouTube and other sources</h3>
    ${selectRow('ytCookies', 'YouTube asks "are you a bot?"', 'Uses your browser sign-in on this PC. Close that browser first if it fails.', [['None', 'Off'], 'Chrome', 'Edge', 'Firefox'])}
    ${switchHTML('sponsorBlockEnabled', 'Skip talking and sponsors', 'Jumps over intros, outros and sponsors in YouTube videos (SponsorBlock). Applies from the next song.')}
    ${switchHTML('smartFallback', 'Use JioSaavn when YouTube fails', 'Plays the same song from JioSaavn.')}
    ${switchHTML('persistentQueue', 'Remember the queue', '')}
  </section>`
}

function settingsImport() {
  return `<section class="set-card glass" data-set-page="import"><h3>Import playlists</h3>
    ${setRow('Import playlists', 'From Spotify, YouTube, YouTube Music or a file.', `<button class="btn primary sm" data-action="import-playlist">${icon('link', 15)} Import…</button>`)}
  </section>`
}

function settingsBackup() {
  return `<section class="set-card glass" data-set-page="backup"><h3>Backup</h3>
    <p class="section-sub">The Windows Rust app and Kotlin apps each keep their own library. Use a SQLite backup to move library changes between them.</p>
    ${setRow('Save a backup', 'Songs, likes, playlists, saved lyrics and settings in one Windows JSON file.', '<button class="btn sm" data-action="backup-now">Back up…</button>')}
    ${setRow('Export for Kotlin', 'Save songs, likes, playlists, listening history, saved albums and artists, and lyrics as a Room v30 SQLite file. Copy audio files separately.', '<button class="btn sm" data-action="backup-kotlin">Export .db…</button>')}
    ${setRow('Replace your library', 'Restore a Rust backup or a SQLite backup from Android or the old Windows app.', '<button class="btn sm" data-action="restore-now">Restore…</button>')}
    ${setRow('Merge a SQLite backup', 'Add songs, likes and playlists to your current library.', '<button class="btn sm" data-action="merge-sqlite">Merge…</button>')}
    ${libraryRestoreStatus.pending ? setRow(
      libraryRestoreStatus.error ? 'Restore needs attention' : 'Restore ready',
      esc(libraryRestoreStatus.error ?? 'Restart K4 Audio to apply the staged backup.'),
      '<div class="dlg-actions"><button class="btn sm" data-action="cancel-library-restore">Cancel restore</button><button class="btn sm primary" data-action="restart-library-restore">Restart now</button></div>',
    ) : libraryRestoreStatus.error ? `<p role="alert">${esc(libraryRestoreStatus.error)}</p>` : ''}
    <div style="display:flex;gap:10px;margin-top:10px;flex-wrap:wrap"><input id="libPath" class="select path-input" style="flex:1;min-width:220px" type="text" placeholder="C:\\Backups\\k4-backup.json or .db" aria-label="Backup file path" autocomplete="off" spellcheck="false">
      <button class="btn sm" data-action="lib-export">Back up library</button><button class="btn sm" data-action="lib-restore-open">Restore library</button></div>
  </section>`
}

function settingsStorage() {
  return `<section class="set-card glass" data-set-page="storage"><h3>Storage and history</h3>
    ${setRow('Kept songs', esc(cacheText()), '<button class="btn sm" data-action="clear-cache">Clear</button>', 'cacheText')}

    ${setRow('Delete all downloads', 'Removes every downloaded file. Your library and playlists stay.', '<button class="btn sm danger" data-action="delete-all-downloads">Delete downloads</button>')}
    ${setRow('Clear listening history', 'Forgets which songs you played. Songs, likes and playlists stay.', '<button class="btn sm danger" data-action="clear-history">Clear history</button>')}
    ${setRow('Clear search history', 'Removes the recent searches on the Search page.', '<button class="btn sm" data-action="clear-search-history">Clear searches</button>')}
  </section>`
}

function settingsLibrary() {
  return `<section class="set-card glass" data-set-page="library"><h3>Songs on this PC</h3>
    <p class="section-sub">Your Windows Music folder is always included. Songs appear under Library → Local.</p>
    ${settings.libraryFolders.map((f, i) => `<div class="folder-row">${icon('folder', 18)}<code>${esc(f)}</code><button class="icon-btn" data-action="remove-folder" data-idx="${i}" aria-label="Remove folder ${esc(f)}">${icon('x', 16)}</button></div>`).join('')}
    <div style="display:flex;gap:10px;margin:10px 0"><button class="btn sm" data-action="pick-folder">${icon('plus', 15)} Add folder…</button>
      <button class="btn sm" data-action="scan">${icon('search', 15)} Look for new songs</button>
      <button class="btn sm" data-action="open-music-folder">${icon('folder', 15)} Open music folder</button></div>
    <form id="addFolderForm" style="display:flex;gap:10px;margin-top:14px">
      <input id="folderInput" class="select" style="flex:1" type="text" placeholder="C:\\Music\\Hindi" aria-label="Folder path to add">
      <button class="btn sm" type="submit">Add folder</button></form>
    ${resetSectionFooter('library')}
  </section>`
}

function settingsTransfer() {
  return `<section class="set-card glass" data-set-page="transfer"><h3>Bring likes and playlists from your phone</h3>
    <div id="transferBox"></div>
  </section>`
}

/** Draws the transfer state and, while the QR code is up, keeps asking whether the phone has sent. */
function paintTransfer() {
  const box = $('#transferBox')
  window.clearTimeout(transferPoll)
  if (!box) { if (transfer.status === 'waiting') { void api.transferStop().catch(() => undefined); transfer = { status: 'idle' } } return }
  const start = (label: string) => `<button class="btn primary" data-action="transfer-start">${icon('device', 16)} ${label}</button>`
  if (transfer.status === 'waiting') {
    const n = transfer.qr.length
    const dots = transfer.qr.map((row, y) => [...row].map((c, x) => (c === '1' ? `M${x} ${y}h1v1h-1z` : '')).join('')).join('')
    box.innerHTML = `<div style="display:flex;gap:24px;flex-wrap:wrap;align-items:center">
      <svg class="qr" viewBox="-3 -3 ${n + 6} ${n + 6}" role="img" aria-label="QR code for the phone" shape-rendering="crispEdges"><rect x="-3" y="-3" width="${n + 6}" height="${n + 6}" fill="#fff"/><path d="${dots}" fill="#000"/></svg>
      <div style="flex:1;min-width:240px"><b>Scan this with the K4 Audio app</b>
        <p class="section-sub">On the phone: Settings → Phone transfer. Both devices must be on the same Wi-Fi.</p>
        <p class="section-sub">Likes and playlists are added to this library. Nothing is deleted. The code works once, until ${new Date(transfer.untilMs).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}.</p>
        <button class="btn" data-action="transfer-stop">Cancel</button></div></div>`
    transferPoll = window.setTimeout(async () => {
      const next = await api.transferState().catch(() => transfer)
      if (transfer.status !== 'waiting') return
      if (next.status !== 'waiting' && backendMode === 'tauri') { transfer = next; if (next.status === 'done') { libraryData = null; playlistsData = null } }
      paintTransfer()
    }, 1500)
    return
  }
  const text = transfer.status === 'done' ? `Received ${transfer.likes} likes, ${transfer.playlists} playlists and ${transfer.songs} songs.`
    : transfer.status === 'expired' ? 'The code has run out. Show a new one.'
    : transfer.status === 'noNetwork' ? 'This PC is not on a home network. Connect to the Wi-Fi your phone uses, then try again.'
    : 'Shows a QR code. Scan it with the K4 Audio app and your likes and playlists come to this PC.'
  box.innerHTML = `<p role="status">${esc(text)}</p>${start(transfer.status === 'idle' ? 'Show QR code' : 'Show a new code')}`
}
function updateLink() {
  return updateUrl ? ` <button class="btn sm" data-action="open-url" data-url="${esc(updateUrl)}">Open download page</button>` : ''
}

function paintUpdate() {
  const box = $('#updateResult')
  if (!box) return
  box.textContent = updateText
  if (updateUrl) box.insertAdjacentHTML('beforeend', updateLink())
}

function settingsAdvanced() {
  return `<section class="set-card glass" data-set-page="advanced"><h3>Songs not playing?</h3>
    <div class="ctl-row"><div class="ctl-text"><b>YouTube tool (yt-dlp)</b><p id="ytdlpResult">${esc(ytdlpText())}</p></div>
      <div class="lib-btns"><button class="btn sm" data-action="ytdlp-check">Check</button>
      <button class="btn sm" data-action="ytdlp-update">Update now</button></div></div>
    <div class="ctl-row"><div class="ctl-text"><b>Reset all settings</b><p>Return every setting above to its default.</p></div>
      <button class="btn sm danger" data-action="reset-open">Reset…</button></div>
    <div class="ctl-row"><div class="ctl-text"><b>App folders</b><p>Log files for a bug report, and where your data is kept.</p></div>
      <div class="lib-btns"><button class="btn sm" data-action="open-folder" data-logs="1">Open logs</button><button class="btn sm" data-action="open-folder">Open data</button></div></div>
    ${more('expert', 'For experts', `
    <div class="ctl-row"><div class="ctl-text"><b>External tools</b><p id="toolResult">${esc(toolsText || 'Check yt-dlp and libmpv used for full-song streams.')}</p></div>
      <button class="btn sm" data-action="check-tools">Check tools</button></div>
    <div class="ctl-row"><div class="ctl-text"><b>App paths & recent log</b><p id="advInfo">Where K4 Audio keeps its files, and what happened lately.</p></div>
      <button class="btn sm" data-action="load-adv">Load paths & log</button></div>
    <pre id="advLog" class="adv-log" hidden></pre>
    <div class="ctl-row"><div class="ctl-text"><b>Export settings</b><p>Saves all settings to a file.</p></div>
      <button class="btn sm" data-action="export-settings">Export…</button></div>
    <div class="ctl-row"><div class="ctl-text"><b>Import settings</b><p>Applies a file you exported before.</p></div>
      <label class="btn sm" for="setImportFile">Import…</label>
      <input id="setImportFile" type="file" accept="application/json,.json" class="sr-only" aria-label="Import settings JSON file"></div>
    `)}
  </section>`
}

function settingsAbout() {
  return `<section class="set-card glass" data-set-page="about"><h3>About</h3>
    <div class="creator-card">
      <div class="creator-banner" role="img" aria-label="A listening studio with headphones and an oscilloscope"></div>
      <div class="creator-body">
        <div class="creator-row">
          <img class="creator-avatar" src="${developer.avatar}" alt="" width="72" height="72" decoding="async">
          <div style="min-width:0">
            <div class="creator-name-row"><h4 style="margin:0;font-size:20px">${developer.name}</h4></div>
            <p style="margin:2px 0 0;color:var(--accent);font-weight:600;font-size:13.5px">${developer.role}</p>
            <p style="margin:2px 0 0;color:var(--sub);font-size:12.5px">@kartiklangwan</p>
          </div>
          <span class="spacer"></span>
          <span class="ver-pill">K4 Audio v<span data-version>${esc(versionText)}</span></span>
        </div>
        <p style="color:var(--sub);line-height:1.65;margin:12px 0 0">${developer.bio}</p>
        <div class="tech-badges">
          ${['Rust', 'Tauri 2', 'libmpv Engine', 'JioSaavn & YT', 'GPL-3.0'].map((t) => `<span>${esc(t)}</span>`).join('')}
        </div>
        <div style="display:flex;gap:10px;flex-wrap:wrap;margin-top:16px">
          <button class="btn sm primary" data-action="update-check">${icon('zap', 14)} Check for updates</button>
          ${developerLinks('about')}
          <a class="btn sm" href="https://k4audio.vercel.app" target="_blank" rel="noopener noreferrer">${icon('link', 14)} App website</a>
          <a class="btn sm" href="https://github.com/KartikLangwan/K4Audio" target="_blank" rel="noopener noreferrer">App source</a>
        </div>
        <h4 style="margin:22px 0 4px">Keyboard shortcuts</h4>${shortcutsTable()}
        <p class="section-sub" id="updateResult" role="status" style="margin-top:14px">${esc(updateText)}${updateLink()}</p>
        <p class="section-sub" id="toolResult2" style="margin-top:14px">${esc(toolsText)}</p>
      </div>
    </div>
  </section>`
}

function screenSettings(page: string) {
  const open = setGroup(normalizeSetPage(page))
  const groups = [...new Set(SET_PAGES.map((p) => p.group))]
  return `<h2 class="screen-title">Settings</h2>
    <div class="set-layout">
      <nav class="set-side" aria-label="Settings pages">
        <div class="set-search">
          <input id="setSearch" type="search" placeholder="Find a setting" aria-label="Search settings" autocomplete="off" spellcheck="false">
          <div id="setSearchResults" class="set-results" role="listbox" aria-label="Settings search results"></div>
        </div>
        <select class="set-page-picker" id="setPagePicker" aria-label="Settings page">${groups.map((g) => `<optgroup label="${g}">${SET_PAGES.filter((p) => p.group === g).map((p) => `<option value="${p.id}" ${open === p ? 'selected' : ''}>${p.label}</option>`).join('')}</optgroup>`).join('')}</select>
        <div class="set-page-links">${groups.map((g) => `<h4>${g}</h4>${SET_PAGES.filter((p) => p.group === g).map((p) => `<button class="set-nav-btn ${open === p ? 'active' : ''}" data-action="nav" data-hash="#/settings/${p.id}" ${open === p ? 'aria-current="page"' : ''}>${icon(p.ic, 19)}<b>${p.label}</b></button>`).join('')}`).join('')}</div>
      </nav>
      <div class="set-main">${open.draw()}</div>
    </div>`
}

function renderSetSearch(q: string) {
  const host = $('#setSearchResults'); if (!host) return
  const needle = q.trim().toLowerCase()
  if (!needle) { host.innerHTML = ''; return }
  const hits = SET_INDEX.filter((s) => `${s.label} ${s.hint} ${s.kw} ${s.page}`.toLowerCase().includes(needle)).slice(0, 8)
  const pageLabel = (id: string) => setGroup(id).label
  host.innerHTML = hits.length
    ? hits.map((s) => `<button class="set-hit" role="option" data-action="set-jump" data-page="${s.page}"><b>${esc(s.label)}</b><small>${esc(pageLabel(s.page))} · ${esc(s.hint)}</small></button>`).join('')
    : '<p class="section-sub" style="padding:8px 10px">No settings match.</p>'
}

/* --------------------------------------------------------------- routing/render */
async function currentScreenHTML(): Promise<string> {
  route = parseHash()
  switch (route.name) {
    case 'home': return screenHome()
    case 'discover': return screenDiscover()
    case 'search': return screenSearch()
    case 'library': return screenLibrary()
    case 'playlists': return screenPlaylists()
    case 'playlist': return screenPlaylist(route.param ?? '')
    case 'page': return screenPage(route.param ?? '', route.query.get('p') ?? '')
    case 'queue': return screenQueue()
    case 'now-playing': return ''
    case 'settings': {
      const page = route.param ?? 'appearance'
      if (page === 'backup') {
        libraryRestoreStatus = await api.libraryRestoreStatus().catch(() => libraryRestoreStatus)
      }
      return screenSettings(page)
    }
    case 'favorites': case 'downloads': case 'history': case 'top': case 'local': return screenBuiltin(route.name)
    default: return screenHome()
  }
}

/** Redrawing the whole window for every click reloaded every cover and blur layer (that was the lag).
 *  Now the frame stays and only the parts whose HTML really changed are replaced. */
const SHELL_PARTS = ['.side-nav', '.bottom-nav', '.side-lib', '.playerbar', '#sidePanels', '#fpHost'] as const
const shellCache = new Map<string, string>()
function paintShell() {
  const tpl = document.createElement('template')
  tpl.innerHTML = shellHTML('')
  const shell = $('.shell')
  if (!shell) {
    $('#app')!.replaceChildren(tpl.content)
    shellCache.clear()
    for (const part of SHELL_PARTS) shellCache.set(part, shellSig(part, $(part)))
    return
  }
  for (const part of SHELL_PARTS) {
    const next = tpl.content.querySelector<HTMLElement>(part), now = $(part)
    if (!next || !now) continue
    const sig = shellSig(part, next)
    if (shellCache.get(part) === sig) continue
    shellCache.set(part, sig)
    now.replaceWith(next)
  }
  paintCollapsed()
  $('.home-btn', shell)?.classList.toggle('active', route.name === 'home')
  $('#main')?.classList.toggle('has-qpanel', queuePanelOn || lyricsPanelOn)
  const box = $('#topSearch') as HTMLInputElement | null
  if (box && document.activeElement !== box) box.value = route.name === 'search' ? route.query.get('q') ?? '' : ''
  closeMenus()
}
/** updatePlayerUI keeps the player current by itself: it is only rebuilt when its buttons change. */
function shellSig(part: string, el: HTMLElement | null): string {
  if (part === '.playerbar') return `${!!player?.track}|${player?.track?.id ?? ''}|${lyricsPanelOn}|${queuePanelOn}`
  return el?.outerHTML.replace(/ enter"/, '"') ?? ''
}

let renderSeq = 0
let lastPath = ''
/** Page on screen, so the full player only slides in when it opens. */
let paintedPath = ''
async function render() {
  const seq = ++renderSeq
  route = parseHash()
  if (route.name === 'search') {
    const q = route.query.get('q') ?? ''
    topSearchValue = q
    selectSearchQuery(q)
  }
  clearVirtual()
  // Preserve scroll (screen + virtual lists) across the rebuild below;
  // library://changed re-renders used to dump the user back at the top.
  const prevScreen = $('#screen')
  // Only when the same page is drawn again; another page starts at its top.
  const path = `${route.name}/${route.param ?? ''}`
  const before = lastPath
  const screenScroll = path === lastPath ? prevScreen?.scrollTop ?? 0 : 0
  lastPath = path
  const vScroll = new Map($$('.vlist').map((e) => [e.id, e.scrollTop]))
  const menuScroll = $('.set-page-links')?.scrollTop ?? 0
  // Preserve focus across re-renders: by id (search boxes), else by
  // data-action signature (nav/settings buttons), else fall back to <main>.
  const active = document.activeElement as HTMLElement | null
  const focusId = active?.id || ''
  const focusSig = active?.dataset.action
    ? [active.dataset.action, active.dataset.id ?? '', active.dataset.key ?? '', active.dataset.hash ?? '', active.dataset.tab ?? '', active.dataset.mode ?? '', active.dataset.ctx ?? '', active.dataset.idx ?? ''].join('|')
    : ''
  const hadFocusInApp = !!active && !!$('#app')?.contains(active)
  const sel = active instanceof HTMLInputElement ? active.selectionStart : null

  paintShell()
  updateFullPlayerClock()
  // The sidebar always lists the playlists, also right after one was changed somewhere.
  if (!playlistsData) void api.getPlaylists().then((p) => { playlistsData ??= p; paintShell() }).catch(() => undefined)
  paintedPath = `${route.name}/${route.param ?? ''}`
  // The old page stays until the new one is ready; only a slow one shows a loading note.
  const slow = window.setTimeout(() => { const el = $('#screen'); if (seq === renderSeq && el && path !== before) { el.innerHTML = loadingHTML('Loading'); el.scrollTop = 0 } }, 250)
  const html = await currentScreenHTML().finally(() => window.clearTimeout(slow)).catch((e) => `<div class="empty"><h3>Something went wrong</h3><p>${esc(errMsg(e))}</p></div>`)
  if (seq !== renderSeq) return // a newer render superseded this one while it awaited
  const screen = $('#screen')
  if (screen) {
    screen.innerHTML = html
    screen.dataset.fill = isFillScreen() ? 'true' : ''
    screen.classList.toggle('entering', Boolean(html && path !== before && document.documentElement.dataset.motion !== 'reduced'))
  }
  // Mount virtual lists + after-render async work.
  const lib = $('#libVList')
  if (lib && libraryData) mountVirtual(lib, sortedLibrary(), 'library')
  mountSearchVirtual()
  const pl = $('#plVList')
  if (pl && route.param) {
    const id = route.param
    void loadPlaylist(id).then((p) => { if (p && pl.isConnected) mountVirtual(pl, p.tracks, `playlist:${id}`, /^\d+$/.test(id) || id.startsWith('custom-') ? id : '') })
  }
  const builtin = $('#builtinVList')
  if (builtin) mountVirtual(builtin, builtinTracks, `builtin:${route.name}`)
  const pageList = $('#pageVList')
  if (pageList && pageData?.page) mountVirtual(pageList, pageData.page.tracks, 'page')
  if (lyricsWanted()) { if (lyrics?.id === player?.track?.id) { lastLine = -2; followLyrics() } else void loadLyrics() }
  if (route.name === 'now-playing' && fpView === 'list') { if (fpTab === 'recent') void loadRecent(); else $('#fpList .now')?.scrollIntoView({ block: 'center' }) }
  if (route.name === 'settings' && ['transfer', 'storage'].includes(normalizeSetPage(route.param ?? ''))) {
    paintTransfer()
    void api.cacheStats().then((c) => { cacheInfo = c; const el = $('#cacheText'); if (el) el.textContent = cacheText() }).catch(() => undefined)
  }
  if (route.name === 'settings' && setGroup(normalizeSetPage(route.param ?? '')).id === 'system') void loadStartup()
  if (route.name === 'search') {
    if (!parseLink(searchState.q)) void loadSearchTab()
    else if (!searchState.link && !searchState.error) void runSearch(searchState.q, false)
  }
  document.title = `K4 Audio — ${route.name === 'home' ? 'Home' : route.name.replace(/-/g, ' ')}`
  if (screen) screen.scrollTop = screenScroll
  const menu = $('.set-page-links')
  if (menu) {
    menu.scrollTop = menuScroll
    const activePage = $('.set-nav-btn.active', menu)
    if (activePage?.offsetHeight) {
      const bounds = menu.getBoundingClientRect(), button = activePage.getBoundingClientRect()
      if (button.top < bounds.top) menu.scrollTop += (button.top - bounds.top) / (settings.uiScale / 100)
      else if (button.bottom > bounds.bottom) menu.scrollTop += (button.bottom - bounds.bottom) / (settings.uiScale / 100)
    }
  }
  const section = route.name === 'settings' && path !== before ? $(`[data-set-page="${CSS.escape(normalizeSetPage(route.param ?? ''))}"]`) : null
  if (section?.previousElementSibling) section.scrollIntoView({ block: 'start' })
  for (const e of $$('.vlist')) {
    const st = vScroll.get(e.id)
    if (st) { e.scrollTop = st; e.dispatchEvent(new Event('scroll')) }
  }
  updatePlayerUI(player)
  let restored = false
  if (focusId) {
    const el = document.getElementById(focusId)
    if (el) { el.focus(); restored = true; if (sel !== null && el instanceof HTMLInputElement) try { el.setSelectionRange(sel, sel) } catch { /* type=search quirk */ } }
  }
  if (!restored && focusSig) {
    const [a, fid, fkey, fhash, ftab, fmode, fctx, fidx] = focusSig.split('|')
    const el = $$('#app [data-action]').find((e) => e.dataset.action === a && (e.dataset.id ?? '') === fid && (e.dataset.key ?? '') === fkey && (e.dataset.hash ?? '') === fhash && (e.dataset.tab ?? '') === ftab && (e.dataset.mode ?? '') === fmode && (e.dataset.ctx ?? '') === fctx && (e.dataset.idx ?? '') === fidx)
    if (el) { el.focus({ preventScroll: true }); restored = true }
  }
  if (!restored && hadFocusInApp) $('#main')?.focus()
  if (route.name === 'settings' && pendingSetHighlight) {
    const page = pendingSetHighlight; pendingSetHighlight = ''
    const card = $(`[data-set-page="${CSS.escape(page)}"]`)
    if (card) {
      card.classList.add('flash')
      $$('details.more', card).forEach((d) => { (d as HTMLDetailsElement).open = true })
      const reduced = settings.reduceMotion || matchMedia('(prefers-reduced-motion: reduce)').matches
      card.scrollIntoView({ block: 'start', behavior: reduced ? 'auto' : 'smooth' })
      window.setTimeout(() => card.classList.remove('flash'), 2000)
    }
  }
}

/* --------------------------------------------------------------- player UI sync */
let refreshTimer: number | undefined
let lastLine = -1
let sleepAt: number | null = null
let lastPlayerSig = ''
function rangeFill(input: HTMLInputElement, pct: number) { input.style.setProperty('--fill', `${Number.isFinite(pct) ? Math.max(0, Math.min(100, pct)) : 0}%`) }

function updatePlayerUI(s: PlayerState | null) {
  const root = document.documentElement
  if (!s) return
  // A song no source could play must say so, not just stop.
  if (s.error && s.error !== player?.error) toast(`Could not play “${s.track?.title ?? 'this song'}”: ${s.error}`)
  if (s.waitingForNetwork && !player?.waitingForNetwork) toast('No internet connection. The song goes on when it is back.')
  const previous = player
  player = s
  const t = s.track
  const trackChanged = t?.id !== previous?.track?.id
  const buffering = s.buffering && s.playing ? 'true' : ''
  if (root.dataset.buffering !== buffering) root.dataset.buffering = buffering
  if ((s.sleepAtMs ?? null) !== sleepAt) {
    sleepAt = s.sleepAtMs ?? null
    if (!sleepAt) sleepMinutes = null
    $$('[data-sleep-chip]').forEach((e) => { e.hidden = !sleepAt; e.textContent = sleepAt ? `Sleep ${new Date(sleepAt).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}` : '' })
  }
  if (Boolean(t) !== Boolean(previous?.track)) {
    const bar = $('.playerbar')
    if (bar) bar.innerHTML = playerBarHTML()
    const full = $('#fpHost')
    if (full && route.name === 'now-playing') full.innerHTML = fullPlayerHTML(false)
    updateFullPlayerClock()
  }
  if (t && (trackChanged || t.artwork !== previous?.track?.artwork)) {
    root.style.setProperty('--tint', String(t.hue))
    paintArtAccent(t)
    paintBackdrop()
    if (trackChanged) {
      // A queue restored at start arrives before the library: ask for its heart instead of guessing.
      if (t.liked === undefined) { const id = t.id; void api.isLiked(id).then((on) => { if (on && player?.track?.id === id) markLiked(id, true) }) }
      lastLine = -1
      abLoop = { a: null, b: null }; paintAb()
      if (lyricsWanted()) void loadLyrics()
    }
    $$('[data-pb="title"]').forEach((e) => { e.textContent = t.title })
    $$('[data-pb="artist"]').forEach((e) => { e.textContent = t.artist })
    $$('.np-title').forEach((e) => { e.textContent = t.title })
    $$('.np-artist').forEach((e) => { e.textContent = bySub(t) })
    $$('.fp-bg').forEach((e) => { e.style.backgroundImage = t.artwork ? cssUrl(sizedArtwork(t.artwork, 120)) : '' })
    $$('.fp-heart').forEach((e) => { e.dataset.id = t.id })
    // Swap covers (mini disc + full screen) for the new track.
    const mk = (html: string) => { const d = document.createElement('div'); d.innerHTML = html; return d.firstElementChild }
    $$('.pb-left .disc .disc-art').forEach((c) => { c.outerHTML = discArtwork(t) })
    $$('.fp-cover').forEach((c) => { const f = mk(coverHTML(t, 'fp-cover')); if (f) c.replaceWith(f) })
    const likeBtns = $$('[data-action="like"]')
    likeBtns.forEach((b) => {
      if (b.dataset.id === t.id) { b.classList.toggle('liked', !!t.liked); b.setAttribute('aria-pressed', String(!!t.liked)) }
    })
    // UI-AUDIT C6: move the .now row highlight without waiting for a render.
    $$('.trow.now').forEach((r) => r.classList.remove('now'))
    $$(`[data-action="play-track"][data-id="${CSS.escape(t.id)}"]`).forEach((b) => b.closest('.trow')?.classList.add('now'))
  }
  if (t && (trackChanged || (s.playing && !previous?.playing))) {
    const live = $('#npLive')
    if (live) live.textContent = `Now playing: ${t.title} by ${t.artist}`
  }
  followLyrics()
  const dur = s.duration || t?.duration || 0
  // Position ticks arrive ~5x/s; only touch the DOM when something visible
  // actually changed (whole-second position, play state, shuffle/repeat/vol).
  const sig = [t?.id ?? '', Math.floor(s.position), Math.round(dur), s.playing, s.shuffle, s.repeat, s.muted, Math.round(s.volume * 100)].join('|')
  if (sig === lastPlayerSig) return
  lastPlayerSig = sig
  // Disc progress ring (NowPlayingBar DiscCover).
  $$('.pb-left .disc').forEach((d) => {
    const p = dur ? Math.min(100, (s.position / dur) * 100) : 0
    d.style.setProperty('--pct', p.toFixed(1))
  })
  $$('[data-pb="dur"]').forEach((e) => { e.textContent = fmt(dur) })
  $$('[data-pb="pos"]').forEach((e) => { e.textContent = fmt(s.position) })
  $$('[data-pb="left"]').forEach((e) => { e.textContent = `-${fmt(Math.max(0, dur - s.position))}` })
  root.dataset.playing = String(s.playing)
  $$('.seek-input').forEach((el) => {
    const input = el as HTMLInputElement
    if (heldRange !== input) { input.max = String(Math.max(1, Math.round(dur))); input.value = String(Math.round(s.position)) }
    rangeFill(input, dur ? (Number(input.value) / dur) * 100 : 0)
  })
  $$('.vol-input').forEach((el) => {
    const input = el as HTMLInputElement
    if (heldRange !== input) input.value = String(s.muted ? 0 : Math.round(s.volume * 100))
    rangeFill(input, Number(input.value))
  })
  $$('[data-action="toggle-play"]').forEach((b) => {
    const label = s.playing ? 'Pause' : 'Play'
    if (b.getAttribute('aria-label') !== label) {
      b.setAttribute('aria-label', label)
      b.innerHTML = icon(s.playing ? 'pause' : 'playT', b.classList.contains('fp-play') ? 42 : 20)
    }
  })
  $$('[data-action="mute"]').forEach((b) => { b.style.opacity = s.muted ? '.4' : ''; b.setAttribute('aria-label', s.muted ? 'Unmute' : 'Mute') })
  $$('[data-action="shuffle"]').forEach((b) => { b.classList.toggle('active', s.shuffle); b.setAttribute('aria-pressed', String(s.shuffle)) })
  $$('[data-action="repeat"]').forEach((b) => {
    b.classList.toggle('active', s.repeat !== 'off')
    const label = `Repeat: ${s.repeat}`
    if (b.getAttribute('aria-label') !== label) {
      b.setAttribute('aria-label', label)
      b.innerHTML = icon(s.repeat === 'one' ? 'repeat1' : s.repeat === 'all' ? 'repeatAll' : 'repeat', 20)
    }
  })
}

/* --------------------------------------------------------------- queue contexts */
async function queueForCtx(ctx: string): Promise<Track[]> {
  if (ctx === 'library') { libraryData ??= await api.getLibrary().catch(() => null); return sortedLibrary() }
  if (ctx === 'search') return searchState.results?.tracks ?? searchState.link?.tracks ?? []
  if (ctx === 'search-videos') return searchState.videos ?? []
  if (ctx === 'home-quick') return homeFeed?.picks.length ? homeFeed.picks : homeData?.quickPicks ?? []
  if (ctx === 'home-recent') return homeFeed?.recent ?? []
  if (ctx === 'home-new') return newHomeSongs
  if (ctx === 'trending') return trendingTracks()
  if (ctx === 'page') return pageData?.page ? [...pageData.page.tracks, ...pageData.page.shelves.flatMap((s) => s.tracks)] : []
  if (ctx === 'home-trending') return homeData?.trending ?? []
  if (ctx === 'queuectx') return player?.queue ?? []
  if (ctx.startsWith('builtin:')) return builtinTracks
  if (ctx.startsWith('playlist:')) { const p = await loadPlaylist(ctx.slice(9)); return p?.tracks ?? [] }
  return []
}

async function playTrackById(id: string, ctx: string) {
  try {
    const q = await queueForCtx(ctx)
    const track = q.find((t) => t.id === id) ?? libraryData?.find((t) => t.id === id) ?? homeData?.quickPicks.find((t) => t.id === id)
    if (!track) { toast('Track unavailable'); return }
    // As on Android: a song picked from search or a feed starts its own radio, so the queue follows
    // its mood. A song from an album, playlist or the library plays that list.
    const feed = ['search', 'search-videos', 'home-quick', 'home-recent', 'home-new', 'home-trending', 'trending'].includes(ctx)
      || (ctx === 'page' && pageData?.page && !['album', 'playlist'].includes(pageData.page.kind))
    if (feed) await api.playRadio(track)
    else await api.playTrack(track, q.length ? q : undefined)
  } catch (e) { toast(`Could not play: ${errMsg(e)}`) }
}

function findTrackById(id: string): Track | undefined {
  if (player?.track?.id === id) return player.track
  return player?.queue.find((t) => t.id === id)
    ?? (homeFeed ? [...homeFeed.picks, ...homeFeed.recent] : []).find((t) => t.id === id)
    ?? pageData?.page?.tracks.find((t) => t.id === id)
    ?? pageData?.page?.shelves.flatMap((s) => s.tracks).find((t) => t.id === id)
    ?? exploreData?.flatMap((s) => s.tracks).find((t) => t.id === id)
    ?? searchState.videos?.find((t) => t.id === id)
    ?? builtinTracks.find((t) => t.id === id)
    ?? libraryData?.find((t) => t.id === id)
    ?? homeData?.quickPicks.find((t) => t.id === id)
    ?? homeData?.trending.find((t) => t.id === id)
    ?? searchState.results?.tracks.find((t) => t.id === id)
    ?? searchState.link?.tracks.find((t) => t.id === id)
    ?? playlistsData?.flatMap((p) => p.tracks).find((t) => t.id === id)
}

function eachKnownTrack(id: string, fn: (t: Track) => void) {
  const seen = new Set<Track>()
  const visit = (arr?: Track[] | null) => arr?.forEach((t) => { if (t.id === id && !seen.has(t)) { fn(t); seen.add(t) } })
  visit(libraryData); visit(homeData?.quickPicks); visit(homeData?.trending)
  playlistsData?.forEach((p) => visit(p.tracks))
  visit(homeFeed?.picks); visit(homeFeed?.recent); visit(newHomeSongs); visit(pageData?.page?.tracks); visit(searchState.videos); visit(builtinTracks)
  exploreData?.forEach((s) => visit(s.tracks)); pageData?.page?.shelves.forEach((s) => visit(s.tracks))
  visit(searchState.results?.tracks); visit(searchState.link?.tracks); visit(player?.queue)
  if (player?.track?.id === id && !seen.has(player.track)) fn(player.track)
}

function markLiked(id: string, liked: boolean) {
  eachKnownTrack(id, (t) => { t.liked = liked })
  $$(`[data-action="like"][data-id="${CSS.escape(id)}"]`).forEach((b) => {
    b.classList.toggle('liked', liked); b.setAttribute('aria-pressed', String(liked))
  })
}

function markDownloadedUI(id: string, downloaded = true) {
  eachKnownTrack(id, (t) => { t.downloaded = downloaded })
}

// In-flight guard: a second click/keypress for the same action+target while
// the first is still awaiting must not fire a duplicate (wrong-row) command.
const inflight = new Set<string>()
function once(key: string): boolean {
  if (inflight.has(key)) return false
  inflight.add(key)
  return true
}
function doneOnce(key: string) { inflight.delete(key) }

/* ------------------------------------------------------------- playlist import */
let importStop = false
let importing = false
function openImport() {
  if (!importing) { const s = $('#importStatus'); if (s) s.textContent = '' }
  openDlg('#dlgImport')
  $('#importText')?.focus()
}
/** One CSV line, with "quoted, fields" and doubled quotes. */
function csvCells(line: string, sep: string): string[] {
  const out: string[] = []
  let cell = '', quoted = false
  for (let i = 0; i < line.length; i++) {
    const ch = line[i]
    if (quoted) { if (ch !== '"') cell += ch; else if (line[i + 1] === '"') { cell += '"'; i++ } else quoted = false }
    else if (ch === '"') quoted = true
    else if (ch === sep) { out.push(cell); cell = '' } else cell += ch
  }
  return [...out, cell].map((c) => c.trim())
}
/** Links and songs in pasted text or a file: CSV exports (Exportify, TuneMyMusic…), M3U lists, plain lines. */
function parseImport(text: string): { links: string[]; songs: WantedSong[] } {
  const lines = text.replace(/^\uFEFF/, '').split(/\r?\n/).map((l) => l.trim()).filter(Boolean)
  const links: string[] = [], songs: WantedSong[] = []
  const sep = [',', ';', '\t'].find((c) => csvCells(lines[0] ?? '', c).length > 1) ?? ','
  const head = csvCells(lines[0] ?? '', sep).map((h) => h.toLowerCase())
  const col = (...names: string[]) => head.findIndex((h) => names.some((n) => h === n || h.startsWith(`${n} `) || h.startsWith(`${n}(`)))
  const ti = col('track name', 'title', 'song', 'track', 'name'), ar = col('artist name', 'artist', 'artists')
  if (ti >= 0 && ar >= 0 && ti !== ar) {
    const du = col('duration', 'track duration')
    for (const line of lines.slice(1)) {
      const c = csvCells(line, sep)
      const n = Number(c[du])
      const ms = du < 0 || !c[du] ? 0 : c[du].includes(':') ? c[du].split(':').reduce((a, x) => a * 60 + Number(x), 0) * 1000 : n > 10_000 ? n : n * 1000
      if (c[ti]) songs.push({ title: c[ti], artist: (c[ar] ?? '').replace(/;/g, ', '), durationMs: ms > 0 && Number.isFinite(ms) ? Math.round(ms) : null })
    }
    return { links, songs }
  }
  for (const line of lines) {
    const ext = /^#EXTINF:\s*-?\d+[^,]*,(.+)$/i.exec(line)
    if (ext) { songs.push({ title: ext[1].trim(), artist: '', durationMs: null }); continue }
    if (line.startsWith('#')) continue
    if (parseLink(line)) { links.push(line); continue }
    if (/^[a-z]+:\/\//i.test(line) || /\.(mp3|m4a|flac|ogg|opus|wav)$/i.test(line)) continue
    songs.push({ title: line.replace(/^\d{1,4}[.)]\s+/, ''), artist: '', durationMs: null })
  }
  return { links, songs }
}
/** Songs the last import could not find; they can be looked for again or chosen by hand. */
let importMissing: WantedSong[] = []
let importInto: string | null = null
let matchChoices: Track[] = []
let matchAt = -1
const wantedName = (w: WantedSong) => [w.artist, w.title].filter(Boolean).join(' - ')
function paintMissing() {
  const box = $('#importMissing'); if (!box) return
  box.innerHTML = !importMissing.length ? '' : `<div class="miss-head"><b>${importMissing.length} not found</b><button class="btn sm" data-action="import-retry">Try all again</button></div>
    ${importMissing.slice(0, 200).map((w, i) => `<div class="miss-row"><span>${esc(wantedName(w))}</span><button class="btn sm" data-action="import-review" data-idx="${i}">Choose…</button></div>`).join('')}`
}
async function addImported(tracks: Track[]) {
  if (importInto) await api.addTracksToPlaylist(importInto, tracks)
  else importInto = (await api.createPlaylist(($('#importName') as HTMLInputElement).value.trim() || 'Imported songs', tracks)).id
  playlistsData = null; void render()
}
async function retryMissing() {
  if (!once('import-retry')) return
  try {
    const wanted = [...importMissing], found: Track[] = [], left: WantedSong[] = []
    for (let i = 0; i < wanted.length; i += 20) {
      const part = wanted.slice(i, i + 20)
      ;(await api.matchSongs(part)).forEach((t, k) => { if (t) found.push(t); else left.push(part[k]) })
    }
    if (found.length) await addImported(found)
    importMissing = left; paintMissing()
    toast(found.length ? `Found ${found.length} more` : 'Still not found')
  } catch (e) { toast(errMsg(e)) } finally { doneOnce('import-retry') }
}
async function reviewMissing(i: number) {
  const w = importMissing[i]; if (!w) return
  matchAt = i; matchChoices = []
  $('#matchFor')!.textContent = wantedName(w) + (w.durationMs ? ` (${fmt(w.durationMs / 1000)})` : '')
  $('#matchList')!.innerHTML = '<p class="section-sub">Looking for songs…</p>'
  openDlg('#dlgMatch')
  const hits = (await api.search(`${w.title} ${w.artist}`.trim()).catch(() => null))?.tracks ?? []
  if (matchAt !== i) return
  matchChoices = hits.slice(0, 12)
  $('#matchList')!.innerHTML = matchChoices.map((t, k) => `<button class="match-row" data-action="import-choose" data-idx="${k}">${coverHTML(t)}<span><b>${esc(t.title)}</b><small>${esc(t.artist)}${t.duration ? ` • ${fmt(t.duration)}` : ''}</small></span></button>`).join('') || '<p class="section-sub">Nothing found for this song.</p>'
}
function chooseMatch(k: number) {
  const t = matchChoices[k]; if (!t) return
  ;($('#dlgMatch') as HTMLDialogElement).close()
  void safe(async () => { await addImported([t]); importMissing.splice(matchAt, 1); matchAt = -1; paintMissing(); toast(`Added “${t.title}”`) })
}
async function runImport() {
  const box = $('#importText') as HTMLTextAreaElement, nameBox = $('#importName') as HTMLInputElement
  const status = $('#importStatus')!, bar = $('#importBar') as HTMLProgressElement
  const { links, songs } = parseImport(box.value)
  if (!links.length && !songs.length) { status.textContent = 'Paste a link or some song names first.'; return }
  if (importing) return
  importing = true; importStop = false
  const busy = (on: boolean) => { $('#importGo')!.hidden = on; $('#importStop')!.hidden = !on; bar.hidden = !on; $('#importClose')!.textContent = on ? 'Hide' : 'Close' }
  busy(true)
  const sets: Array<{ name: string; tracks: Track[] }> = []
  const missing: string[] = [], notes: string[] = []
  importMissing = []
  const total = links.length * 25 + songs.length
  let done = 0
  const step = (n: number, text: string) => { done += n; bar.value = Math.round((done / total) * 100); status.textContent = text }
  try {
    for (const link of links) {
      if (importStop) break
      step(0, `Reading playlist ${links.indexOf(link) + 1} of ${links.length}…`)
      const r = await api.resolveLink(link).catch(() => null)
      if (r?.tracks.length) {
        sets.push({ name: r.title || 'Imported playlist', tracks: r.tracks })
        if (r.kind === 'spotify' && r.type === 'playlist' && r.tracks.length >= 100) notes.push(`Spotify only shows the first ${r.tracks.length} songs of “${r.title}”. For the rest, export the playlist to a CSV file (for example with Exportify) and choose that file here.`)
      } else missing.push(link)
      step(25, status.textContent ?? '')
    }
    const found: Track[] = []
    for (let i = 0; i < songs.length && !importStop; i += 20) {
      const batch = songs.slice(i, i + 20)
      step(0, `Finding songs: ${i} of ${songs.length}…`)
      const hits = await api.matchSongs(batch)
      hits.forEach((t, k) => { if (t) found.push(t); else importMissing.push(batch[k]) })
      step(batch.length, status.textContent ?? '')
    }
    if (found.length) sets.push({ name: nameBox.value.trim() || 'Imported songs', tracks: found })
    const merged = ($('#importOne') as HTMLInputElement).checked && sets.length > 1
      ? [{ name: nameBox.value.trim() || 'Imported playlist', tracks: sets.flatMap((s) => s.tracks) }] : sets
    if (merged.length === 1 && nameBox.value.trim()) merged[0].name = nameBox.value.trim()
    let count = 0
    importInto = null
    for (const s of merged) {
      const unique = [...new Map(s.tracks.map((t) => [t.id, t])).values()]
      importInto = (await api.createPlaylist(s.name, unique)).id
      count += unique.length
    }
    playlistsData = null
    status.innerHTML = `<b>${count ? `Added ${count} songs in ${merged.length} playlist${merged.length === 1 ? '' : 's'}.` : 'Nothing was added.'}</b>${importStop ? ' Stopped early.' : ''}
      ${notes.map((n) => `<p>${esc(n)}</p>`).join('')}
      ${missing.length ? `<p>Could not read: ${missing.map(esc).join(', ')}</p>` : ''}<div id="importMissing"></div>`
    paintMissing()
    if (count) { box.value = ''; nameBox.value = ''; toast(`Imported ${count} songs`); playlistsData = await api.getPlaylists().catch(() => null); void render() }
  } catch (e) { status.textContent = `Import failed: ${errMsg(e)}` }
  finally { importing = false; busy(false) }
}

/* Row overflow menu: one fixed panel reused for every row (no per-row DOM).
   Items mirror SongActions.kt: Start radio, Play next, Enqueue, Like,
   Add to playlist, Download / Cancel / Remove, Go to album, More from artist,
   Copy link. Backend-gap items stay visible but disabled ("Not available yet"). */
function closeRowMenu(refocus = false) {
  const m = $('#rowMenu'); if (!m || m.hidden) return
  m.hidden = true; m.innerHTML = ''
  if (refocus) menuAnchor?.focus()
  menuAnchor = null
}
let menuAnchor: HTMLElement | null = null
let menuPlaylistCtx: { id: string; index: number } | null = null
function songMenuHTML(t: Track): string {
  const items: string[] = []
  if (isVideoId(t.id)) items.push(`<button class="row-menu-item" role="menuitem" data-action="menu-radio" data-id="${esc(t.id)}">Start radio</button>`)
  items.push(`<button class="row-menu-item" role="menuitem" data-action="menu-insert" data-id="${esc(t.id)}">Play next</button>`)
  items.push(`<button class="row-menu-item" role="menuitem" data-action="menu-queue" data-id="${esc(t.id)}">Add to queue</button>`)
  items.push(`<button class="row-menu-item" role="menuitem" data-action="like" data-id="${esc(t.id)}">${t.liked ? 'Remove from Favorites' : 'Add to Favorites'}</button>`)
  items.push(`<button class="row-menu-item" role="menuitem" data-action="menu-addto" data-id="${esc(t.id)}" aria-expanded="false">Add to playlist…</button>`)
  if (!t.id.startsWith('local:')) {
    if (downloadMap.has(t.id)) items.push(`<button class="row-menu-item" role="menuitem" data-action="menu-dl-cancel" data-id="${esc(t.id)}">Cancel download</button>`)
    else if (t.downloaded) items.push(`<button class="row-menu-item" role="menuitem" data-action="menu-dl-remove" data-id="${esc(t.id)}">Remove download</button>`)
    else items.push(`<button class="row-menu-item" role="menuitem" data-action="download" data-id="${esc(t.id)}">Download</button>`)
  }
  if (t.albumId) items.push(`<button class="row-menu-item" role="menuitem" data-action="open-page" data-id="${esc(t.albumId)}">Go to album</button>`)
  const artistId = t.artistIds?.[0]
  if (artistId) items.push(`<button class="row-menu-item" role="menuitem" data-action="open-page" data-id="${esc(artistId)}">More from ${esc(t.artistNames?.[0] || t.artist)}</button>`)
  items.push(`<button class="row-menu-item" role="menuitem" data-action="menu-share" data-id="${esc(t.id)}">Share song…</button>`)
  return items.join('')
}
function openRepeatOptions() {
  const buttons = $$('#dlgRepeat [data-mode]')
  for (const button of buttons) button.setAttribute('aria-pressed', String(button.dataset.mode === (player?.repeat ?? 'off')))
  openDlg('#dlgRepeat')
  buttons.find((button) => button.getAttribute('aria-pressed') === 'true')?.focus()
}

let shareData: ShareData | null = null
function openShare(track: Track) {
  const text = [track.title, track.artist].filter(Boolean).join(' — ')
  const spotify = /^spotify:([a-zA-Z0-9]{22})$/.exec(track.id)
  const url = isVideoId(track.id) ? `https://music.youtube.com/watch?v=${track.id}`
    : spotify ? `https://open.spotify.com/track/${spotify[1]}` : undefined
  shareData = url ? { title: track.title, text, url } : { title: track.title, text }
  $('#shareSong')!.textContent = text
  const input = $('#shareText') as HTMLInputElement
  input.value = url ?? text
  $('[data-action="share-native"]')!.hidden = typeof navigator.share !== 'function'
  openDlg('#dlgShare')
  input.select()
}

async function copyShare() {
  const input = $('#shareText') as HTMLInputElement
  try {
    await navigator.clipboard.writeText(input.value)
    toast(shareData?.url ? 'Song link copied' : 'Song details copied')
  } catch {
    input.focus()
    input.select()
    toast('Press Ctrl+C to copy the selected text')
  }
}

function addToListHTML(t: Track) {
  const pls = (playlistsData ?? []).filter((p) => (p as { kind?: string }).kind !== 'built-in')
  return [
    `<div class="menu-label">Add to playlist</div>`,
    ...(pls.length ? pls.map((p) => `<button class="row-menu-item" role="menuitem" data-action="menu-addto-pl" data-id="${esc(t.id)}" data-pl="${esc(p.id)}">${esc(p.title)}</button>`) : ['<p class="section-sub" style="padding:4px 12px 8px">No playlists yet.</p>']),
    `<button class="row-menu-item" role="menuitem" data-action="menu-addto-new" data-id="${esc(t.id)}">${icon('plus', 15)} New playlist…</button>`,
  ].join('')
}
function openRowMenu(el: HTMLElement) {
  const m = $('#rowMenu'); if (!m) return
  const t = findTrackById(el.dataset.id ?? '')
  if (!t) { toast('Track unavailable'); return }
  if (!m.hidden && menuAnchor === el) { closeRowMenu(); return }
  menuAnchor = el
  menuPlaylistCtx = el.dataset.plRow ? { id: el.dataset.plRow, index: Number(el.dataset.plIdx ?? '-1') } : null
  const extras = menuPlaylistCtx && menuPlaylistCtx.index >= 0
    ? [
        '<div class="menu-sep" role="separator"></div>',
        `<button class="row-menu-item" role="menuitem" data-action="menu-pl-remove" data-id="${esc(t.id)}">Remove from playlist</button>`,
        `<button class="row-menu-item" role="menuitem" data-action="menu-pl-move" data-id="${esc(t.id)}" data-dir="up" ${menuPlaylistCtx.index === 0 ? 'disabled' : ''}>Move up</button>`,
        `<button class="row-menu-item" role="menuitem" data-action="menu-pl-move" data-id="${esc(t.id)}" data-dir="down">Move down</button>`,
      ]
    : []
  m.innerHTML = songMenuHTML(t) + extras.join('')
  placeMenu(m, el)
}
let menuOpenedAt = 0

/* Current-song menu (the "…" button in the player): the full song menu plus the
   sleep timer (NowPlayingBar.kt CurrentSongMenu). */
function openSongMenu(anchor: HTMLElement) {
  const m = $('#rowMenu'); if (!m) return
  const t = player?.track
  if (!t) { toast('Nothing playing'); return }
  if (!m.hidden && menuAnchor === anchor) { closeRowMenu(); return }
  menuAnchor = anchor
  const sleepChip = (mins: number | null, label: string) =>
    `<button class="chip" role="menuitemradio" aria-checked="${sleepMinutes === mins}" data-action="sleep-timer" data-value="${mins ?? 0}">${label}</button>`
  m.innerHTML = [
    songMenuHTML(t),
    '<div class="menu-sep" role="separator"></div>',
    '<div class="menu-label">Sleep timer</div>',
    `<div class="sleep-row">${sleepChip(null, 'Off')}${sleepChip(15, '15')}${sleepChip(30, '30')}${sleepChip(60, '60')}</div>`,
  ].join('')
  placeMenu(m, anchor)
}

/* Audio output popover (AudioOutputButton): player_audio_devices + player_set_audio_device. */
function deviceMenuHTML(): string {
  const current = settings.outputDevice
  const list = audioDevices.length ? audioDevices : ['System default']
  return list.map((d) =>
    `<button class="row-menu-item" role="menuitemradio" aria-checked="${d === current}" data-action="set-device" data-device="${esc(d)}">
      <span class="device-name">${esc(d)}${d === current ? ' —' : ''}</span>
      ${d === 'System default' ? '<span class="device-desc">Follows the Windows default device</span>' : ''}
    </button>`).join('')
}
function openDeviceMenu(anchor: HTMLElement) {
  const m = $('#deviceMenu'); if (!m) return
  if (!m.hidden && menuAnchor === anchor) { closeMenus(); return }
  menuAnchor = anchor
  m.innerHTML = deviceMenuHTML()
  placeMenu(m, anchor)
  // UI-AUDIT-2 S2: mpv may have finished loading since startup — re-enumerate
  // when the picker opens; repaint only if the list actually changed.
  void safe(async () => {
    const devs = await api.refreshDevices()
    if (devs.join('\u0000') === audioDevices.join('\u0000')) return
    audioDevices = devs
    if (menuAnchor === anchor && !m.hidden) m.innerHTML = deviceMenuHTML()
  })
}

let menuPoint: { x: number; y: number } | null = null
function placeMenu(m: HTMLElement, anchor: HTMLElement) {
  m.style.top = '0px'; m.style.left = '0px'
  m.hidden = false
  menuOpenedAt = Date.now()
  const scale = settings.uiScale / 100
  const mw = m.offsetWidth, mh = m.offsetHeight
  const bounds = anchor.getBoundingClientRect()
  const r = menuPoint ? { top: menuPoint.y / scale, bottom: menuPoint.y / scale - 4, right: menuPoint.x / scale + mw }
    : { top: bounds.top / scale, bottom: bounds.bottom / scale, right: bounds.right / scale }
  const top = r.bottom + 4 + mh > innerHeight / scale - 8 ? Math.max(8, r.top - mh - 4) : r.bottom + 4
  m.style.top = `${top}px`
  m.style.left = `${Math.max(8, Math.min(innerWidth / scale - mw - 8, r.right - mw))}px`
  m.querySelector<HTMLElement>('[data-action]')?.focus({ preventScroll: true })
}

function closeMenus() {
  closeRowMenu()
  const d = $('#deviceMenu')
  if (d && !d.hidden) { d.hidden = true; d.innerHTML = '' }
}

/* --------------------------------------------------------------- command palette (Dialogs.kt) */
const eqPreset = (name: string) => saveSettings({ equalizerEnabled: true, equalizerGains: gainsToCsv(EQ_PRESETS[name]), eqPreset: name })
const loud = async (v: number) => { await api.setVolume(v); if (player?.muted) await api.setMuted(false) }
const press = (action: string) => { const b = document.createElement('button'); b.dataset.action = action; return doAction(action, b) }
const COMMANDS: Array<[group: string, name: string, keys: string, run: () => unknown]> = [
  ['Go to', 'Home', 'Alt+H', () => go('#/home')], ['Go to', 'Discover new music', 'Alt+D', () => go('#/discover')],
  ['Go to', 'Search', 'Ctrl+F', () => { go('#/search'); requestAnimationFrame(() => $('#topSearch')?.focus()) }],
  ['Go to', 'Library', 'Alt+L', () => go('#/library')], ['Go to', 'Favorites', '', () => go('#/favorites')], ['Go to', 'Downloads', '', () => go('#/downloads')],
  ['Go to', 'Settings', 'Ctrl+,', () => go('#/settings/appearance')],
  ['Playback', 'Play / pause', 'Space', () => api.togglePlay()], ['Playback', 'Next track', 'Ctrl+→', () => api.next()], ['Playback', 'Previous track', 'Ctrl+←', () => api.previous()],
  ['Playback', 'Shuffle on / off', 'S', () => api.setShuffle(!player?.shuffle)], ['Playback', 'Change repeat', 'R', () => press('repeat')],
  ['Audio', 'Mute / unmute', 'M', () => api.setMuted(!player?.muted)], ['Audio', 'Volume 100%', '', () => loud(1)], ['Audio', 'Volume 50%', '', () => loud(0.5)], ['Audio', 'Volume 25%', '', () => loud(0.25)],
  ['Audio', 'Equalizer: Bass Boost', '', () => eqPreset('Bass Boost')], ['Audio', 'Equalizer: Vocal', '', () => eqPreset('Vocal')],
  ['Audio', 'Equalizer: Electronic', '', () => eqPreset('Electronic')], ['Audio', 'Equalizer: Flat (reset)', '', () => eqPreset('Flat')],
  ['View', 'Compact sidebar', 'Ctrl+B', () => press('side-collapse')], ['View', 'Lyrics beside the page', '', () => press('lyrics-panel')], ['View', 'Up next beside the page', 'Q', () => press('queue-panel')],
  ['View', 'Full player', 'F', () => go('#/now-playing')], ['View', 'Full screen', 'F11', () => press('fullscreen')],
  ['Music', 'Import a playlist', '', () => openImport()], ['Music', 'Clear the queue', '', () => api.clearQueue()], ['Music', 'Keyboard shortcuts', '?', () => openDlg('#dlgShortcuts')],
]
let palHits: typeof COMMANDS = []
let palAt = 0
let fullscreen = false
function changeFullscreen(enabled?: boolean) {
  if (!once('fullscreen')) return
  void safe(async () => { fullscreen = await api.toggleFullscreen(enabled) }).finally(() => doneOnce('fullscreen'))
}
if (backendMode === 'mock') document.addEventListener('fullscreenchange', () => { fullscreen = Boolean(document.fullscreenElement) })
function paintPalette() {
  const words = ($('#palInput') as HTMLInputElement).value.trim().toLowerCase()
  palHits = COMMANDS.filter(([group, name]) => `${group} ${name}`.toLowerCase().includes(words))
  palAt = Math.max(0, Math.min(palAt, palHits.length - 1))
  $('#palList')!.innerHTML = palHits.map(([group, name, keys], i) => `<button class="pal-row" role="option" aria-selected="${i === palAt}" data-action="palette-run" data-idx="${i}" tabindex="-1"><small>${group}</small><span>${esc(name)}</span>${keys ? `<kbd>${keys}</kbd>` : ''}</button>`).join('') || '<p class="section-sub" style="padding:14px">No command like that.</p>'
  $('#palList [aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
}
function openPalette() {
  palAt = 0; ($('#palInput') as HTMLInputElement).value = ''
  paintPalette(); openDlg('#dlgPalette'); $('#palInput')!.focus()
}
function runPalette(i: number) {
  const hit = palHits[i]
  ;($('#dlgPalette') as HTMLDialogElement).close()
  if (hit) void safe(async () => { await hit[3]() })
}

/* --------------------------------------------------------------- updates */
let update: UpdateInfo | null = null
let updateDownloading = false
let updateRequest: Promise<UpdateInfo> | null = null
function checkForUpdate() {
  return updateRequest ??= api.updateCheck().finally(() => { updateRequest = null })
}

function offerUpdate(u: UpdateInfo) {
  if (updateDownloading || $('dialog[open]')) return false
  update = u
  $('#dlgUpdateTitle')!.textContent = `K4 Audio ${u.latest} is available`
  $('#updateBody')!.textContent = `You have ${u.current}.${u.notes ? `\n\n${u.notes}` : ''}`
  $('#updateGo')!.textContent = u.installable ? 'Update now' : 'Open the website'
  $('#updateError')!.textContent = ''
  $('#updateBar')!.hidden = true
  openDlg('#dlgUpdate')
  return true
}
/** A few seconds after the start, then every 6 hours; each version is offered once. */
async function lookForUpdate() {
  const u = await checkForUpdate().catch(() => null)
  if (u?.newer && localStorage.getItem('k4.updateOffered') !== u.latest && offerUpdate(u)) {
    localStorage.setItem('k4.updateOffered', u.latest)
  }
}

/* --------------------------------------------------------------- actions */
async function doAction(action: string, el: HTMLElement) {
  const id = el.dataset.id ?? ''
  switch (action) {
    case 'nav': go(el.dataset.hash ?? '#/home'); if (el.dataset.hash === '#/search') requestAnimationFrame(() => $('#topSearch')?.focus()); break
    case 'back': history.back(); break
    case 'forward': history.forward(); break
    case 'open-now': go('#/now-playing'); break
    case 'fp-close': if (history.length > 1) history.back(); else go('#/home'); break
    case 'fp-view': fpView = (el.dataset.mode as typeof fpView) ?? 'lyrics'; void render(); break
    case 'fp-tab': fpTab = el.dataset.mode === 'next' ? 'next' : 'recent'; void render(); break
    case 'fp-recent': { const t = recentTracks?.[Number(el.dataset.idx)]; if (t) void safe(() => api.playTrack(t)); break }
    case 'ab-loop': void safe(cycleAb); break
    case 'lyrics-panel': lyricsPanelOn = !lyricsPanelOn; void render(); break
    case 'pb-album': if (player?.track?.albumId) go(`#/page/${encodeURIComponent(player.track.albumId)}`); break
    case 'pb-artist': if (player?.track?.artistIds?.[0]) go(`#/page/${encodeURIComponent(player.track.artistIds[0])}`); break
    case 'palette': openPalette(); break
    case 'palette-run': runPalette(Number(el.dataset.idx)); break
    case 'fullscreen': changeFullscreen(); break
    case 'open-folder': void safe(() => api.openAppFolder(el.dataset.logs === '1')); break
    case 'nav-position': void saveSettings({ navPosition: el.dataset.value === 'Bottom' ? 'Bottom' : 'Side' }).then(() => void render()); break
    case 'nav-visible': {
      const key = el.dataset.value ?? '', list = settings.hiddenNav.split(',').map((k) => k.trim()).filter(Boolean)
      void saveSettings({ hiddenNav: (list.includes(key) ? list.filter((k) => k !== key) : [...list, key]).join(',') }).then(() => void render())
      break
    }
    case 'look-number': void saveSettings({ [el.dataset.key ?? '']: Number(el.dataset.value), ...(el.dataset.key === 'glassStrength' ? { sheen: true } : {}) } as Partial<Settings>).then(() => void render()); break
    case 'dl-retry': { const f = downloadsNow?.failed.find((x) => x.id === id); if (f) void safe(async () => { downloadFailed.delete(id); downloadMap.set(id, { phase: 'resolving', fraction: null, title: f.track.title }); await api.downloadTrack(f.track); void render() }); break }
    case 'dl-dismiss': downloadFailed.delete(id); dismissed.add(id); void render(); break
    case 'import-review': void reviewMissing(Number(el.dataset.idx)); break
    case 'import-choose': chooseMatch(Number(el.dataset.idx)); break
    case 'import-retry': void retryMissing(); break
    case 'update-install': {
      if (!update) break
      if (!update.installable) { ($('#dlgUpdate') as HTMLDialogElement).close(); void safe(() => api.openUrl(update!.url)); break }
      if (!once('update-install')) break
      const bar = $('#updateBar') as HTMLProgressElement, note = $('#updateError')!
      const install = $('#updateGo') as HTMLButtonElement, later = $('#updateLater') as HTMLButtonElement
      updateDownloading = true
      install.disabled = true
      later.textContent = 'Cancel download'
      bar.hidden = false; bar.value = 0; note.textContent = 'Downloading the update…'
      void api.updateInstall(update.latest).then((launched) => {
        note.textContent = launched ? 'Closing K4 Audio for the update…' : 'Download canceled.'
        if (!launched) bar.hidden = true
      }).catch((e) => { note.textContent = errMsg(e); bar.hidden = true }).finally(() => {
        updateDownloading = false
        install.disabled = false
        later.textContent = 'Later'
        doneOnce('update-install')
      })
      break
    }
    case 'update-later': {
      if (updateDownloading) {
        void safe(async () => { await api.updateCancel() })
      } else {
        ($('#dlgUpdate') as HTMLDialogElement).close()
      }
      break
    }
    case 'retry': if (pageData && !pageData.page) pageData = null; void render(); break
    case 'open-page': closeMenus(); if (id) go(`#/page/${encodeURIComponent(id)}${el.dataset.params ? `?p=${encodeURIComponent(el.dataset.params)}` : ''}`); break
    case 'page-play': case 'page-shuffle': case 'page-enqueue': {
      const p = pageData?.page
      if (!p?.tracks.length) break
      if (action === 'page-enqueue') void safe(async () => { await api.addTracksToQueue(p.tracks); toast(`Added ${p.tracks.length} songs to the queue`) })
      else void safe(() => (action === 'page-shuffle' ? api.shufflePlay(p.tracks) : api.playTrack(p.tracks[0], p.tracks)))
      break
    }
    case 'page-seed-shuffle': case 'page-seed-radio': {
      const seed = action === 'page-seed-radio' ? pageData?.page?.radio : pageData?.page?.shuffle
      if (!seed || !once('seed')) break
      toast('Starting…')
      void safe(() => api.playSeed(seed)).finally(() => doneOnce('seed'))
      break
    }
    case 'page-save': {
      const p = pageData?.page
      if (!p || !once('page-save')) break
      const saved = !(savedCards ?? []).some((c) => c.id === p.id)
      void safe(async () => {
        await api.setSaved({ kind: p.kind, id: p.id, title: p.title, subtitle: p.subtitle, thumbnailUrl: p.thumbnailUrl }, saved)
        savedCards = await api.savedCards()
        toast(p.kind === 'artist' ? (saved ? `Following ${p.title}` : `Unfollowed ${p.title}`) : saved ? 'Album saved to your library' : 'Album removed from your library')
        void render()
      }).finally(() => doneOnce('page-save'))
      break
    }
    case 'page-import': {
      const p = pageData?.page
      if (!p || !once('page-import')) break
      void safe(async () => { await api.createPlaylist(p.title, p.tracks); playlistsData = null; toast(`Added “${p.title}” with ${p.tracks.length} songs to your playlists`); void render() }).finally(() => doneOnce('page-import'))
      break
    }
    case 'menu-radio': { const tr = findTrackById(id); closeMenus(); if (tr) void safe(() => api.playRadio(tr)); break }
    case 'lyric-seek': void safe(() => api.seek(Number(el.dataset.value))); break
    case 'lyrics-view': {
      lyricsView = lyricsView === 'original' ? 'hinglish' : lyricsView === 'hinglish' ? 'english' : 'original'
      try { localStorage.setItem('k4.lyricsView', lyricsView) } catch { /* ignore */ }
      $$('[data-lyrics-view]').forEach((b) => { b.textContent = LYRICS_VIEW_LABEL[lyricsView]; b.setAttribute('aria-label', `Lyrics language: ${LYRICS_VIEW_LABEL[lyricsView]}`) })
      paintLyrics(); break
    }
    case 'lyrics-sync': void saveSettings({ isShowingSynchronizedLyrics: !settings.isShowingSynchronizedLyrics }); $$('[data-action="lyrics-sync"]').forEach((b) => b.setAttribute('aria-pressed', String(settings.isShowingSynchronizedLyrics))); paintLyrics(); break
    case 'lyrics-refetch': void loadLyrics(true); break
    case 'lyrics-edit': {
      const box = $('#lyricsText') as HTMLTextAreaElement | null
      if (!box || !player?.track) break
      box.dataset.id = player.track.id
      box.value = lyrics?.data.synced || lyrics?.data.plain || ''
      openDlg('#dlgLyrics')
      break
    }
    case 'lyrics-save': {
      const box = $('#lyricsText') as HTMLTextAreaElement | null
      const songId = box?.dataset.id
      if (!box || !songId) break
      const text = box.value.trim()
      const synced = parseLrc(text).length > 0
      void safe(async () => {
        const data = { plain: synced ? (text ? lyrics?.data.plain ?? '' : '') : text, synced: synced ? text : '' }
        await api.setLyrics(songId, data)
        if (player?.track?.id === songId) lyrics = { id: songId, loading: false, data, lines: parseLrc(data.synced) }
        ;($('#dlgLyrics') as HTMLDialogElement).close()
        paintLyrics(); toast('Lyrics saved')
      })
      break
    }
    case 'open-playlist': go(`#/playlist/${encodeURIComponent(id)}`); break
    case 'play-track': {
      const key = `play:${id}`
      if (once(key)) void playTrackById(id, el.dataset.ctx ?? '').finally(() => doneOnce(key))
      break
    }
    case 'play-playlist': try { await api.playPlaylist(id) } catch (e) { toast(errMsg(e)) } break
    case 'play-playlist-shuffle': try { await api.playPlaylist(id, true) } catch (e) { toast(errMsg(e)) } break
    case 'play-builtin': case 'play-builtin-shuffle': {
      const items = builtinTracks
      if (!items.length) { toast('Nothing here yet'); break }
      // UI-AUDIT-2 C1: pass the FULL list — playTrack derives startIndex from the
      // track's position in the queue, so slicing off the first song both skipped
      // it and started playback at the second one.
      try { await (action === 'play-builtin-shuffle' ? api.shufflePlay(items) : api.playTrack(items[0], items)) } catch (e) { toast(errMsg(e)) }
      break
    }
    case 'enqueue-builtin': {
      if (!builtinTracks.length) { toast('Nothing here yet'); break }
      // UI-AUDIT-2 S3: one batched call, once()-guarded against double clicks.
      if (!once('enq:builtin')) break
      try { await api.addTracksToQueue(builtinTracks); toast(`Added ${builtinTracks.length} songs to the queue`) } catch (e) { toast(errMsg(e)) } finally { doneOnce('enq:builtin') }
      break
    }
    case 'enqueue-library': {
      libraryData ??= await api.getLibrary().catch(() => null)
      const items = sortedLibrary()
      if (!items.length) { toast('Your library is empty'); break }
      if (!once('enq:library')) break
      try { await api.addTracksToQueue(items); toast(`Added ${items.length} songs to the queue`) } catch (e) { toast(errMsg(e)) } finally { doneOnce('enq:library') }
      break
    }
    case 'enqueue-playlist': {
      const p = await loadPlaylist(id).catch(() => null)
      if (!p?.tracks.length) { toast('Playlist is empty'); break }
      if (!once(`enq:pl:${id}`)) break
      try { await api.addTracksToQueue(p.tracks); toast(`Added ${p.tracks.length} songs to the queue`) } catch (e) { toast(errMsg(e)) } finally { doneOnce(`enq:pl:${id}`) }
      break
    }
    case 'sort-dir': libraryDir = libraryDir === 'desc' ? 'asc' : 'desc'; void render(); break
    case 'import-playlist': openImport(); break
    case 'import-run': void runImport(); break
    case 'import-stop': importStop = true; break
    case 'open-music-folder': void safe(async () => { await api.openMusicFolder(); toast('Put songs in this folder, then press Scan') }); break
    case 'pick-folder': void safe(async () => {
      const path = await api.pickFolder()
      if (!path) return
      if (settings.libraryFolders.some((f) => f.toLowerCase() === path.toLowerCase())) { toast('Folder already added'); return }
      await saveSettings({ libraryFolders: [...settings.libraryFolders, path] })
      toast('Scanning the new folder…')
      const found = await api.scanLibrary()
      libraryData = null
      toast(`Found ${found.length} songs on this PC`)
      void render()
    }); break
    case 'clear-history': void safe(async () => {
      await api.clearHistory()
      historyRevision++
      homeFeed = null
      recentTracks = []
      toast('Listening history cleared')
    }); break
    case 'backup-kotlin':
    case 'backup-now': void safe(async () => {
      if (!once('lib-export')) return
      try {
        const sqlite = action === 'backup-kotlin'
        const path = await api.pickBackupFile(true, sqlite)
        if (path) { await api.exportLibrary(path, sqlite); toast(sqlite ? 'Kotlin backup saved' : 'Backup saved') }
      } finally { doneOnce('lib-export') }
    }); break
    case 'restore-now': void safe(async () => {
      const path = await api.pickBackupFile(false)
      if (!path) return
      pendingRestorePath = path
      const p = $('#dlgRestorePath'); if (p) p.textContent = path
      openDlg('#dlgRestore')
    }); break
    case 'merge-sqlite': void safe(async () => {
      if (!once('lib-import')) return
      try {
        const path = await api.pickBackupFile(false)
        if (!path) return
        await api.importLibrary(path, true)
        toast('Backup merged into your library')
      } finally { doneOnce('lib-import') }
    }); break
    case 'cancel-library-restore': void safe(async () => {
      await api.cancelLibraryRestore()
      toast('Staged restore canceled')
      void render()
    }); break
    case 'restart-library-restore': void safe(() => api.restartForLibraryRestore()); break
    case 'background': {
      const style = el.dataset.value ?? 'GlowAura'
      void safe(async () => {
        let image = settings.backgroundImage
        if (style === 'Image') { const p = await api.pickImage(); if (!p) return; image = p }
        await saveSettings({ backgroundStyle: style, backgroundImage: image }); void render()
      })
      break
    }
    case 'update-check': {
      if (!once('update')) break
      updateText = 'Checking…'; updateUrl = ''; paintUpdate()
      void (async () => {
        try {
          const u = await checkForUpdate()
          updateText = u.newer ? `Version ${u.latest} is available.` : `You have the newest version (${u.current}).`
          updateUrl = u.newer ? u.url : ''
          paintUpdate()
          if (u.newer) offerUpdate(u)
        } catch (e) { updateText = errMsg(e); paintUpdate() }
      })().finally(() => doneOnce('update'))
      break
    }
    case 'open-url': void safe(() => api.openUrl(el.dataset.url ?? '')); break
    case 'ytdlp-update': {
      if (!once('ytdlp')) break
      const out = $('#ytdlpResult'); if (out) out.textContent = 'Updating yt-dlp… this can take a minute.'
      void (async () => {
        try { const line = await api.updateYtdlp(); ytdlpInfo = await api.ytdlpVersion(); if (out) out.textContent = line || ytdlpText(); toast('yt-dlp is up to date') }
        catch (e) { if (out) out.textContent = errMsg(e); toast('yt-dlp was not updated') }
      })().finally(() => doneOnce('ytdlp'))
      break
    }
    case 'transfer-start': void safe(async () => { transfer = await api.transferStart(); paintTransfer() }); break
    case 'transfer-stop': void safe(async () => { await api.transferStop(); transfer = { status: 'idle' }; paintTransfer() }); break
    case 'rename-playlist': {
      const p = (playlistsData ?? []).find((x) => x.id === id)
      const name = prompt('Rename playlist', p?.title ?? '')?.trim()
      if (!name || name === p?.title) break
      try { await api.renamePlaylist(id, name); playlistsData = (playlistsData ?? []).map((x) => (x.id === id ? { ...x, title: name } : x)); toast(`Renamed to “${name}”`); void render() } catch (e) { toast(errMsg(e)) }
      break
    }
    case 'delete-playlist': {
      const p = (playlistsData ?? []).find((x) => x.id === id)
      if (!confirm(`Delete “${p?.title ?? 'playlist'}”? This cannot be undone.`)) break
      try { await api.deletePlaylist(id); playlistsData = (playlistsData ?? []).filter((x) => x.id !== id); toast('Playlist deleted'); go('#/library') } catch (e) { toast(errMsg(e)) }
      break
    }
    case 'play-link': break // replaced below (needs link tracks)
    case 'play-link-shuffle': break
    case 'dismiss-link': searchState.link = null; void render(); break
    case 'toggle-play': void safe(() => api.togglePlay()); break
    case 'next': void safe(() => api.next()); break
    case 'prev': void safe(() => api.previous()); break
    case 'shuffle': void safe(async () => { await api.setShuffle(!(player?.shuffle ?? false)) }); break
    case 'repeat': openRepeatOptions(); break
    case 'set-repeat': {
      const mode = el.dataset.mode as RepeatMode
      if (mode === 'off' || mode === 'all' || mode === 'one') {
        el.closest('dialog')?.close()
        void safe(() => api.setRepeat(mode))
      }
      break
    }
    case 'mute': void safe(async () => { await api.setMuted(!(player?.muted ?? false)) }); break
    case 'download': {
      const track = findTrackById(id)
      if (!track) { toast('Track unavailable'); break }
      if (downloadMap.has(id) || !once(`dl:${id}`)) break
      downloadMap.set(id, { phase: 'resolving', fraction: null, title: track.title })
      downloadFailed.delete(id)
      paintDownloadCell(id)
      try {
        await api.downloadTrack(track)
        toast(`Downloading “${track.title}”`)
      } catch (e) {
        downloadMap.delete(id)
        downloadFailed.set(id, { message: errMsg(e), title: track.title })
        paintDownloadCell(id)
        toast(`Download failed: ${errMsg(e)}`)
      } finally { doneOnce(`dl:${id}`) }
      break
    }
    case 'like': {
      const track = findTrackById(id)
      if (!track) { toast('Track unavailable'); break }
      if (!once(`like:${id}`)) break
      closeMenus()
      try { const liked = await api.toggleLike(track); markLiked(id, liked); toast(liked ? 'Added to Favorites' : 'Removed from Favorites') }
      catch (e) { toast(errMsg(e)) }
      finally { doneOnce(`like:${id}`) }
      break
    }
    case 'row-menu': openRowMenu(el); break
    case 'shelf': { const row = $('.card-row', el.parentElement!); row?.scrollBy({ left: Number(el.dataset.dir) * row.clientWidth * 0.8, behavior: settings.reduceMotion ? 'auto' : 'smooth' }); break }
    case 'pb-menu': openSongMenu(el); break
    case 'device-menu': openDeviceMenu(el); break
    case 'set-device': {
      const d = el.dataset.device ?? 'System default'
      closeMenus()
      // Audit S1: refresh the device map so the label resolves against the
      // current WASAPI devices, not the startup snapshot.
      void safe(async () => {
        const devs = await api.refreshDevices()
        if (devs.join('\u0000') !== audioDevices.join('\u0000')) { audioDevices = devs; void render() }
        await saveSettings({ outputDevice: d })
        toast(`Audio output: ${d}`)
      })
      break
    }
    case 'side-collapse': {
      sideCollapsed = !sideCollapsed
      try { localStorage.setItem('k4.sideCollapsed', sideCollapsed ? '1' : '0') } catch { /* ignore */ }
      const shell = $('.shell')
      if (shell) {
        paintCollapsed()
        shell.style.setProperty('--side-w', `${sideWidth}px`)
        const btn = $('.side-lib-head [data-action="side-collapse"]')
        if (btn) btn.setAttribute('aria-pressed', String(sideCollapsed))
      }
      break
    }
    case 'side-resize': break // handled by the pointerdown drag listener
    case 'menu-insert': { const tr = findTrackById(id); closeMenus(); if (tr) void safe(async () => { await api.insertNext(tr); toast(`“${tr.title}” plays next`) }); break }
    case 'menu-queue': { const tr = findTrackById(id); closeMenus(); if (tr) void safe(async () => { await api.addToQueue(tr); toast(`Added “${tr.title}” to queue`) }); break }
    case 'menu-addto': {
      const tr = findTrackById(id)
      const m = $('#rowMenu')
      if (tr && m && menuAnchor) { m.innerHTML = addToListHTML(tr); placeMenu(m, menuAnchor) }
      break
    }
    case 'menu-addto-pl': {
      const tr = findTrackById(id); const plId = el.dataset.pl ?? ''
      closeMenus()
      if (tr && plId) void safe(async () => { const n = await api.addTracksToPlaylist(plId, [tr]); toast(n ? `Added “${tr.title}” to playlist` : 'Already in that playlist'); playlistsData = null })
      break
    }
    case 'menu-addto-new': {
      const tr = findTrackById(id); closeMenus()
      const name = prompt('Playlist name')?.trim()
      if (!name || !tr) break
      void safe(async () => { const p = await api.createPlaylist(name, [tr]); playlistsData = null; toast(`Created “${name}” with “${tr.title}”`) })
      break
    }
    case 'menu-dl-cancel': closeMenus(); void safe(async () => { await api.cancelDownload(id); downloadMap.delete(id); paintDownloadCell(id); toast('Download cancelled') }); break
    case 'menu-dl-remove': closeMenus(); void safe(async () => { await api.deleteDownload(id); markDownloadedUI(id, false); paintDownloadCell(id); toast('Download removed') }); break
    case 'menu-share': {
      const track = findTrackById(id)
      closeMenus()
      if (track) openShare(track)
      break
    }
    case 'share-copy': void copyShare(); break
    case 'share-native':
      if (typeof navigator.share === 'function' && shareData) {
        void navigator.share(shareData).catch((error) => { if (error?.name !== 'AbortError') void copyShare() })
      }
      break
    case 'menu-pl-remove': {
      const ctx = menuPlaylistCtx; closeMenus()
      if (ctx) void safe(async () => { await api.removeTrackFromPlaylist(ctx.id, id); toast('Removed from playlist'); playlistsData = null; if (route.name === 'playlist' || route.name === 'builtin') void render() })
      break
    }
    case 'menu-pl-move': {
      const ctx = menuPlaylistCtx; const dir = el.dataset.dir === 'up' ? -1 : 1; closeMenus()
      if (ctx) { const to = ctx.index + dir; void safe(async () => { await api.moveTrackInPlaylist(ctx.id, ctx.index, to); playlistsData = null; if (route.name === 'playlist' || route.name === 'builtin') void render() }) }
      break
    }
    case 'play-library': { const q = sortedLibrary(); if (q[0]) void safe(() => api.playTrack(q[0], q)); break }
    case 'play-library-shuffle': { const q = sortedLibrary(); if (q[0]) void safe(() => api.shufflePlay(q)); break }
    case 'play-queue': { const i = Number(el.dataset.idx); if (player?.queue[i]) void safe(() => api.playAt(i)); break }
    case 'queue-move': {
      const i = Number(el.dataset.idx); const to = i + (el.dataset.dir === 'up' ? -1 : 1); const key = `qmove:${i}:${to}`
      // UI-AUDIT-2 C11: once() must release even when the bounds guard below
      // short-circuits, or that move direction is blocked for the whole session.
      if (!once(key)) break
      if (player && to >= 0 && to < player.queue.length) void safe(() => api.moveQueueItem(i, to)).finally(() => doneOnce(key))
      else doneOnce(key)
      break
    }
    case 'queue-remove': { const i = Number(el.dataset.idx); const key = `qrm:${i}`; if (once(key)) void safe(async () => { await api.removeFromQueue(i); if (route.name === 'queue') void render() }).finally(() => doneOnce(key)); break }
    case 'queue-clear': void safe(async () => { await api.clearQueue(); toast('Queue cleared'); if (route.name === 'queue') void render() }); break
    case 'shuffle-queue': void safe(async () => { await api.setShuffle(true); toast('Shuffle on — queue plays in random order') }); break
    case 'search-chip': { const q = el.dataset.q ?? ''; topSearchValue = q; go(`#/search?q=${encodeURIComponent(q)}`); break }
    case 'search-tab': searchState.tab = el.dataset.tab ?? 'songs'; void render(); break
    case 'search-hist-remove': {
      searchHistory = searchHistory.filter((h) => h !== (el.dataset.q ?? ''))
      try { localStorage.setItem('k4.searchHistory', JSON.stringify(searchHistory)) } catch { /* ignore */ }
      void render()
      break
    }
    case 'search-hist-clear':
      searchHistory = []
      try { localStorage.removeItem('k4.searchHistory') } catch { /* ignore */ }
      toast('Search history cleared')
      void render()
      break
    case 'sug-pick': {
      const q = el.dataset.q ?? ''
      topSearchValue = q
      sugOpen = false
      suggestions = []
      go(`#/search?q=${encodeURIComponent(q)}`)
      break
    }
    case 'search-more': void loadSearchTab(true); break
    case 'search-retry':
      if (tabErrors.delete(searchState.tab)) {
        paintSearchResults()
        void loadSearchTab(searchCursors.has(searchState.tab))
      } else {
        searchState.error = null
        paintSearchResults()
        void runSearch(searchState.q)
      }
      break
    case 'library-tab': libraryTab = el.dataset.tab ?? 'songs'; void render(); break
    case 'new-playlist': {
      const name = prompt('Playlist name')?.trim()
      if (!name) break
      playlistsData ??= await api.getPlaylists().catch(() => null)
      try {
        const created = await api.createPlaylist(name)
        playlistsData = [...(playlistsData ?? []), created]
        toast(`Created “${name}”`)
      } catch (e) { toast(errMsg(e)) }
      void render()
      break
    }
    case 'queue-panel': queuePanelOn = !queuePanelOn; void render(); break
    /* settings */
    case 'switch': {
      const key = el.dataset.key as keyof Settings
      const next = !Boolean(settings[key])
      el.setAttribute('aria-checked', String(next))
      void saveSettings({ [key]: next } as Partial<Settings>)
      if (['compactRows', 'sidebarPlaylists'].includes(key)) void render()
      // UI-AUDIT-2 C3: equalizerEnabled changes section visibility — without a
      // re-render the sliders/preset/curve only appeared after navigating away.
      if (key === 'equalizerEnabled') void render()
      if (key === 'sidebarCollapsed') {
        sideCollapsed = next
        try { localStorage.setItem('k4.sideCollapsed', next ? '1' : '0') } catch { /* ignore */ }
        const shell = $('.shell')
        if (shell) paintCollapsed()
        const btn = $('[data-action="side-collapse"]')
        if (btn) btn.setAttribute('aria-pressed', String(next))
      }
      break
    }
    case 'scheme': {
      const id = el.dataset.id ?? 'k4-dark'
      const patch: Partial<Settings> = { scheme: id }
      if (id === 'k4-light') patch.themeMode = 'light'
      else if (id === 'k4-dark') patch.themeMode = 'dark'
      void saveSettings(patch).then(() => void render())
      break
    }
    case 'scheme-delete': {
      const name = el.dataset.name ?? ''
      const rest = sanitizeImportedSchemes(settings.importedColorSchemes).filter((s) => s.name !== name)
      const wasActive = settings.scheme === `imported:${name}`
      void saveSettings({ importedColorSchemes: rest, ...(wasActive ? { scheme: 'k4-dark', themeMode: 'dark' as const } : {}) }).then(() => {
        if (!sanitizeImportedSchemes(settings.importedColorSchemes).some((s) => s.name === name)) toast(`Removed colour scheme “${name}”`)
        void render()
      })
      break
    }
    case 'startup-toggle': {
      if (startupEnabled === null || !once('startup')) break
      const next = !startupEnabled
      try {
        await setStartup(next)
        toast(next ? 'Start with Windows on' : 'Start with Windows off')
      } catch (e) {
        toast(`Start with Windows failed: ${errMsg(e)}`)
      } finally { doneOnce('startup') }
      break
    }
    case 'theme-mode': {
      const mode = el.dataset.mode as Settings['themeMode']
      const patch: Partial<Settings> = { themeMode: mode }
      if (settings.scheme.startsWith('k4-')) patch.scheme = mode === 'system'
        ? (matchMedia('(prefers-color-scheme: light)').matches ? 'k4-light' : 'k4-dark')
        : mode === 'light' ? 'k4-light' : 'k4-dark'
      void saveSettings(patch).then(() => void render())
      break
    }
    case 'accent': void saveSettings({ accent: el.dataset.color ?? '' }).then(() => void render()); break
    case 'blur-level': void saveSettings({ blurLevel: el.dataset.value === '1' ? 1 : 2 }).then(() => void render()); break
    case 'motion-level': void saveSettings({ motionIntensity: el.dataset.value === 'subtle' ? 'subtle' : 'full' }).then(() => void render()); break
    case 'sleep-timer': {
      const mins = Number(el.dataset.value || 0)
      sleepMinutes = mins || null
      closeMenus()
      void safe(async () => { await api.setSleepTimer(sleepMinutes); toast(sleepMinutes ? `Sleep timer: ${sleepMinutes} min` : 'Sleep timer off') }).then(() => void render())
      break
    }
    case 'set-jump': {
      const page = normalizeSetPage(el.dataset.page ?? 'appearance')
      pendingSetHighlight = page
      go(`#/settings/${page}`)
      break
    }
    case 'delete-all-downloads': void safe(async () => { await api.deleteAllDownloads(); toast('All downloads deleted'); void render() }); break
    case 'export-settings': {
      const blob = new Blob([JSON.stringify(settings, null, 2)], { type: 'application/json' })
      const a = document.createElement('a')
      a.href = URL.createObjectURL(blob); a.download = 'k4-settings.json'; a.click()
      window.setTimeout(() => URL.revokeObjectURL(a.href), 2000)
      break
    }
    case 'load-adv': void (async () => {
      try {
        const [info, lines] = await Promise.all([api.appInfo(), api.logTail(60)])
        const elInfo = $('#advInfo')
        if (elInfo) elInfo.textContent = `data ${String(info.dataDir ?? '—')} · tools ${String(info.toolsDir ?? '—')} · cache ${String(info.cacheDir ?? '—')} · downloads ${String(info.downloadsDir ?? '—')}`
        const pre = $('#advLog') as HTMLPreElement | null
        if (pre) { pre.hidden = false; pre.textContent = lines.length ? lines.join('\n') : 'Log is empty.' }
      } catch (e) { toast(errMsg(e)) }
    })(); break
    case 'reset-section': {
      const sec = el.dataset.section ?? ''
      const D = DEFAULT_SETTINGS
      const patches: Record<string, Partial<Settings>> = {
        appearance: { themeMode: D.themeMode, scheme: D.scheme, accent: D.accent, glass: D.glass, blurLevel: D.blurLevel, motionIntensity: D.motionIntensity, sheen: D.sheen, compactRows: D.compactRows, reduceMotion: D.reduceMotion, uiFont: D.uiFont, uiScale: D.uiScale, cornerRadius: D.cornerRadius, glassStrength: D.glassStrength, panelOpacity: D.panelOpacity, tintPanels: D.tintPanels, oledBlack: D.oledBlack, syncAccentWithArtwork: D.syncAccentWithArtwork, backgroundStyle: D.backgroundStyle, backdropBlur: D.backdropBlur, backdropDim: D.backdropDim },
        system: { minimizeToTray: D.minimizeToTray, startMinimizedOnStartup: D.startMinimizedOnStartup, discordPresence: D.discordPresence },
        player: { audioQuality: D.audioQuality, outputDevice: D.outputDevice, volumeNormalization: D.volumeNormalization, resumePlayback: D.resumePlayback },
        effects: { equalizerEnabled: D.equalizerEnabled, equalizerGains: D.equalizerGains, eqPreset: D.eqPreset, bassBoost: D.bassBoost, wideStage: D.wideStage, reverb: D.reverb },
        layout: { sidebarPlaylists: D.sidebarPlaylists, navPosition: D.navPosition, hiddenNav: D.hiddenNav, sidebarCollapsed: D.sidebarCollapsed },
        dock: { playerDockEnabled: D.playerDockEnabled, islandHoverOpen: D.islandHoverOpen, islandHideFullscreen: D.islandHideFullscreen, islandHideIdle: D.islandHideIdle, islandPosition: D.islandPosition, islandArtwork: D.islandArtwork, islandAnimations: D.islandAnimations, islandAnnounceNext: D.islandAnnounceNext },
        // UI-AUDIT-2 C5: a section reset keeps the user's real music folders —
        // re-approving a default path would break "Scan now" for them.
        library: { libraryFolders: [...settings.libraryFolders] },
        transfer: {},
        advanced: { minimizeToTray: D.minimizeToTray },
      }
      const patch = patches[sec]
      if (!patch) break
      void safe(async () => {
        if (sec === 'player') { sleepMinutes = null; await safe(() => api.setSleepTimer(null)) }
        if (sec === 'layout') {
          sideCollapsed = D.sidebarCollapsed
          try { localStorage.setItem('k4.sideCollapsed', sideCollapsed ? '1' : '0') } catch { /* ignore */ }
        }
        if (!await saveSettings(patch)) return
        if (sec === 'system') await setStartup(true)
        toast('Section reset to defaults'); void render()
      })
      break
    }
    case 'ui-choice': {
      const key = el.dataset.key ?? ''
      const val = el.dataset.value ?? ''
      if (key === 'uiFont') void saveSettings({ uiFont: val === 'system' ? 'system' : 'poppins' }).then(() => void render())
      else if (key === 'uiScale') void saveSettings({ uiScale: Number(val) || 100 }).then(() => void render())
      else if (key === 'cornerRadius') void saveSettings({ cornerRadius: Number(val) || 22 }).then(() => void render())
      break
    }
    case 'clear-search-history':
      searchHistory = []
      try { localStorage.removeItem('k4.searchHistory') } catch { /* ignore */ }
      toast('Search history cleared')
      break
    case 'scan': toast('Scanning your library…'); void safe(async () => {
      await api.scanLibrary()
      libraryData = null
      toast('Library scan complete')
      if (route.name === 'library') void render()
    }); break
    case 'clear-cache': void safe(async () => { await api.clearCache(); cacheInfo = await api.cacheStats().catch(() => cacheInfo); await saveSettings({ cacheMb: 0 }); toast('Cache cleared'); void render() }); break
    case 'remove-folder': {
      const i = Number(el.dataset.idx)
      void saveSettings({ libraryFolders: settings.libraryFolders.filter((_, x) => x !== i) }).then(() => void render())
      break
    }
    case 'lib-export': {
      const path = ($('#libPath') as HTMLInputElement | null)?.value.trim() ?? ''
      if (!path) { toast('Enter an absolute backup path'); break }
      if (!once('lib-export')) break
      try { await api.exportLibrary(path); toast(`Library backed up to ${path}`) }
      catch (e) { toast(`Backup failed: ${errMsg(e)}`) }
      finally { doneOnce('lib-export') }
      break
    }
    case 'lib-restore-open': {
      const path = ($('#libPath') as HTMLInputElement | null)?.value.trim() ?? ''
      if (!path) { toast('Enter an absolute backup path'); break }
      pendingRestorePath = path
      const p = $('#dlgRestorePath'); if (p) p.textContent = path
      openDlg('#dlgRestore')
      break
    }
    case 'lib-import-confirm': {
      ($('#dlgRestore') as HTMLDialogElement)?.close()
      const path = pendingRestorePath
      pendingRestorePath = ''
      if (!path || !once('lib-import')) break
      try {
        if (await api.importLibrary(path)) {
          toast('Backup ready to restore on restart')
          void render()
          break
        }
        const fresh = await api.getSettings().catch(() => null)
        if (fresh) { savedSettings = settings = { ...settings, ...fresh }; applySettings() }
        lyrics = null
        libraryData = null; playlistsData = null; homeData = null
        toast('Library restored')
        void render()
      } catch (e) { toast(`Restore failed: ${errMsg(e)}`) }
      finally { doneOnce('lib-import') }
      break
    }
    case 'ytdlp-check': {
      try {
        const r = await api.ytdlpVersion()
        ytdlpInfo = { installed: r.installed ?? null, latest: r.latest ?? null, outdated: r.outdated === true }
        const out = $('#ytdlpResult'); if (out) out.textContent = ytdlpText()
        toast('yt-dlp check complete')
      } catch (e) { toast(`yt-dlp check failed: ${errMsg(e)}`) }
      break
    }
    case 'check-tools': {
      const paint = async () => {
        const t = await api.checkTools()
        toolsText = `yt-dlp ${t.ytDlp} · libmpv ${t.libmpv}`
        const a = $('#toolResult'); if (a) a.textContent = toolsText
        const b = $('#toolResult2'); if (b) b.textContent = toolsText
      }
      void paint().then(() => toast('Tool check complete'))
      break
    }
    case 'reset-open': openDlg('#dlgReset'); break
    case 'reset-confirm': {
      ($('#dlgReset') as HTMLDialogElement)?.close()
      // UI-AUDIT C2: reset also the live backend keys that bypass the Settings
      // object (repeat/shuffle/speed/sleep-timer), so the reset is truthful.
      void safe(async () => {
        await api.setRepeat('off')
        await api.setShuffle(false)
        sleepMinutes = null
        await api.setSleepTimer(null)
        await api.setSpeed(1)
        // UI-AUDIT-2 C5: the user's music folders survive a settings reset (the
        // dialog promises "your music is not touched") — never write, let alone
        // approve, a mock default path over their real localFolders.
        // sidebarCollapsed also lives in a localStorage var that init reads
        // back over the settings copy — reset it too or the reset undoes itself.
        sideCollapsed = DEFAULT_SETTINGS.sidebarCollapsed
        try { localStorage.setItem('k4.sideCollapsed', sideCollapsed ? '1' : '0') } catch { /* ignore */ }
        if (!await saveSettings({ ...DEFAULT_SETTINGS, libraryFolders: settings.libraryFolders })) return
        await setStartup(true)
        toast('Settings reset')
        void render()
      })
      break
    }
    case 'dialog-close': el.closest('dialog')?.close(); break
  }
  if (action === 'play-link' || action === 'play-link-shuffle') {
    const link = searchState.link
    if (!link) return
    // No track list fetched (e.g. a YouTube playlist): play through the
    // backend's open_link, which is the playback path — resolveLink itself
    // is metadata-only and must not start playback as a side effect.
    if (!link.tracks.length) {
      void safe(async () => { toast(await api.openLink(searchState.q) ? 'Playing from link' : 'Could not play that link') })
      return
    }
    const tracks = link.tracks
    void safe(() => (action === 'play-link-shuffle' ? api.shufflePlay(tracks) : api.playTrack(tracks[0], tracks)))
  }
}

async function safe(fn: () => Promise<unknown>) {
  try { await fn() } catch (e) { toast(`Something went wrong: ${errMsg(e)}`) }
}

/* --------------------------------------------------------------- events */
const app = $('#app')!
if (backendMode === 'tauri') {
  const inView = new Set<HTMLElement>()
  const fetching = new Set<string>()
  const drawCover = (node: HTMLElement, src: string | null) => {
    if (src && !node.querySelector('img')) node.insertAdjacentHTML('afterbegin', coverImage(src))
  }
  const fetchCovers = () => {
    for (const node of inView) {
      if (!node.isConnected) { inView.delete(node); continue }
      const id = node.dataset.coverId!
      if (loadedCovers.has(id)) {
        drawCover(node, loadedCovers.get(id) ?? null)
        inView.delete(node)
      } else if (fetching.size < 3 && !fetching.has(id)) {
        fetching.add(id)
        void api.resolveLink(`spotify:track:${id}`).then((link) => link.tracks[0]?.artwork ?? null).catch(() => null).then((src) => {
          if (loadedCovers.size >= 512) loadedCovers.delete(loadedCovers.keys().next().value!)
          loadedCovers.set(id, src)
          fetching.delete(id)
          if (src && player?.track?.id === `spotify:${id}` && !player.track.artwork) {
            player.track = { ...player.track, artwork: src }
            paintArtAccent(player.track)
            paintBackdrop()
            $$('.fp-bg').forEach((el) => { el.style.backgroundImage = cssUrl(sizedArtwork(src, 120)) })
          }
          fetchCovers()
        })
      }
    }
  }
  const visible = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      const node = entry.target as HTMLElement
      if (entry.isIntersecting) inView.add(node)
      else inView.delete(node)
    }
    fetchCovers()
  })
  // Search keeps loading when a result list is scrolled to its end, like the Kotlin app; the
  // button stays for keyboards and for lists too short to scroll.
  document.addEventListener('scroll', (e) => {
    const box = e.target
    if (!(box instanceof HTMLElement) || route.name !== 'search' || box.scrollTop === 0) return
    if (box.scrollTop + box.clientHeight < box.scrollHeight - 200) return
    const more = $('[data-action="search-more"]') as HTMLButtonElement | null
    if (more && !more.disabled) more.click()
  }, { capture: true, passive: true })
  const watchCovers = (node: Node, added: boolean) => {
    if (!(node instanceof HTMLElement)) return
    const covers = $$('[data-cover-id]', node)
    if (node.dataset.coverId) covers.push(node)
    for (const cover of covers) {
      if (added) visible.observe(cover)
      else { visible.unobserve(cover); inView.delete(cover) }
    }
  }
  new MutationObserver((changes) => {
    for (const change of changes) {
      change.removedNodes.forEach((node) => watchCovers(node, false))
      change.addedNodes.forEach((node) => watchCovers(node, true))
    }
  }).observe(app, { subtree: true, childList: true })
}
// CSP script-src 'self' blocks inline handlers (the old inline img error attr).
// Broken covers fall back to the hue/letter tile via one delegated capture listener
// ('error' does not bubble, hence capture).
document.addEventListener('error', (e) => {
  const t = e.target
  if (!(t instanceof HTMLImageElement)) return
  if (t.dataset.coverFallback) {
    t.src = t.dataset.coverFallback
    delete t.dataset.coverFallback
  } else if (t.closest('.cover, .disc-art')) t.remove()
}, true)
let heldRange: HTMLInputElement | null = null
app.addEventListener('pointerdown', (event) => {
  const target = event.target
  if (target instanceof HTMLInputElement && target.matches('[data-seek], [data-volume]')) heldRange = target
})
window.addEventListener('pointerup', () => { heldRange = null }, true)
window.addEventListener('pointercancel', () => { heldRange = null }, true)
window.addEventListener('blur', () => { heldRange = null })
window.addEventListener('unhandledrejection', (e) => { toast(`Something went wrong: ${errMsg(e.reason)}`) })
window.addEventListener('scroll', (e) => {
  // UI-AUDIT-2 C12: the capture listener also sees the menus' own scrolling
  // (#deviceMenu is a scrollable list) — scrolling inside a menu must not close it.
  if ((e.target as HTMLElement)?.closest?.('#rowMenu,#deviceMenu')) return
  if (Date.now() - menuOpenedAt > 300) closeMenus()
}, true)
window.addEventListener('pointerdown', (e) => {
  const t = e.target as HTMLElement
  if (sugOpen && !t.closest('.sug-drop') && t.id !== 'topSearch') {
    sugOpen = false
    paintSugDrop()
  }
}, true)
/* Right-click on a song: its menu, at the pointer. Elsewhere nothing (no browser menu), except in text boxes. */
window.addEventListener('contextmenu', (e) => {
  const t = e.target as HTMLElement
  if (t.closest('input, textarea')) return
  e.preventDefault()
  const row = t.closest('.trow, .mini-wrap, .fp-row')
  const dots = row?.querySelector<HTMLElement>('[data-action="row-menu"]')
  if (!dots) return
  closeMenus()
  menuPoint = { x: e.clientX, y: e.clientY }
  openRowMenu(dots)
  menuPoint = null
})
/* A song under the pointer for a moment is probably the next click: prepare it. */
let warmTimer: number | undefined
let warmed = ''
app.addEventListener('pointerover', (e) => {
  const el = (e.target as HTMLElement).closest?.<HTMLElement>('[data-action="play-track"]')
  const id = el?.dataset.id ?? ''
  if (!id || id === warmed) return
  window.clearTimeout(warmTimer)
  warmTimer = window.setTimeout(() => { const t = findTrackById(id); if (t && isVideoId(id)) { warmed = id; api.warm(t) } }, 90)
})
/* Idle CPU: no rAF loop exists; the only infinite CSS animation (EQ bars, while
   playing) pauses when the window is hidden. */
document.addEventListener('visibilitychange', () => {
  document.documentElement.dataset.hidden = document.hidden ? 'true' : ''
  updateFullPlayerClock()
})
app.addEventListener('click', (e) => {
  const target = e.target as HTMLElement
  const ext = target.closest<HTMLAnchorElement>('a[href^="https:"]')
  if (ext) { e.preventDefault(); void safe(() => api.openUrl(ext.href)); return }
  if (!target.closest('#rowMenu') && !target.closest('#deviceMenu') &&
      !target.closest('[data-action="row-menu"]') && !target.closest('[data-action="pb-menu"]') &&
      !target.closest('[data-action="device-menu"]')) closeMenus()
  const el = target.closest<HTMLElement>('[data-action]')
  if (!el || !(app.contains(el) || el.closest('dialog'))) return
  // Row buttons inside a row: closest already picks the button.
  void doAction(el.dataset.action!, el)
})
let volumeTimer: number | undefined
let volumeWanted = 0
function sendVolume(v: number) {
  volumeWanted = v
  volumeTimer ??= window.setTimeout(() => { volumeTimer = undefined; void safe(() => api.setVolume(volumeWanted)) }, 50)
}
app.addEventListener('wheel', (e) => {
  if (!(e.target as HTMLElement).closest?.('.vol-wrap, .fp-vol') || !player) return
  sendVolume(Math.max(0, Math.min(1, (volumeTimer ? volumeWanted : player.muted ? 0 : player.volume) + (e.deltaY < 0 ? 0.05 : -0.05))))
}, { passive: true })
let searchDebounce: number | undefined
function onSearchInput(value: string) {
  topSearchValue = value
  // Typing never navigates away (UI-AUDIT C5): Enter submits, suggestions drop down.
  if (route.name === 'search') {
    window.clearTimeout(searchDebounce)
    const searchHash = location.hash
    searchDebounce = window.setTimeout(async () => {
      if (location.hash !== searchHash || parseHash().name !== 'search') return
      if (location.hash !== `#/search?q=${encodeURIComponent(value)}`) history.replaceState(null, '', `#/search?q=${encodeURIComponent(value)}`)
      route = parseHash()
      selectSearchQuery(value)
      paintSearchResults()
      await runSearch(value)
    }, 320)
  }
  fetchSuggestions(value)
}

app.addEventListener('input', (e) => {
  const t = e.target as HTMLInputElement
  if (t.id === 'setSearch') { renderSetSearch(t.value); return }
  if (t.id === 'topSearch') {
    onSearchInput(t.value)
    return
  }
  if (t.hasAttribute('data-seek')) {
    const dur = player?.duration || player?.track?.duration || 0
    rangeFill(t, dur ? (Number(t.value) / dur) * 100 : 0)
    return
  }
  if (t.id === 'palInput') { palAt = 0; paintPalette(); return }
  // Heard while dragging, not only on release.
  if (t.hasAttribute('data-volume')) { rangeFill(t, Number(t.value)); sendVolume(Number(t.value) / 100); return }
  const rangeKey = t.dataset.range
  if (rangeKey) {
    rangeFill(t, Number(t.value))
    const lbl = $(`[data-range-val="${rangeKey}"]`); if (lbl) lbl.textContent = t.value + (lbl.dataset.unit ?? '')
    return
  }
  const eqIdx = t.dataset.eq
  if (eqIdx !== undefined) {
    const v = Number(t.value); const lbl = $(`[data-eq-val="${eqIdx}"]`); if (lbl) lbl.textContent = `${v > 0 ? '+' : ''}${v.toFixed(1)}`
    // UI-AUDIT-2 C8: the track fill (and so the curve bars) must follow the
    // thumb while dragging, like every other range type does.
    rangeFill(t, ((v + EQ_MAX_GAIN) / (2 * EQ_MAX_GAIN)) * 100)
    const now = $$('[data-eq]').map((i) => Number((i as HTMLInputElement).value)); const c = $('.eq-curve'); if (c) c.innerHTML = eqCurve(now)
    return
  }
})
app.addEventListener('change', (e) => {
  const t = e.target as HTMLInputElement
  if (t.id === 'setPagePicker') { go(`#/settings/${t.value}`); return }
  if (t.hasAttribute('data-seek')) { void safe(() => api.seek(Number(t.value))); return }
  if (t.hasAttribute('data-volume')) { sendVolume(Number(t.value) / 100); return }
  if (t.dataset.libSort !== undefined) { librarySort = t.value; void render(); return }
  const rangeKey = t.dataset.range
  if (rangeKey) {
    const v = Number(t.value)
    if (rangeKey === 'speed') { void safe(async () => { await api.setSpeed(v); await saveSettings({ speed: v }) }); return }
    void saveSettings({ [rangeKey]: v } as Partial<Settings>)
    return
  }
  const eqIdx = t.dataset.eq
  if (eqIdx !== undefined) {
    const gains = gainsFromCsv(settings.equalizerGains); gains[Number(eqIdx)] = Number(t.value)
    void saveSettings({ equalizerGains: gainsToCsv(gains), eqPreset: 'Custom' })
    return
  }
  if (t.id === 'colorIniFile') {
    const file = t.files?.[0]
    if (!file) return
    const reader = new FileReader()
    reader.onerror = () => toast('Could not read that file')
    reader.onload = () => { void importColorIni(String(reader.result ?? '')); t.value = '' }
    reader.readAsText(file)
    return
  }
  if (t.id === 'importFile') {
    const files = [...(t.files ?? [])].slice(0, 20)
    void Promise.all(files.map((f) => (f.size > 5_000_000 ? '' : f.text()))).then((texts) => {
      const box = $('#importText') as HTMLTextAreaElement, name = $('#importName') as HTMLInputElement
      // Each file is read on its own (every CSV has its own header), then shown as plain lines.
      const rows = texts.flatMap((x) => { const p = parseImport(x); return [...p.links, ...p.songs.map((s) => (s.artist ? `${s.title} - ${s.artist}` : s.title))] })
      if (files.length === 1 && /\.csv$/i.test(files[0].name)) box.value = texts[0] // keeps the song lengths, which makes matches exact
      else box.value = [box.value.trim(), ...rows].filter(Boolean).join('\n')
      if (files.length === 1 && !name.value) name.value = files[0].name.replace(/\.[^.]+$/, '').replace(/[_-]+/g, ' ')
      const n = parseImport(box.value)
      $('#importStatus')!.textContent = `${n.songs.length + n.links.length} entries ready to import.`
      t.value = ''
    }).catch(() => toast('Could not read that file'))
    return
  }
  if (t.id === 'setImportFile') {
    const file = (t as HTMLInputElement).files?.[0]
    if (!file) return
    void file.text().then(async (text) => {
      try {
        const raw = JSON.parse(text) as Record<string, unknown>
        if (!raw || typeof raw !== 'object' || Array.isArray(raw)) throw new Error('Settings file must be a JSON object.')
        // Per-key type validation (UI-AUDIT C1): one bad key must never poison the
        // live settings object — booleans/numbers/strings/enums are checked here.
        const isBool = (v: unknown) => typeof v === 'boolean'
        const isNum = (v: unknown) => typeof v === 'number' && Number.isFinite(v)
        const isStr = (v: unknown) => typeof v === 'string'
        const OK: Record<string, (v: unknown) => boolean> = {
          libraryFolders: (v) => Array.isArray(v) && v.every(isStr),
          themeMode: (v) => v === 'dark' || v === 'light' || v === 'system',
          motionIntensity: (v) => v === 'full' || v === 'subtle',
          reverb: (v) => v === 'None' || v === 'SmallRoom' || v === 'LargeHall',
          uiFont: (v) => v === 'poppins' || v === 'system',
          uiScale: (v) => isNum(v) && [90, 100, 110, 125].includes(v as number),
          cornerRadius: (v) => isNum(v) && [8, 22, 34].includes(v as number),
          blurLevel: (v) => isNum(v) && [1, 2].includes(v as number),
          equalizerGains: (v) => isStr(v) && v.split(',').length === 10 && v.split(',').every((s) => Number.isFinite(Number.parseFloat(s))),
          eqPreset: isStr, scheme: isStr, audioQuality: isStr, outputDevice: isStr, ytCookies: isStr,
          // UI-AUDIT-2 C4: accent is interpolated into HTML and a CSS custom
          // property — only '' or a #rgb/#rrggbb hex may be imported.
          accent: (v) => v === '' || (isStr(v) && /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(v)),
          importedColorSchemes: (v) => Array.isArray(v),
        }
        for (const k of Object.keys(DEFAULT_SETTINGS)) if (!(k in OK)) OK[k] = typeof (DEFAULT_SETTINGS as unknown as Record<string, unknown>)[k] === 'boolean' ? isBool : typeof (DEFAULT_SETTINGS as unknown as Record<string, unknown>)[k] === 'number' ? isNum : isStr
        const allowed = new Set<string>([...Object.keys(DEFAULT_SETTINGS), 'importedColorSchemes'])
        const patch: Partial<Settings> = {}
        for (const [k, v] of Object.entries(raw)) if (allowed.has(k) && (OK[k]?.(v) ?? false)) (patch as Record<string, unknown>)[k] = v
        const speed = patch.speed
        delete patch.speed
        // UI-AUDIT-2 C6: imported EQ gains / pitch / speed reach the live mpv
        // chain verbatim (player.rs audio_filter_chain) — clamp to the same
        // ranges the UI sliders enforce before anything is sent to the backend.
        if (typeof speed === 'number') await api.setSpeed(Math.min(2, Math.max(0.5, speed)))
        if (typeof patch.equalizerGains === 'string') patch.equalizerGains = gainsToCsv(gainsFromCsv(patch.equalizerGains))
        if (typeof patch.pitch === 'number') patch.pitch = Math.min(2, Math.max(0.5, patch.pitch))
        if (Array.isArray(patch.importedColorSchemes)) patch.importedColorSchemes = sanitizeImportedSchemes(patch.importedColorSchemes)
        await saveSettings({ ...settings, ...patch })
        toast('Settings imported'); void render()
      } catch (e) { toast(`Import failed: ${errMsg(e)}`) }
    }).catch(() => undefined)
    return
  }
  const settingKey = t.dataset.setting as keyof Settings | undefined
  if (settingKey) {
    if (settingKey === 'speed') { const v = Number(t.value); void safe(async () => { await api.setSpeed(v); await saveSettings({ speed: v }); toast(`Speed ${v}x`) }); return }
    if (settingKey === 'eqPreset') {
      void saveSettings({ eqPreset: t.value, equalizerGains: gainsToCsv(EQ_PRESETS[t.value] ?? EQ_PRESETS.Flat) }).then(() => void render())
    } else if (settingKey === 'outputDevice') {
      // Audit S1: re-enumerate devices first so the picked label resolves even
      // when the device was plugged in after startup.
      void safe(async () => {
        const devs = await api.refreshDevices()
        if (devs.join('\u0000') !== audioDevices.join('\u0000')) { audioDevices = devs; void render() }
        await saveSettings({ outputDevice: t.value })
      })
    } else void saveSettings({ [settingKey]: t.value } as Partial<Settings>)
    return
  }
  if (t.hasAttribute('data-accent-custom')) { void saveSettings({ accent: t.value }).then(() => void render()); return }
})
app.addEventListener('toggle', (e) => {
  const d = e.target as HTMLDetailsElement
  if (d.dataset?.more) { if (d.open) moreOpen.add(d.dataset.more); else moreOpen.delete(d.dataset.more) }
}, true)
app.addEventListener('submit', (e) => {
  const form = e.target as HTMLFormElement
  if (form.id === 'topSearchForm') {
    e.preventDefault()
    const input = $('#topSearch') as HTMLInputElement
    const v = input.value.trim()
    window.clearTimeout(searchDebounce)
    dismissSearchSuggestions()
    if (parseLink(v)) toast('Resolving link…')
    go(`#/search?q=${encodeURIComponent(v)}`)
  }
  if (form.id === 'addFolderForm') {
    e.preventDefault()
    const input = $('#folderInput') as HTMLInputElement
    const path = input.value.trim()
    if (!path) return
    if (settings.libraryFolders.includes(path)) { toast('Folder already added'); return }
    void saveSettings({ libraryFolders: [...settings.libraryFolders, path] }).then(() => { toast('Folder added'); void render() })
  }
})
app.addEventListener('paste', (e: ClipboardEvent) => {
  const t = e.target as HTMLInputElement
  if (t.id !== 'topSearch') return
  const text = e.clipboardData?.getData('text') ?? ''
  // The paste itself fires an 'input' event next, which drives the search;
  // resolving here too double-fired open_link for pasted links.
  if (parseLink(text.trim())) toast('Link detected — resolving…')
})

/* Up next in the full player: drag a handle, or use the arrow keys on it. */
const parseRow = (value = '') => /^(.+):(\d+)$/.exec(value)
let activeDrag: { pointer: number; row: string; x: number; y: number; queue: Track[] | undefined; moved: boolean } | null = null
let dropHighlight: HTMLElement | null = null
function highlightDrop(row: HTMLElement | null) {
  if (dropHighlight === row) return
  dropHighlight?.classList.remove('drop-target')
  dropHighlight = row
  dropHighlight?.classList.add('drop-target')
}
function moveRow(list: string, from: number, to: number) {
  if (to < 0 || from === to) return
  void safe(async () => {
    if (list === 'q') {
      if (to < (player?.queue.length ?? 0)) await api.moveQueueItem(from, to)
    } else {
      await api.moveTrackInPlaylist(list, from, to)
      playlistsData = null
      void render()
    }
  })
}
app.addEventListener('pointerdown', (e) => {
  if (e.button !== 0 || activeDrag) return
  const handle = (e.target as Element).closest<HTMLElement>('[data-drag]')
  const row = handle?.dataset.drag
  if (!row || !handle) return
  handle.focus({ preventScroll: true })
  handle.setPointerCapture(e.pointerId)
  activeDrag = { pointer: e.pointerId, row, x: e.clientX, y: e.clientY, queue: player?.queue, moved: false }
})
function dropRowAt(e: PointerEvent, source: string) {
  const row = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('[data-drop]')
  return row && parseRow(row.dataset.drop)?.[1] === parseRow(source)?.[1] ? row : null
}
app.addEventListener('pointermove', (e) => {
  const drag = activeDrag
  if (!drag || drag.pointer !== e.pointerId) return
  drag.moved ||= Math.hypot(e.clientX - drag.x, e.clientY - drag.y) >= 5
  if (drag.moved) highlightDrop(dropRowAt(e, drag.row))
})
app.addEventListener('lostpointercapture', (e) => {
  if (activeDrag?.pointer !== e.pointerId) return
  activeDrag = null
  highlightDrop(null)
})
app.addEventListener('pointerup', (e) => {
  const drag = activeDrag
  if (!drag || drag.pointer !== e.pointerId) return
  activeDrag = null
  highlightDrop(null)
  if (!drag.moved) return
  const from = parseRow(drag.row)
  const to = parseRow(dropRowAt(e, drag.row)?.dataset.drop)
  if (!from || !to) return
  const queue = player?.queue
  if (from[1] === 'q' && drag.queue !== queue &&
      (!queue || queue.length !== drag.queue?.length || queue.some((track, i) => track.id !== drag.queue?.[i]?.id))) {
    toast('Queue changed. Drag again.')
    return
  }
  moveRow(from[1], Number(from[2]), Number(to[2]))
})
app.addEventListener('keydown', (e) => {
  const position = parseRow((e.target as Element).closest<HTMLElement>('[data-drag]')?.dataset.drag)
  if (!position || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return
  e.preventDefault(); e.stopPropagation()
  const from = Number(position[2])
  moveRow(position[1], from, from + (e.key === 'ArrowUp' ? -1 : 1))
})

/* Keyboard shortcuts */
document.addEventListener('keydown', (e) => {
  const target = e.target as HTMLElement
  const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName) || target.isContentEditable
  const mod = e.ctrlKey || e.metaKey
  // UI-AUDIT-2 C14: a modal dialog owns the keyboard — Ctrl+K / Ctrl+, / F11
  // must not navigate behind it (Escape still reaches the handler below and
  // closes the dialog; native <dialog> cancel handles it regardless).
  if (target.id === 'palInput' && ['ArrowDown', 'ArrowUp', 'Enter'].includes(e.key)) {
    e.preventDefault()
    if (e.key === 'Enter') runPalette(palAt)
    else if (palHits.length) { palAt = (palAt + (e.key === 'ArrowDown' ? 1 : -1) + palHits.length) % palHits.length; paintPalette() }
    return
  }
  if ($('dialog[open]') && e.key !== 'Escape') return
  if (mod && ['k', 'p'].includes(e.key.toLowerCase())) { e.preventDefault(); openPalette(); return }
  if (mod && e.key.toLowerCase() === 'f') { e.preventDefault(); ($('#topSearch') as HTMLInputElement | null)?.focus(); ($('#topSearch') as HTMLInputElement | null)?.select(); return }
  if (mod && e.key === ',') { e.preventDefault(); go('#/settings/appearance'); return }
  if (mod && e.key.toLowerCase() === 'l') { e.preventDefault(); go('#/library'); return }
  if (e.altKey && !e.ctrlKey && !e.metaKey) {
    const alt = e.key.toLowerCase()
    if (alt === 'h') { e.preventDefault(); go('#/home'); return }
    if (alt === 'd') { e.preventDefault(); go('#/discover'); return }
    if (alt === 'l') { e.preventDefault(); go('#/library'); return }
    if (alt === 'arrowleft') { e.preventDefault(); history.back(); return }
    if (alt === 'arrowright') { e.preventDefault(); history.forward(); return }
  }
  if (e.key === 'F11') { e.preventDefault(); if (!e.repeat) changeFullscreen(); return }
  if (mod && e.key.toLowerCase() === 'b') {
    e.preventDefault()
    sideCollapsed = !sideCollapsed
    try { localStorage.setItem('k4.sideCollapsed', sideCollapsed ? '1' : '0') } catch { /* ignore */ }
    paintCollapsed()
    return
  }
  // UI-AUDIT C4: the settings-search listbox is keyboard-navigable — ArrowDown/
  // ArrowUp move focus between hits, Enter activates the focused one.
  if ((target.id === 'setSearch' || target.classList.contains('set-hit')) && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
    const hits = $$('#setSearchResults .set-hit')
    if (!hits.length) return
    e.preventDefault()
    const i = target.classList.contains('set-hit') ? hits.indexOf(target) : -1
    if (e.key === 'ArrowDown') hits[Math.min(hits.length - 1, i + 1)].focus({ preventScroll: true })
    else if (i <= 0) ($('#setSearch') as HTMLInputElement | null)?.focus({ preventScroll: true })
    else hits[i - 1].focus({ preventScroll: true })
    return
  }
  if (target.id === 'setSearch' && e.key === 'Enter') {
    const hits = $$('#setSearchResults .set-hit')
    if (hits.length) { e.preventDefault(); hits[0].click() }
    return
  }
  // Audit S2: context menus are arrow-key navigable like the Compose originals.
  if (target.classList.contains('row-menu-item') && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
    const menu = target.closest('[role="menu"]')
    const items = menu ? $$('.row-menu-item:not([disabled]):not(.is-disabled)', menu) : []
    if (items.length) {
      e.preventDefault()
      const i = items.indexOf(target)
      const next = items[e.key === 'ArrowDown' ? Math.min(items.length - 1, i + 1) : Math.max(0, i - 1)]
      next.focus({ preventScroll: true })
    }
    return
  }
  if (target.id === 'topSearch' && e.key === 'ArrowDown' && sugOpen) {
    const first = document.querySelector<HTMLElement>('.sug-item')
    if (first) { e.preventDefault(); first.focus({ preventScroll: true }); return }
  }
  if (target.classList.contains('sug-item') && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
    e.preventDefault()
    const items = [...document.querySelectorAll<HTMLElement>('.sug-item')]
    const i = items.indexOf(target)
    const next = items[e.key === 'ArrowDown' ? Math.min(items.length - 1, i + 1) : Math.max(0, i - 1)]
    next?.focus({ preventScroll: true })
    return
  }
  if (e.key === 'Escape') {
    if (sugOpen && (target.id === 'topSearch' || target.classList.contains('sug-item'))) {
      e.preventDefault()
      sugOpen = false
      suggestions = []
      paintSugDrop()
      if (target.classList.contains('sug-item')) ($('#topSearch') as HTMLInputElement | null)?.focus()
      return
    }
    const menuOpen = !$('#rowMenu')?.hidden || !$('#deviceMenu')?.hidden
    if (menuOpen) { e.preventDefault(); closeMenus(); menuAnchor?.focus(); menuAnchor = null; return }
    const dlg = $('dialog[open]') as HTMLDialogElement | null
    if (dlg?.id === 'dlgUpdate' && updateDownloading) {
      e.preventDefault()
      void safe(async () => { await api.updateCancel() })
      return
    }
    if (dlg) { dlg.close(); return }
    if (typing) { (target as HTMLInputElement).blur(); return }
    if (route.name === 'now-playing') { history.back(); return }
    if (fullscreen) { e.preventDefault(); changeFullscreen(false); return }
    if (route.name !== 'home') { history.back(); return }
  }
  if (typing) return
  if (route.name === 'settings' && target.closest('.set-layout') && !mod && e.key.startsWith('Arrow')) return
  const k = e.key
  switch (k) {
    case ' ': if (!e.repeat && !target.closest('button, a, [role="button"]')) { e.preventDefault(); void safe(() => api.togglePlay()) } break
    case '/': {
      e.preventDefault()
      go(searchState.q ? `#/search?q=${encodeURIComponent(searchState.q)}` : '#/search')
      requestAnimationFrame(() => {
        const input = $('#topSearch') as HTMLInputElement | null
        input?.focus()
        input?.select()
      })
      break
    }
    // Original parity (Main.kt): plain arrows seek ±5s; Ctrl+arrows skip track.
    case 'ArrowRight': e.preventDefault(); if (e.ctrlKey) void safe(() => api.next()); else if (player?.track) void safe(() => api.seek(player!.position + 5)); break
    case 'ArrowLeft': e.preventDefault(); if (e.ctrlKey) void safe(() => api.previous()); else if (player?.track) void safe(() => api.seek(player!.position - 5)); break
    // Original parity (Main.kt): plain Up/Down step volume ±5%.
    case 'ArrowUp': if (!e.ctrlKey) { e.preventDefault(); void safe(() => api.setVolume((player?.volume ?? 0.8) + 0.05)) } break
    case 'ArrowDown': if (!e.ctrlKey) { e.preventDefault(); void safe(() => api.setVolume((player?.volume ?? 0.8) - 0.05)) } break
    case '+': case '=': e.preventDefault(); void safe(() => api.setVolume((player?.volume ?? 0.8) + 0.05)); break
    case '-': case '_': e.preventDefault(); void safe(() => api.setVolume((player?.volume ?? 0.8) - 0.05)); break
    case 'MediaPlayPause': e.preventDefault(); void safe(() => api.togglePlay()); break
    case 'MediaTrackNext': e.preventDefault(); void safe(() => api.next()); break
    case 'MediaTrackPrevious': e.preventDefault(); void safe(() => api.previous()); break
    case 'n': case 'N': if (!e.repeat) void safe(() => api.next()); break
    // Original parity (Main.kt): B cycles the A-B loop (mark A / mark B / clear).
    case 'b': case 'B': if (!e.repeat) void safe(cycleAb); break
    case 'm': case 'M': if (!e.repeat) void safe(async () => { await api.setMuted(!(player?.muted ?? false)) }); break
    case 's': case 'S': if (!e.repeat) void safe(async () => { await api.setShuffle(!(player?.shuffle ?? false)) }); break
    case 'r': case 'R':
      if (!e.repeat && player?.track) { e.preventDefault(); openRepeatOptions() }
      break
    case 'l': case 'L': if (player?.track && !e.repeat) { const t = player.track; const key = `like:${t.id}`; if (once(key)) void api.toggleLike(t).then((liked) => markLiked(t.id, liked)).catch((err) => toast(errMsg(err))).finally(() => doneOnce(key)) } break
    case 'q': case 'Q': if (!e.repeat) { queuePanelOn = !queuePanelOn; void render() } break
    case 'f': case 'F': if (!e.repeat) { if (route.name === 'now-playing') history.back(); else go('#/now-playing') } break
    case '?': openDlg('#dlgShortcuts'); break
  }
})

window.addEventListener('hashchange', () => void render())

/* --------------------------------------------------------------- init */
async function init() {
  app.addEventListener('cancel', (event) => {
    if (!updateDownloading || event.target !== $('#dlgUpdate')) return
    event.preventDefault()
    void safe(async () => { await api.updateCancel() })
  }, true)
  try { settings = { ...DEFAULT_SETTINGS, ...(await api.getSettings()) } } catch { settings = { ...DEFAULT_SETTINGS } }
  settings.sidebarCollapsed = sideCollapsed
  savedSettings = settings
  applySettings()
  const [devices, initialPlayer, initialPlaylists, downloads] = await Promise.all([
    api.getAudioDevices().catch(() => []), api.getPlayerState().catch(() => null),
    api.getPlaylists().catch(() => null), api.getDownloadsState().catch(() => null),
  ])
  audioDevices = devices
  player = initialPlayer
  playlistsData ??= initialPlaylists
  if (downloads) {
    for (const d of downloads.transfers) downloadMap.set(d.track.id, { phase: d.phase, fraction: d.totalBytes ? Math.min(1, d.bytes / d.totalBytes) : null, title: d.track.title })
    for (const f of downloads.failed) downloadFailed.set(f.id, { message: f.message, title: f.track.title })
    for (const id of downloads.doneIds) { const t = findTrackById(id); if (t) t.downloaded = true }
  }
  let queueNeedsRefresh = false
  const refreshQueue = () => {
    if (queueNeedsRefresh && !$('dialog[open]')) {
      queueNeedsRefresh = false
      if (route.name === 'queue' || route.name === 'now-playing' || queuePanelOn) void render()
    }
  }
  app.addEventListener('close', refreshQueue, true)
  api.subscribePlayer((s) => {
    const previous = player
    updatePlayerUI(s)
    if (previous && (previous.queueIndex !== s.queueIndex || previous.track?.id !== s.track?.id ||
      (previous.queue !== s.queue && (previous.queue.length !== s.queue.length ||
        s.queue.some((track, index) => track.id !== previous.queue[index].id))))) {
      queueNeedsRefresh = true
      refreshQueue()
    }
  })
  api.onDownloadProgress((p) => {
    const prev = downloadMap.get(p.id)
    downloadMap.set(p.id, { phase: p.phase, fraction: p.fraction, title: prev?.title ?? findTrackById(p.id)?.title ?? '' })
    downloadFailed.delete(p.id)
    paintDownloadCell(p.id)
    const bar = $(`[data-dl-bar="${CSS.escape(p.id)}"]`) as HTMLProgressElement | null
    if (bar && p.fraction != null) { bar.value = p.fraction * (bar.max = 1); const note = bar.previousElementSibling; if (note) note.textContent = `${Math.round(p.fraction * 100)}%` }
  })
  api.onDownloadEvent((id, error) => {
    const title = downloadMap.get(id)?.title ?? findTrackById(id)?.title ?? ''
    downloadMap.delete(id)
    if (error !== undefined) {
      downloadFailed.set(id, { message: error, title })
      paintDownloadCell(id)
      dismissed.delete(id)
      if (route.name === 'downloads') void render()
      toast(`Download failed${title ? ` for “${title}”` : ''}: ${error}`)
    } else {
      markDownloadedUI(id)
      paintDownloadCell(id)
      if (title) toast(`Downloaded “${title}”`)
      // UI-AUDIT-2 C7: #/downloads is the builtin route (route.param is
      // undefined there) — the condition used to never fire, so a track that
      // finished while the user sat on Downloads never appeared.
      if (route.name === 'downloads' || (route.name === 'playlist' && route.param === 'downloads')) void render()
    }
  })
  api.getVersion().then((v) => { versionText = v; $$('[data-version]').forEach((e) => { e.textContent = v }) }).catch(() => {})
  // UI-AUDIT C12: a shared link passed at second launch should start playback
  // when the backend handles it; only fall back to search when it doesn't.
  const openSharedLink = (text: string) => {
    const q = text.trim()
    if (!q) return
    const link = parseLink(q)
    const page = link && pageOfLink(link)
    if (page) { go(page); return }
    void api.openLink(q).then((handled) => {
      if (handled) toast('Opened shared link')
      else { toast('Opened shared link'); go(`#/search?q=${encodeURIComponent(q)}`) }
    }).catch((error) => {
      toast(`Could not open shared link: ${errMsg(error)}`)
      go(`#/search?q=${encodeURIComponent(q)}`)
    })
  }
  api.onOpenLink(openSharedLink)
  api.onNotice(toast)
  api.onUpdateProgress((part) => { const bar = $('#updateBar') as HTMLProgressElement | null; if (bar) { bar.hidden = false; bar.value = part } })
  window.setTimeout(() => void lookForUpdate(), 8000)
  window.setInterval(() => void lookForUpdate(), 6 * 60 * 60 * 1000)
  // The island's song was clicked.
  api.onOpenPlayer(() => { if (route.name !== 'now-playing') go('#/now-playing') })
  api.onLibraryChanged((reason) => {
    if (reason === 'history') {
      homeData = null
      void refreshListeningActivity()
      return
    }
    if (reason === 'restore' || reason === 'transfer' || reason === 'song-delete') void refreshListeningActivity()
    libraryData = null; homeData = null; savedCards = null
    // Bursts (a scan, an import) end in one refresh. The old playlists stay on screen until the new ones are here.
    window.clearTimeout(refreshTimer)
    refreshTimer = window.setTimeout(async () => {
      playlistsData = await api.getPlaylists().catch(() => playlistsData)
      if (['library', 'playlists', 'home', 'playlist', 'favorites', 'downloads', 'history', 'local', 'top'].includes(route.name) && !$('dialog[open]')) void render()
    }, 250)
  })
  // Keyboard resize for the two drag handles (pointer drags below stay).
  app.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return
    const t = e.target as HTMLElement
    const d = e.key === 'ArrowRight' ? 16 : -16
    if (t.closest?.('.side-resize')) {
      e.preventDefault()
      sideWidth = Math.max(220, Math.min(420, sideWidth + d))
      document.documentElement.style.setProperty('--side-w', `${sideWidth}px`)
      $('.shell')?.style.setProperty('--side-w', `${sideWidth}px`)
      try { localStorage.setItem('k4.sideW', String(sideWidth)) } catch { /* ignore */ }
    } else if (t.closest?.('.panel-resize')) {
      e.preventDefault()
      panelWidth = Math.max(280, Math.min(560, panelWidth - d))
      document.documentElement.style.setProperty('--panel-w', `${panelWidth}px`)
      try { localStorage.setItem('k4.panelW', String(panelWidth)) } catch { /* ignore */ }
    }
  })
  // "Match Windows" follows OS light/dark flips live.
  try { matchMedia('(prefers-color-scheme: light)').addEventListener('change', () => { if (settings.themeMode === 'system') applySettings() }) } catch { /* older engines: apply-time read only */ }
  matchMedia('(forced-colors: active)').addEventListener('change', () => applySettings())
  // Skip link: focus <main> without setting location.hash (that would re-route).
  $('.skip-link')?.addEventListener('click', (e) => { e.preventDefault(); $('#main')?.focus() })
  // Sidebar drag-resize (220–420px, like Shell.kt). The handle is re-created on
  // every render, so this listener is delegated through #app.
  app.addEventListener('pointerdown', (e) => {
    const handle = (e.target as HTMLElement).closest?.('[data-action="side-resize"]')
    if (!handle) return
    e.preventDefault()
    const startX = e.clientX
    const startW = sideWidth
    const move = (ev: PointerEvent) => {
      sideWidth = Math.max(220, Math.min(420, startW + (ev.clientX - startX) / (settings.uiScale / 100)))
      document.documentElement.style.setProperty('--side-w', `${sideWidth}px`)
      $('.shell')?.style.setProperty('--side-w', `${sideWidth}px`)
    }
    const up = () => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', up)
      try { localStorage.setItem('k4.sideW', String(sideWidth)) } catch { /* ignore */ }
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', up)
  })
  // The lyrics / up next panel: drag its left edge.
  app.addEventListener('pointerdown', (e) => {
    if (!(e.target as HTMLElement).closest?.('.panel-resize')) return
    e.preventDefault()
    const startX = e.clientX, startW = panelWidth
    const move = (ev: PointerEvent) => { panelWidth = Math.max(280, Math.min(560, startW - (ev.clientX - startX) / (settings.uiScale / 100))); document.documentElement.style.setProperty('--panel-w', `${panelWidth}px`) }
    const up = () => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', up)
      try { localStorage.setItem('k4.panelW', String(panelWidth)) } catch { /* ignore */ }
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', up)
  })
  document.documentElement.style.setProperty('--panel-w', `${panelWidth}px`)
  if (sideWidth !== 280) document.documentElement.style.setProperty('--side-w', `${sideWidth}px`)
  await render()
  if (await api.confirmMainWindowReady().catch(() => false)) {
    toast('K4 Audio opened in software mode after the previous graphics startup failed. You can re-enable hardware acceleration in Settings.')
  }
  const link = await api.startupLink().catch(() => null)
  if (link) openSharedLink(link)
}
void init().catch((e) => toast(`Failed to start: ${errMsg(e)}`))
