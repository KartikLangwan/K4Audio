import { artworkUrl, youtubeCover } from './cover'

/**
 * Single backend boundary for the whole UI.
 *
 * Real contract: windows-tauri/API.md (Rust + Tauri v2). Command names and
 * argument shapes below match it exactly (player_play, search_all,
 * library_list_songs, playlists_list, get_settings/update_settings, ...).
 * The UI keeps its own normalized Track/PlayerState/Settings shapes; this
 * module is the only place that knows the wire formats (BackendTrack etc.).
 *
 * In a plain browser (no Tauri internals) every call falls back to the
 * in-memory mock below, so the UI runs standalone. Mock playback is a
 * timer-driven fake player persisted (settings/likes) in localStorage.
 */

export interface Track {
  id: string
  title: string
  artist: string
  album?: string
  duration: number // seconds
  artwork?: string
  hue: number
  source?: string
  liked?: boolean
  downloaded?: boolean
  // BackendTrack passthrough fields, kept when converting back for invoke().
  artists?: string | null
  artistNames?: string[]
  artistIds?: string[]
  albumId?: string | null
  thumbnailUrl?: string | null
  durationMs?: number | null
  explicit?: boolean
}

export interface Playlist {
  id: string // 'favorites' | 'downloads' | 'history' | 'album:<name>' | stringified numeric backend id
  title: string
  description?: string
  tracks: Track[]
  hue: number
  artwork?: string
  kind?: 'built-in' | 'user'
  /** Known before the songs are loaded. */
  songCount?: number
}

export interface Artist { id: string; name: string; hue: number; listeners: string }

export interface HomeData {
  quickPicks: Track[]
  trending: Track[]
  recentlyPlayed: Playlist[]
  madeForYou: Playlist[]
}

export interface SearchResults {
  tracks: Track[]
  albums: Playlist[]
  playlists: Playlist[]
  artists: Artist[]
}

export type RepeatMode = 'off' | 'all' | 'one'

export interface PlayerState {
  track: Track | null
  queue: Track[]
  queueIndex: number
  playing: boolean
  position: number // seconds
  duration: number // seconds
  volume: number // 0..1
  muted: boolean
  shuffle: boolean
  repeat: RepeatMode
  buffering?: boolean
  /** Why the current song does not play, once every source has failed. */
  error?: string | null
  waitingForNetwork?: boolean
  sleepAtMs?: number | null
}

/** An album, artist, playlist or mood that opens its own page (browse.rs `Card`). */
export interface Card {
  kind: 'album' | 'artist' | 'playlist' | 'mood'
  id: string
  params: string | null
  title: string
  subtitle: string | null
  thumbnailUrl: string | null
  color?: string | null
}
export interface Shelf { title: string; cards: Card[]; tracks: Track[] }
export interface RadioSeed { videoId: string | null; playlistId: string | null; params: string | null }
export interface Page {
  id: string
  kind: Card['kind']
  title: string
  subtitle: string | null
  description: string | null
  thumbnailUrl: string | null
  tracks: Track[]
  shelves: Shelf[]
  shuffle: RadioSeed | null
  radio: RadioSeed | null
}
export interface WantedSong { title: string; artist: string; durationMs: number | null }
export interface Lyrics { plain: string; synced: string }
export interface SavedCard { kind: string; id: string; title: string; subtitle: string | null; thumbnailUrl: string | null; savedAtMs: number }
export type TransferState =
  | { status: 'idle' | 'noNetwork' | 'expired' }
  | { status: 'waiting'; invite: string; qr: string[]; untilMs: number }
  | { status: 'done'; likes: number; playlists: number; songs: number }

export interface Settings {
  themeMode: 'dark' | 'light' | 'system'
  scheme: string
  accent: string // '' = scheme accent
  glass: boolean
  glassStrength: number // legacy 0..100; superseded by blurLevel (1|2, the only two levels)
  blurLevel: number // 1 = subtle, 2 = standard
  motionIntensity: string // 'full' | 'subtle'
  sheen: boolean
  reduceMotion: boolean
  microAnimations: boolean
  compactRows: boolean
  // Real backend keys (API.md Settings); persisted via update_settings.
  smartFallback: boolean
  ytCookies: string // 'None' | 'Chrome' | 'Edge' | 'Firefox'
  persistentQueue: boolean
  minimizeToTray: boolean
  speed: number // live via player_set_speed; excluded from generic saveSettings patch
  gapless: boolean
  crossfade: number // seconds 0..12
  normalizeVolume: boolean
  resumePlayback: boolean // backend key: resumeOnStart
  audioQuality: string // UI label; backend enum: 'High' | 'Balanced' | 'DataSaver'
  outputDevice: string // UI label ('System default' ...); backend key: audioDevice ('auto' | 'wasapi/{...}')
  eqEnabled: boolean
  eqPreset: string
  eqBands: number[] // 5 gains -12..12
  bassBoost: number // 0..100
  spatial: boolean
  loudnessNormalize: boolean
  // Real audio-effects keys (API.md Settings, Kotlin AudioEffects): applied to the
  // live mpv `af` chain by update_settings on every save.
  equalizerEnabled: boolean
  equalizerGains: string // 10 comma-separated dB gains, 31 Hz…16 kHz, -12..12
  wideStage: number // 0..100
  reverb: 'None' | 'SmallRoom' | 'LargeHall'
  volumeNormalization: boolean
  skipSilence: boolean
  pitch: number // 0.5..2
  // UI-owned keys that ride update_settings pass-through (Kotlin parity).
  uiFont: 'poppins' | 'system'
  uiScale: number // 90 | 100 | 110 | 125
  cornerRadius: number // 8 | 22 | 34
  sidebarCollapsed: boolean
  sidebarPlaylists: boolean
  libraryFolders: string[] // backend key: localFolders (comma-separated)
  downloadQuality: string
  autoScan: boolean
  cacheMb: number
  importedColorSchemes?: ImportedScheme[] // backend settings.extra (scheme_import), max 8
  // Same keys as the old app's settings.json.
  discordPresence: boolean
  sponsorBlockEnabled: boolean
  startMinimizedOnStartup: boolean
  syncAccentWithArtwork: boolean
  isShowingSynchronizedLyrics: boolean
  backgroundStyle: string // 'Scheme' | 'GlowAura' | 'BlurredArtwork' | 'PureBlack' | 'Accent' | 'Image'
  backgroundImage: string
  backdropBlur: number // px
  backdropDim: number // percent
  playerDockEnabled: boolean // music island
  islandHoverOpen: boolean
  islandHideFullscreen: boolean
  islandHideIdle: boolean
  islandPosition: 'Left' | 'Center' | 'Right'
  islandArtwork: boolean
  islandAnimations: boolean
  islandAnnounceNext: boolean
  navPosition: string // 'Side' | 'Bottom'
  hiddenNav: string // 'Discover,Search,Library': buttons not shown
  panelOpacity: number // 15..100 %
  tintPanels: boolean
  artistGlow: boolean
  oledBlack: boolean
  kineticLyrics: boolean
  hardwareAcceleration: boolean // read by the backend at start
}

export interface UpdateInfo { current: string; latest: string; newer: boolean; url: string; notes: string; installable: boolean }

export interface ImportedScheme {
  name: string
  light: boolean
  colors: Record<string, string> // '#rrggbb' values; 15 Spicetify keys + bg/line/card/accent aliases
}

export interface YtdlpVersion {
  installed: string | null
  latest: string | null
  outdated: boolean
}

const SCHEME_COLOR_KEYS = [
  'text', 'subtext', 'main', 'sidebar', 'player', 'card', 'shadow', 'selected-row',
  'button', 'button-active', 'button-disabled', 'tab-active', 'notification',
  'notification-error', 'misc', 'bg', 'line', 'card', 'accent',
]
const HEX6 = /^#[0-9a-f]{6}$/i
/** Strict guard for persisted/imported schemes (settings.extra is never trusted):
 *  sane name, only known keys whose values are #rrggbb, core tokens (derived
 *  from main/text/button aliases when absent), dedup by name, cap 8. */
export function sanitizeImportedSchemes(v: unknown): ImportedScheme[] {
  if (!Array.isArray(v)) return []
  const out: ImportedScheme[] = []
  for (const e of v) {
    if (!e || typeof e !== 'object') continue
    const r = e as Record<string, unknown>
    const name = typeof r.name === 'string' ? r.name.trim() : ''
    if (!name || name.length > 128 || /[\u0000-\u001f\u007f]/.test(name)) continue
    if (!r.colors || typeof r.colors !== 'object' || Array.isArray(r.colors)) continue
    const colors: Record<string, string> = {}
    for (const [k, val] of Object.entries(r.colors as Record<string, unknown>)) {
      if (SCHEME_COLOR_KEYS.includes(k) && typeof val === 'string' && HEX6.test(val)) colors[k] = val.toLowerCase()
    }
    colors.bg ??= colors.main; colors.line ??= colors.text; colors.accent ??= colors.button
    if (!colors.bg || !colors.line || !colors.card || !colors.accent) continue
    const light = typeof r.light === 'boolean' ? r.light : (() => {
      const n = parseInt(colors.bg.slice(1), 16)
      return (0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255 > 0.62
    })()
    const scheme = { name, light, colors }
    const at = out.findIndex((s) => s.name === name)
    if (at >= 0) out[at] = scheme
    else if (out.length < 8) out.push(scheme)
  }
  return out
}

export const BACKGROUNDS: Array<[string, string]> = [
  ['BlurredArtwork', 'Blurred artwork'], ['LiquidCanvas', 'Liquid Canvas'], ['GlowAura', 'Glow'], ['MidnightNeon', 'Midnight Neon'], ['Alpine', 'Alpine'],
  ['Aurora', 'Aurora'], ['BlueHour', 'Blue Hour'], ['Studio', 'Listening Studio'],
  ['PureBlack', 'Pure black'], ['Accent', 'Accent'], ['Image', 'My picture'],
]

export const DEFAULT_SETTINGS: Settings = {
  themeMode: 'dark', scheme: 'k4-dark', accent: '',
  glass: true, glassStrength: 70, blurLevel: 2, motionIntensity: 'full',
  sheen: true, reduceMotion: false, microAnimations: true, compactRows: false,
  smartFallback: true, ytCookies: 'None', persistentQueue: true, minimizeToTray: true, speed: 1,
  gapless: true, crossfade: 2, normalizeVolume: false, resumePlayback: true,
  audioQuality: 'High', outputDevice: 'System default',
  eqEnabled: false, eqPreset: 'Flat', eqBands: [0, 0, 0, 0, 0], bassBoost: 0,
  spatial: false, loudnessNormalize: true,
  equalizerEnabled: false, equalizerGains: '0,0,0,0,0,0,0,0,0,0', wideStage: 0,
  reverb: 'None', volumeNormalization: true, skipSilence: false, pitch: 1,
  uiFont: 'poppins', uiScale: 100, cornerRadius: 22, sidebarCollapsed: false, sidebarPlaylists: true,
  // UI-AUDIT-2 C5: no demo path here — resetting must never write (let alone
  // approve) a fake folder like C:\Users\you\Music into the user's settings.
  libraryFolders: [], downloadQuality: '320 kbps', autoScan: true, cacheMb: 412,
  discordPresence: true, sponsorBlockEnabled: false, startMinimizedOnStartup: true,
  syncAccentWithArtwork: false, isShowingSynchronizedLyrics: true,
  backgroundStyle: 'GlowAura', backgroundImage: '', backdropBlur: 45, backdropDim: 55,
  playerDockEnabled: true, islandHoverOpen: true, islandHideFullscreen: false,
  islandHideIdle: false, islandPosition: 'Center', islandArtwork: true, islandAnimations: true, islandAnnounceNext: false,
  navPosition: 'Side', hiddenNav: '', panelOpacity: 70, tintPanels: true, artistGlow: true, oledBlack: false,
  kineticLyrics: true, hardwareAcceleration: true,
}

const win = window as unknown as Record<string, unknown>
export const isTauri = '__TAURI_INTERNALS__' in win || '__TAURI__' in win
export const backendMode = isTauri ? 'tauri' : 'mock'

/** Files on this PC (covers of local songs, a wallpaper) are only reachable through Tauri's asset address. */
export function fileUrl(path: string): string {
  if (!isTauri) return path
  return `http://asset.localhost/${encodeURIComponent(path)}`
}
export const providerArtwork = (value: string | null | undefined) => artworkUrl(value, fileUrl)

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const mod = await import('@tauri-apps/api/core')
  try {
    return await mod.invoke<T>(cmd, args)
  } catch (e) {
    // Rust commands reject with a plain string; normalize once here so every
    // caller's `(e as Error).message` toast works.
    throw e instanceof Error ? e : new Error(String(e))
  }
}

/** Run a real command when in Tauri; in a browser use the mock instead. Errors propagate so the UI can toast them. */
async function call<T>(cmd: string, args: Record<string, unknown> | undefined, mock: () => T): Promise<T> {
  if (!isTauri) return mock()
  try {
    return await invoke<T>(cmd, args)
  } catch (e) {
    console.error(`[api] ${cmd} failed`, e)
    throw e instanceof Error ? e : new Error(String(e))
  }
}

async function listenEvent<T>(event: string, cb: (payload: T) => void): Promise<() => void> {
  if (!isTauri) return () => undefined
  try {
    const mod = await import('@tauri-apps/api/event')
    const un = await mod.listen<T>(event, (e) => cb(e.payload))
    return un
  } catch (e) {
    console.error(`[api] listen ${event} failed`, e)
    return () => undefined
  }
}

// ------------------------------------------------------------ wire types

interface BackendTrack {
  id: string
  title: string
  artists: string | null
  album: string | null
  durationText: string | null
  durationMs: number | null
  thumbnailUrl: string | null
  explicit: boolean
  albumId: string | null
  artistIds: string[]
  artistNames: string[]
}

interface BackendPlayerState {
  repeatMode?: 'Off' | 'All' | 'One'
  /** null in events when it is the same queue as last time. */
  queue: BackendTrack[] | null
  index: number
  current: BackendTrack | null
  playing: boolean
  buffering?: boolean
  durationSeconds: number
  positionSeconds: number
  error?: string | null
  source?: string | null
  sleepAtMs?: number | null
  waitingForNetwork?: boolean
}

interface BackendPlaylistSummary { id: number; name: string; songCount: number; createdAtMs: number; thumbnailUrl: string | null }
interface BackendPlaylistDetail { id: number; name: string; createdAtMs: number; tracks: BackendTrack[] }
interface BackendDownloadsState { doneIds: string[]; transfers?: unknown[]; failed?: unknown[] }

function hashCode(s: string): number {
  let h = 0
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0
  return Math.abs(h)
}

function parseDurationText(v: unknown): number {
  if (typeof v !== 'string') return 0
  const parts = v.split(':').map((p) => Number(p))
  if (!parts.length || parts.some((n) => !Number.isFinite(n) || n < 0)) return 0
  return parts.reduce((a, n) => a * 60 + n, 0)
}

const saneSeconds = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) && v > 0 ? v : 0)

function fmtDurationText(seconds: number): string | null {
  if (!seconds || !Number.isFinite(seconds) || seconds <= 0) return null
  const s = Math.round(seconds)
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), ss = s % 60
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${String(ss).padStart(2, '0')}` : `${m}:${String(ss).padStart(2, '0')}`
}

function sourceOfId(id: string): string | undefined {
  if (id.startsWith('spotify:')) return 'Spotify'
  if (id.startsWith('saavn:')) return 'JioSaavn'
  if (id.startsWith('local:')) return 'Local'
  return undefined
}

/** Every track the UI has ever seen, by id — needed for library_toggle_like {track}. */
const trackRegistry = new Map<string, Track>()
/** Audit S4: the registry is bounded — oldest entries are dropped past the cap
 *  so a long session can't grow it without limit (liked/downloaded lookups
 *  simply fall back to the passed object when an id has aged out). */
const TRACK_REGISTRY_CAP = 2000
function register(t: Track): Track {
  if (!trackRegistry.has(t.id) && trackRegistry.size >= TRACK_REGISTRY_CAP) {
    const oldest = trackRegistry.keys().next().value
    if (oldest !== undefined) trackRegistry.delete(oldest)
  }
  trackRegistry.set(t.id, t)
  return t
}

function normalizeTrack(raw: unknown): Track {
  const r = (raw ?? {}) as Record<string, unknown>
  const id = String(r.id ?? `track-${trackRegistry.size}`)
  const duration = saneSeconds(r.durationMs) / 1000 || saneSeconds(r.duration) || parseDurationText(r.durationText)
  const artistNames = Array.isArray(r.artistNames) ? r.artistNames.map(String) : []
  const artist = typeof r.artists === 'string' && r.artists
    ? r.artists
    : (typeof r.artist === 'string' && r.artist ? r.artist : artistNames.join(', ') || 'Unknown artist')
  const artwork = typeof r.thumbnailUrl === 'string' ? r.thumbnailUrl
    : typeof r.artwork === 'string' ? r.artwork
    : typeof r.artworkUrl === 'string' ? r.artworkUrl
    : typeof r.thumbnail === 'string' ? r.thumbnail
    : undefined
  const usableArtwork = providerArtwork(artwork)
  const likedAtMs = typeof r.likedAtMs === 'number' ? r.likedAtMs : null
  // BackendTrack carries no liked/downloaded; without this a player-state
  // event would silently un-like / un-download the current track. Only a
  // payload that actually carries the flag (SongRow likedAtMs, ...) overrides.
  const prev = trackRegistry.get(id)
  const hasLikedInfo = 'likedAtMs' in r || 'liked' in r || 'isFavorite' in r
  const hasDlInfo = 'downloaded' in r || 'isDownloaded' in r
  return register({
    id,
    title: String(r.title ?? r.name ?? 'Unknown title'),
    artist,
    album: typeof r.album === 'string' ? r.album : undefined,
    duration,
    hue: typeof r.hue === 'number' && Number.isFinite(r.hue) ? r.hue : hashCode(id) % 360,
    artwork: usableArtwork ?? providerArtwork(prev?.thumbnailUrl) ?? youtubeCover(id),
    source: typeof r.source === 'string' ? r.source : sourceOfId(id),
    liked: hasLikedInfo ? (likedAtMs !== null || Boolean(r.liked ?? r.isFavorite) || undefined) : prev?.liked,
    downloaded: hasDlInfo ? (Boolean(r.downloaded ?? r.isDownloaded) || undefined) : prev?.downloaded,
    artists: typeof r.artists === 'string' ? r.artists : null,
    artistNames,
    artistIds: Array.isArray(r.artistIds) ? r.artistIds.map(String) : [],
    albumId: typeof r.albumId === 'string' ? r.albumId : null,
    thumbnailUrl: usableArtwork ? artwork! : prev?.thumbnailUrl ?? null,
    durationMs: saneSeconds(r.durationMs) || (duration ? Math.round(duration * 1000) : null),
    explicit: Boolean(r.explicit),
  })
}

const asTracks = (v: unknown): Track[] => (Array.isArray(v) ? v.map(normalizeTrack) : [])

function toBackendTrack(t: Track): BackendTrack {
  register(t)
  return {
    id: t.id,
    title: t.title,
    artists: t.artists ?? (t.artist || null),
    album: t.album ?? null,
    durationText: fmtDurationText(t.duration),
    durationMs: t.durationMs ?? (t.duration ? Math.round(t.duration * 1000) : null),
    thumbnailUrl: t.thumbnailUrl ?? (t.artwork?.startsWith('https:') ? t.artwork : null),
    explicit: Boolean(t.explicit),
    albumId: t.albumId ?? null,
    artistIds: t.artistIds ?? [],
    artistNames: t.artistNames?.length ? t.artistNames : (t.artist ? [t.artist] : []),
  }
}

function summaryToPlaylist(s: BackendPlaylistSummary): Playlist {
  return {
    id: String(s.id), title: s.name, description: `${s.songCount} song${s.songCount === 1 ? '' : 's'}`,
    tracks: [], hue: hashCode(s.name) % 360, artwork: providerArtwork(s.thumbnailUrl), kind: 'user', songCount: s.songCount,
  }
}

function detailToPlaylist(d: BackendPlaylistDetail): Playlist {
  const tracks = asTracks(d.tracks)
  return {
    id: String(d.id), title: d.name,
    description: `${tracks.length} song${tracks.length === 1 ? '' : 's'}`,
    tracks, hue: hashCode(d.name) % 360, artwork: tracks[0]?.artwork, kind: 'user',
  }
}

function markDownloaded(tracks: Track[], doneIds: Set<string>): Track[] {
  if (!doneIds.size) return tracks
  return tracks.map((t) => { if (doneIds.has(t.id)) { t.downloaded = true; register(t) } return t })
}

// Player extras the backend PlayerState does not carry (volume/mute/shuffle/repeat live in settings).
let extrasLoaded = false
const extras = { volume: 0.8, muted: false, shuffle: false, repeat: 'off' as RepeatMode }

let lastQueue: Track[] = []
function normalizeBackendPlayer(r: BackendPlayerState): PlayerState {
  if (r.repeatMode) extras.repeat = repeatFromBackend(r.repeatMode)
  const queue = r.queue ? asTracks(r.queue) : lastQueue
  lastQueue = queue
  const idx = typeof r.index === 'number' ? r.index : -1
  const track = r.current ? normalizeTrack(r.current) : (idx >= 0 ? queue[idx] ?? null : null)
  return {
    track, queue, queueIndex: idx,
    playing: Boolean(r.playing),
    position: saneSeconds(r.positionSeconds),
    duration: saneSeconds(r.durationSeconds) || track?.duration || 0,
    volume: extras.volume, muted: extras.muted, shuffle: extras.shuffle, repeat: extras.repeat,
    buffering: Boolean(r.buffering), error: r.error ?? null,
    waitingForNetwork: Boolean(r.waitingForNetwork), sleepAtMs: r.sleepAtMs ?? null,
  }
}

let extrasPromise: Promise<void> | null = null
async function ensureExtras(): Promise<void> {
  if (extrasLoaded || !isTauri) return
  // One shared flight; a failure does not latch, so the next call retries.
  extrasPromise ??= invoke<Record<string, unknown>>('get_settings')
    .then((raw) => captureExtras(raw))
    .catch(() => { extrasPromise = null })
  return extrasPromise
}

function captureExtras(raw: Record<string, unknown>): void {
  if (typeof raw.volume === 'number') extras.volume = Math.max(0, Math.min(1, raw.volume / 100))
  if (typeof raw.muted === 'boolean') extras.muted = raw.muted
  if (typeof raw.shuffleEnabled === 'boolean') extras.shuffle = raw.shuffleEnabled
  // Backend repeatMode ('Off'|'All'|'One') was previously never loaded, so the
  // repeat button always started at 'off' in Tauri mode.
  if (typeof raw.repeatMode === 'string') extras.repeat = repeatFromBackend(raw.repeatMode)
  extrasLoaded = true
}

// Backend-live settings keys: they arrive in get_settings snapshots (and thus in
// the UI settings object via spread) but must never be written back by
// saveSettings — a stale copy would revert live player commands (mute/volume/...).
// smartFallback/ytCookies/persistentQueue/minimizeToTray are NOT live-driven by
// player commands, so a deliberate Settings write of them is safe (not stale).
const BACKEND_LIVE_KEYS = ['volume', 'muted', 'shuffleEnabled', 'repeatMode', 'speed', 'windowWidth', 'windowHeight', 'windowMaximized']

const repeatFromBackend = (v: unknown): RepeatMode => {
  const s = String(v ?? 'Off').toLowerCase()
  return s === 'one' ? 'one' : s === 'all' ? 'all' : 'off'
}
const repeatToBackend = (m: RepeatMode): string => (m === 'one' ? 'One' : m === 'all' ? 'All' : 'Off')

// ---------------------------------------------------------------- mock data

const CURATED: Array<[string, string, string, number]> = [
  // title, artist, album, duration(s)
  ['Midnight City Lights', 'Neon Coast', 'Afterglow', 214],
  ['Monsoon Raga', 'Arijit Verma', 'Barsaat', 267],
  ['Glass Ocean', 'Luna Waves', 'Tides', 198],
  ['Paper Hearts', 'Maya Sol', 'Origami', 176],
  ['Chai at 2AM', 'Ravi & The Monsoons', 'Old Delhi', 231],
  ['Ultraviolet', 'KAIRO', 'Spectrum', 189],
  ['Golden Hour Drive', 'The Ferns', 'Westbound', 203],
  ['Yeh Pal', 'Sana Iqbal', 'Lamhe', 245],
  ['Static Bloom', 'Velvet Circuit', 'Signal Noise', 222],
  ['Northern Sky', 'Ember Falls', 'Aurora', 258],
  ['Blue Hour', 'June Park', 'Dusk Songs', 187],
  ['Runaway Summer', 'Cactus Club', 'High Season', 171],
  ['Echo Chamber', 'Noir District', 'Interrogation', 240],
  ['Saawariya Nights', 'Priya Nair', 'Jaipur Diaries', 276],
  ['Low Orbit', 'Satellite Kids', 'Perigee', 195],
  ['Hollow Crown', 'Ironwood', 'Throne Room', 284],
  ['Honey & Smoke', 'Billie Rae', 'Wildflower', 209],
  ['Metro Lines', 'City Parade', 'Commute', 182],
  ['Paper Moon', 'The Starlings', 'Nocturne', 226],
  ['Fever Dream', 'Aurora Vale', 'Lucid', 237],
  ['Train to Leh', 'Tenzin Gyatso Band', 'Himalayan Blues', 292],
  ['Silver Thread', 'Anaïs Moreau', 'Atelier', 204],
  ['Basement Tape', 'Lo-Fi Lobby', 'Side B', 158],
  ['Last Tram Home', 'Gull & Anchor', 'Harbour Songs', 219],
]

const FIRST = ['Aarav', 'Meera', 'Kabir', 'Anaya', 'Dev', 'Isha', 'Rohan', 'Tara', 'Nikhil', 'Zoya', 'Arjun', 'Kiara', 'Vihaan', 'Sara', 'Aditya', 'Rhea', 'Kunal', 'Naina', 'Farhan', 'Lila']
const LAST = ['Sharma', 'Patel', 'Rao', 'Khan', 'Iyer', 'Das', 'Mehta', 'Nair', 'Gupta', 'Bose']
const WORDS = ['Waves', 'Echoes', 'Midnight', 'Monsoon', 'Neon', 'Velvet', 'Golden', 'Static', 'Paper', 'Northern', 'Blue', 'Broken', 'Silent', 'Electric', 'Crimson', 'Willow', 'Harbour', 'Drift', 'Ember', 'Mirror']
const NOUNS = ['Hearts', 'Signals', 'Shadows', 'Letters', 'Bridges', 'Gardens', 'Stations', 'Colours', 'Letters', 'Hours', 'Maps', 'Rivers', 'Windows', 'Streets', 'Seasons', 'Letters']

function curatedTracks(): Track[] {
  return CURATED.map(([title, artist, album, duration], i) => register({
    id: `trk-${i + 1}`, title, artist, album, duration,
    hue: hashCode(title) % 360, source: i % 3 === 0 ? 'YouTube Music' : i % 3 === 1 ? 'JioSaavn' : 'Local',
    downloaded: i % 4 === 0,
    artists: artist, artistNames: [artist], artistIds: [], albumId: null, thumbnailUrl: null,
    durationMs: duration * 1000, explicit: false,
  }))
}

/** Deterministic synthetic library (800 songs) so virtualization is testable. */
function syntheticLibrary(base: Track[]): Track[] {
  const out = [...base]
  for (let i = base.length; i < 800; i++) {
    const title = `${WORDS[hashCode(`t${i}`) % WORDS.length]} ${NOUNS[hashCode(`n${i}`) % NOUNS.length]} ${i + 1}`
    const artist = `${FIRST[hashCode(`a${i}`) % FIRST.length]} ${LAST[hashCode(`b${i}`) % LAST.length]}`
    out.push(register({
      id: `trk-${i + 1}`, title, artist, album: `Collection ${1 + (i % 24)}`,
      duration: 140 + (hashCode(`d${i}`) % 220), hue: hashCode(title) % 360,
      source: i % 5 === 0 ? 'Local' : 'YouTube Music',
      artists: artist, artistNames: [artist], artistIds: [], albumId: null, thumbnailUrl: null,
      durationMs: null, explicit: false,
    }))
    out[out.length - 1].durationMs = out[out.length - 1].duration * 1000
  }
  return out
}

const LIBRARY = isTauri ? [] : syntheticLibrary(curatedTracks())

const ls = {
  get<T>(k: string, dflt: T): T {
    try { const v = localStorage.getItem(k); return v ? (JSON.parse(v) as T) : dflt } catch { return dflt }
  },
  set(k: string, v: unknown) { try { localStorage.setItem(k, JSON.stringify(v)) } catch { /* private mode */ } },
}

const liked = new Set<string>(ls.get<string[]>('k4.mock.liked', ['trk-2', 'trk-10']))
for (const t of LIBRARY) if (liked.has(t.id)) t.liked = true
let customMockPlaylists: Playlist[] = ls.get<Playlist[]>('k4.mock.playlists', [])

function mockPlaylists(likedSet: Set<string>): Playlist[] {
  const pick = (ids: number[]) => ids.map((n) => LIBRARY[n]).filter(Boolean)
  const favs = LIBRARY.filter((t) => likedSet.has(t.id))
  return [
    { id: 'favorites', title: 'Favorites', description: 'Songs you loved', hue: 340, kind: 'built-in', tracks: favs.length ? favs : pick([1, 3, 13, 19]) },
    { id: 'downloads', title: 'Downloads', description: 'Saved on this device', hue: 200, kind: 'built-in', tracks: LIBRARY.filter((t) => t.downloaded).slice(0, 18) },
    { id: 'history', title: 'History', description: 'Recently played', hue: 265, kind: 'built-in', tracks: pick([0, 4, 9, 15, 22, 7, 2]) },
    { id: 'pl-top', title: 'Top 50 — India', description: 'The most-played right now', hue: 35, kind: 'user', tracks: LIBRARY.slice(0, 50) },
    { id: 'pl-chill', title: 'Late Night Chill', description: 'Slow songs for after midnight', hue: 230, kind: 'user', tracks: pick([2, 10, 18, 21, 6, 14, 23, 12]) },
    { id: 'pl-road', title: 'Road Trip Mix', description: 'Windows down, volume up', hue: 150, kind: 'user', tracks: pick([6, 11, 16, 0, 20, 5]) },
    { id: 'pl-focus', title: 'Deep Focus', description: 'Instrumentals and lo-fi', hue: 95, kind: 'user', tracks: pick([22, 8, 14, 21, 3, 18]) },
    { id: 'pl-monsoon', title: 'Monsoon Classics', description: 'Rainy-day favourites', hue: 190, kind: 'user', tracks: pick([1, 13, 7, 20, 4, 9]) },
    ...customMockPlaylists,
  ]
}

// --------------------------------------------------------------- mock player

const mockState: PlayerState = {
  track: LIBRARY[1] ?? null, queue: LIBRARY.slice(0, 12), queueIndex: isTauri ? -1 : 1,
  playing: false, position: 0, duration: LIBRARY[1]?.duration ?? 0,
  volume: 0.8, muted: false, shuffle: false, repeat: 'off',
}
let mockSleepTimer: number | undefined
const subscribers = new Set<(s: PlayerState) => void>()
function emit() { for (const cb of subscribers) cb(structuredClone(mockState)) }

if (!isTauri) setInterval(() => {
  if (!mockState.playing || !mockState.track) return
  mockState.position += 0.25
  if (mockState.position >= mockState.duration) {
    if (mockState.repeat === 'one') mockState.position = 0
    else if (mockState.queueIndex < mockState.queue.length - 1 || mockState.repeat === 'all') {
      mockState.queueIndex = mockState.queueIndex < mockState.queue.length - 1 ? mockState.queueIndex + 1 : 0
      mockState.track = mockState.queue[mockState.queueIndex]
      mockState.duration = mockState.track?.duration ?? 0
      mockState.position = 0
    } else { mockState.playing = false; mockState.position = mockState.duration }
  }
  emit()
}, 250)

// ------------------------------------------------------------------ link(s)

export type LinkMatch = { kind: 'spotify' | 'youtube'; type: string; id: string } | null

export function parseLink(text: string): LinkMatch {
  const t = text.trim()
  const sp = t.match(/(?:open|play)\.spotify\.com\/+(?:intl-\w+\/)?(?:embed\/)?(track|album|playlist)[\/]([\w-]+)/i)
    ?? t.match(/^spotify:(track|album|playlist):([\w-]+)$/i)
  if (sp) return { kind: 'spotify', type: sp[1].toLowerCase(), id: sp[2] }
  let url: URL
  try { url = new URL(/^https?:/i.test(t) ? t : `https://${t}`) } catch { return null }
  if (url.username || url.password || url.port) return null
  const host = url.hostname.toLowerCase()
  const seg = url.pathname.split('/').filter(Boolean)
  const yt = (type: string, id: string | null | undefined): LinkMatch =>
    id && (type === 'track' ? /^[\w-]{11}$/ : /^[\w-]+$/).test(id) ? { kind: 'youtube', type, id } : null
  if (host === 'youtu.be') return yt('track', seg[0])
  if (host !== 'youtube.com' && !host.endsWith('.youtube.com')) return null
  if (['shorts', 'live', 'embed'].includes(seg[0])) return yt('track', seg[1])
  if (seg[0] === 'channel') return yt('artist', seg[1])
  if (seg[0] === 'browse') return yt('page', seg[1])
  if (seg[0] === 'watch') return yt('track', url.searchParams.get('v')) ?? yt('playlist', url.searchParams.get('list'))
  if (seg[0] === 'playlist') return yt('playlist', url.searchParams.get('list'))
  return null
}

function mockResolveLink(url: string): { kind: string; type: string; id: string; title: string; tracks: Track[] } {
  const m = parseLink(url) ?? { kind: 'spotify', type: 'track', id: '?' }
  const seed = hashCode(m.id)
  const start = seed % Math.max(1, LIBRARY.length - 20)
  const n = m.type === 'track' ? 1 : 6 + (seed % 8)
  const tracks = LIBRARY.slice(start, start + n)
  return {
    kind: m.kind, type: m.type, id: m.id,
    title: m.kind === 'spotify' ? (m.type === 'track' ? tracks[0]?.title ?? 'Spotify track' : 'Spotify playlist') : 'YouTube link',
    tracks,
  }
}

// ------------------------------------------------------------ real-mode data

async function doneIds(): Promise<Set<string>> {
  try {
    const d = await invoke<BackendDownloadsState>('downloads_state')
    return new Set(d.doneIds ?? [])
  } catch { return new Set() }
}

async function builtInPlaylists(): Promise<Playlist[]> {
  const [favs, hist, done, songs] = await Promise.all([
    invoke<unknown>('library_list_songs', { favoritesOnly: true }).catch(() => []),
    invoke<BackendTrack[]>('library_history', { limit: 100 }).catch(() => []),
    doneIds(),
    invoke<unknown>('library_list_songs', {}).catch(() => []),
  ])
  const downloads = markDownloaded(asTracks(songs), done).filter((t) => t.downloaded)
  return [
    { id: 'favorites', title: 'Favorites', description: 'Songs you loved', hue: 340, kind: 'built-in', tracks: asTracks(favs) },
    { id: 'downloads', title: 'Downloads', description: 'Saved on this device', hue: 200, kind: 'built-in', tracks: downloads },
    { id: 'history', title: 'History', description: 'Recently played', hue: 265, kind: 'built-in', tracks: asTracks(hist) },
  ]
}

function groupAlbums(tracks: Track[]): Playlist[] {
  const byAlbum = new Map<string, Track[]>()
  for (const t of tracks) {
    if (!t.album) continue
    byAlbum.set(t.album, [...(byAlbum.get(t.album) ?? []), t])
  }
  return [...byAlbum.entries()].slice(0, 12).map(([title, ts]) => ({
    id: `album:${title}`, title, description: ts[0]?.artist,
    hue: ts[0]?.hue ?? 265, artwork: ts[0]?.artwork, tracks: ts,
  }))
}

function groupArtists(tracks: Track[]): Artist[] {
  const byArtist = new Map<string, Track[]>()
  for (const t of tracks) byArtist.set(t.artist, [...(byArtist.get(t.artist) ?? []), t])
  return [...byArtist.entries()].slice(0, 6).map(([name, ts]) => ({
    id: name, name, hue: ts[0]?.hue ?? 265,
    listeners: `${ts.length} song${ts.length === 1 ? '' : 's'}`,
  }))
}

// Settings value mapping (UI labels <-> backend enums)
const qualityFromBackend = (v: unknown): string =>
  v === 'Balanced' ? 'Balanced' : v === 'DataSaver' ? 'Data saver' : 'High'
const qualityToBackend = (v: string): string =>
  v === 'Balanced' || v.startsWith('Medium') ? 'Balanced'
    : v === 'DataSaver' || v === 'Data saver' ? 'DataSaver'
    : 'High'

let deviceNameByLabel = new Map<string, string>()
let deviceLabelByName = new Map<string, string>()
async function ensureDeviceMap(force = false): Promise<void> {
  if ((deviceNameByLabel.size && !force) || !isTauri) return
  if (force) { deviceNameByLabel = new Map(); deviceLabelByName = new Map() }
  try {
    const devs = await invoke<Array<{ name: string; description: string }>>('player_audio_devices')
    for (const d of devs ?? []) {
      if (!d || typeof d.name !== 'string') continue
      const label = d.name === 'auto' ? 'System default' : (d.description || d.name)
      deviceNameByLabel.set(label, d.name)
      deviceLabelByName.set(d.name, label)
    }
  } catch { /* mpv may still be loading; labels fall back to 'System default' */ }
}

// -------------------------------------------------------------------- api

export interface DownloadProgress { id: string; phase: string; bytes: number | null; totalBytes: number | null; fraction: number | null }
export interface DownloadsSnapshot {
  doneIds: string[]
  transfers: Array<{ track: Track; phase: string; bytes: number; totalBytes: number | null }>
  failed: Array<{ id: string; message: string; track: Track }>
}

// ------------------------------------------------- system commands (mock)
let mockStartup = ls.get<boolean>('k4.mock.startup', true)
/** Same path rules as the Rust backend (system.rs validate_backup_path), for the mock. */
function mockValidateBackupPath(path: string): string {
  const p = path.trim()
  if (!p) throw new Error('Choose a backup file path')
  if (/[\u0000-\u001f\u007f]/.test(p)) throw new Error('Invalid backup path')
  if (p.endsWith('\\') || p.endsWith('/')) throw new Error('Backup path must name a file')
  if (p.split(/[\\/]/).some((s) => s === '..')) throw new Error('Backup path must not contain ..')
  if (p.startsWith('\\\\') || p.startsWith('//')) throw new Error('Backup path must be a local file, not a network path')
  if (!/^[A-Za-z]:[\\/]/.test(p)) throw new Error('Backup path must be absolute')
  if (p.slice(3).split(/[\\/]/).pop()?.includes(':') || /[. ]$/.test(p)) throw new Error('Invalid backup file name')
  return p
}
const hexLuma = (hex: string): number => {
  const n = parseInt(hex.replace('#', ''), 16)
  return (0.299 * ((n >> 16) & 255) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255
}
const lerpHex = (a: string, b: string, t: number): string => {
  const pa = [16, 8, 0].map((s) => (parseInt(a.slice(1), 16) >> s) & 255)
  const pb = [16, 8, 0].map((s) => (parseInt(b.slice(1), 16) >> s) & 255)
  return '#' + pa.map((v, i) => Math.round(v + (pb[i] - v) * t).toString(16).padStart(2, '0')).join('')
}
/** Minimal deterministic color.ini parser for mock mode (mirrors system.rs defaults). */
function mockParseColorIni(text: string): ImportedScheme[] {
  if (text.length > 65536) throw new Error('Colour scheme file is too large (max 64 KiB)')
  const sections = new Map<string, Map<string, string>>()
  let cur: Map<string, string> | null = null
  for (const rawLine of text.replace(/^\uFEFF/, '').split(/\r?\n/)) {
    const line = rawLine.trim()
    if (!line || line.startsWith(';') || line.startsWith('#')) continue
    if (line.startsWith('[') && line.endsWith(']')) {
      const name = line.slice(1, -1).trim()
      if (!sections.has(name)) sections.set(name, new Map())
      cur = sections.get(name)!
      continue
    }
    const at = line.indexOf('=')
    if (!cur || at < 0) continue
    const key = line.slice(0, at).trim().toLowerCase().replace(/[ _]/g, '-')
    const hex = line.slice(at + 1).split(';')[0].trim().replace(/^#/, '')
    if (/^[0-9a-f]{6}([0-9a-f]{2})?$/i.test(hex)) cur.set(key, '#' + hex.slice(-6).toLowerCase())
  }
  const out: ImportedScheme[] = []
  for (const [name, m] of sections) {
    if (!name || name.length > 128 || /[\u0000-\u001f\u007f]/.test(name)) continue
    if (!m.has('main') && !m.has('text')) continue
    const main = m.get('main') ?? '#121212'
    const light = hexLuma(main) > 0.62
    const textC = m.get('text') ?? (light ? '#000000' : '#ffffff')
    const sidebar = m.get('sidebar') ?? main
    const card = m.get('card') ?? lerpHex(main, textC, 0.12)
    const button = m.get('button') ?? card
    const colors: Record<string, string> = {
      text: textC, subtext: m.get('subtext') ?? lerpHex(textC, main, 0.3), main, sidebar,
      player: m.get('player') ?? sidebar, card, shadow: m.get('shadow') ?? main,
      'selected-row': m.get('selected-row') ?? textC, button,
      'button-active': m.get('button-active') ?? card,
      'button-disabled': m.get('button-disabled') ?? lerpHex(main, textC, 0.25),
      'tab-active': m.get('tab-active') ?? card, notification: m.get('notification') ?? button,
      'notification-error': m.get('notification-error') ?? '#e22134',
      misc: m.get('misc') ?? lerpHex(main, textC, 0.5),
      bg: main, line: textC, accent: button,
    }
    out.push({ name, light, colors })
  }
  if (!out.length) throw new Error('No colours were found in that file. Choose a Spicetify color.ini.')
  return out
}

interface MockDl { track: Track; phase: string; bytes: number; totalBytes: number | null }
const mockDownloads = new Map<string, MockDl>()
const mockDlProgressSubs = new Set<(p: DownloadProgress) => void>()
const mockDlDoneSubs = new Set<(id: string, error?: string) => void>()

const asShelves = (v: Shelf[] | null): Shelf[] => (v ?? []).map((s) => ({ ...s, tracks: asTracks(s.tracks) }))
const mockLyrics = new Map<string, Lyrics>()
let mockSaved: SavedCard[] = []
const mockCards = (kind: Card['kind']): Card[] => LIBRARY.slice(0, 6).map((t, i) => ({
  kind, id: `${kind === 'artist' ? 'UC' : kind === 'playlist' ? 'VL' : 'MPREb_'}demo${i}`, params: null,
  title: kind === 'artist' ? t.artist : t.album ?? t.title, subtitle: kind === 'artist' ? null : t.artist, thumbnailUrl: null,
}))

export const api = {
  mode: backendMode,

  async getHome(): Promise<HomeData> {
    if (!isTauri) {
      const pls = mockPlaylists(liked)
      return {
        quickPicks: LIBRARY.slice(0, 8),
        trending: LIBRARY.slice(8, 20),
        recentlyPlayed: pls.slice(3, 7),
        madeForYou: pls.slice(4, 8),
      }
    }
    const [songsRaw, summaries, histRaw, done] = await Promise.all([
      invoke<unknown>('library_list_songs', { sort: 'playTime', order: 'desc' }).catch(() => []),
      invoke<BackendPlaylistSummary[]>('playlists_list').catch(() => []),
      invoke<BackendTrack[]>('library_history', { limit: 20 }).catch(() => []),
      doneIds(),
    ])
    const songs = markDownloaded(asTracks(songsRaw), done)
    const hist = markDownloaded(asTracks(histRaw), done)
    const user = (summaries ?? []).map(summaryToPlaylist)
    return {
      quickPicks: songs.slice(0, 8).length ? songs.slice(0, 8) : hist.slice(0, 8),
      trending: hist.length ? hist.slice(0, 12) : songs.slice(8, 20),
      recentlyPlayed: user.slice(0, 4),
      madeForYou: user.slice(4, 8).length ? user.slice(4, 8) : user.slice(0, 4),
    }
  },

  async search(query: string): Promise<SearchResults> {
    if (!isTauri) {
      const q = query.trim().toLowerCase()
      if (!q) return { tracks: [], albums: [], playlists: [], artists: [] }
      const tracks = LIBRARY.filter((t) => `${t.title} ${t.artist} ${t.album ?? ''}`.toLowerCase().includes(q))
      const albums = groupAlbums(tracks).map((a, i) => ({ ...a, id: `album:${a.title}` }))
      const playlists = mockPlaylists(liked).filter((p) => `${p.title} ${p.description ?? ''}`.toLowerCase().includes(q))
      return { tracks, albums, playlists, artists: groupArtists(tracks).map((a) => ({ ...a, listeners: `${1 + (hashCode(a.name) % 48) / 10}M monthly` })) }
    }
    const [raw, summaries] = await Promise.all([
      invoke<BackendTrack[]>('search_all', { query, limit: 40 }),
      invoke<BackendPlaylistSummary[]>('playlists_list').catch(() => [] as BackendPlaylistSummary[]),
    ])
    const tracks = asTracks(raw)
    const q = query.trim().toLowerCase()
    return {
      tracks,
      albums: groupAlbums(tracks),
      playlists: (summaries ?? []).filter((s) => s.name.toLowerCase().includes(q)).map(summaryToPlaylist),
      artists: groupArtists(tracks),
    }
  },

  async resolveLink(url: string): Promise<{ kind: string; type: string; id: string; title: string; tracks: Track[]; url: string }> {
    if (!isTauri) return { ...mockResolveLink(url), url }
    const parsed = parseLink(url)
    if (parsed?.kind === 'spotify') {
      const r = await invoke<unknown>('spotify_fetch_collection', { link: { kind: parsed.type, id: parsed.id } }).catch(() => null)
      if (r && typeof r === 'object') {
        const c = r as Record<string, unknown>
        const tracks = asTracks(c.tracks)
        if (tracks.length) {
          return { kind: 'spotify', type: parsed.type, id: parsed.id, title: String(c.name ?? 'Spotify'), tracks, url }
        }
      }
      // Metadata-only: never start playback from a read path (the playlist
      // importer resolves many links; a failed fetch must land in "missing",
      // not hijack playback). Playing a bare link is api.openLink's job.
      return { kind: 'spotify', type: parsed.type, id: parsed.id, title: 'Spotify link', tracks: [], url }
    }
    if (parsed?.kind === 'youtube' && parsed.type === 'track') {
      const t = await invoke<BackendTrack | null>('get_youtube_song', { videoId: parsed.id }).catch(() => null)
      if (t) return { kind: 'youtube', type: 'track', id: parsed.id, title: t.title, tracks: [normalizeTrack(t)], url }
    }
    if (parsed?.kind === 'youtube' && parsed.type === 'playlist') {
      const p = await api.page(`VL${parsed.id}`)
      return { kind: 'youtube', type: 'playlist', id: parsed.id, title: p.title || 'YouTube playlist', tracks: p.tracks, url }
    }
    return {
      kind: parsed?.kind ?? 'link', type: parsed?.type ?? 'track', id: parsed?.id ?? '',
      title: 'Link', tracks: [], url,
    }
  },

  // ---- YouTube Music pages, radio, lyrics ----

  async page(id: string, params?: string | null): Promise<Page> {
    if (!isTauri) {
      const kind = id.startsWith('UC') ? 'artist' : id.startsWith('VL') ? 'playlist' : id.startsWith('FE') ? 'mood' : 'album'
      return { id, kind, title: `Demo ${kind}`, subtitle: 'Browser preview', description: null, thumbnailUrl: null, tracks: LIBRARY.slice(0, 10), shelves: kind === 'artist' ? [{ title: 'Albums', cards: mockCards('album'), tracks: [] }] : [], shuffle: null, radio: null }
    }
    const [p, done] = await Promise.all([invoke<Page>('browse_page', { id, params: params ?? null }), doneIds()])
    return { ...p, tracks: markDownloaded(asTracks(p.tracks), done), shelves: asShelves(p.shelves) }
  },

  /** Songs, artists and playlists related to a song. */
  async related(videoId: string): Promise<Shelf[]> {
    if (!isTauri) return [{ title: 'You might also like', cards: [], tracks: LIBRARY.slice(0, 8) }, { title: 'Similar artists', cards: mockCards('artist'), tracks: [] }]
    return asShelves(await invoke<Shelf[]>('browse_related', { videoId }))
  },

  /** New releases, moods and trending songs. */
  async explore(): Promise<Shelf[]> {
    if (!isTauri) {
      return [{ title: 'New albums & singles', cards: mockCards('album'), tracks: [] },
        { title: 'Moods & genres', cards: ['Chill', 'Focus', 'Party', 'Romance'].map((m, i) => ({ kind: 'mood' as const, id: 'FEmusic_moods_and_genres_category', params: m, title: m, subtitle: null, thumbnailUrl: null, color: ['#9ad0c9', '#a7bfef', '#d1acdb', '#eca5a8'][i] })), tracks: [] },
        { title: 'Trending', cards: [], tracks: LIBRARY.slice(8, 20) }]
    }
    return asShelves(await invoke<Shelf[]>('browse_explore'))
  },

  async searchPage(query: string, kind: string, cursor: string | null): Promise<{ tracks: Track[]; cards: Card[]; next: string | null }> {
    if (!isTauri) {
      const q = query.trim().toLowerCase()
      const tracks = kind === 'song' || kind === 'video'
        ? LIBRARY.filter((t) => `${t.title} ${t.artist} ${t.album ?? ''}`.toLowerCase().includes(q))
        : []
      const cards = kind === 'album' || kind === 'artist' || kind === 'playlist' ? mockCards(kind) : []
      const from = Number(cursor ?? 0)
      const end = from + 24
      return {
        tracks: tracks.slice(from, end), cards: cards.slice(from, end),
        next: Math.max(tracks.length, cards.length) > end ? String(end) : null,
      }
    }
    const page = await invoke<{ tracks: BackendTrack[]; cards: Card[]; next: string | null }>('search_page', { query, kind, cursor })
    return { ...page, tracks: asTracks(page.tracks) }
  },

  /** Plays a song and lets related songs follow. */
  playRadio(track: Track): Promise<void> {
    if (!isTauri) return api.playTrack(track, LIBRARY.slice(0, 12).some((t) => t.id === track.id) ? LIBRARY.slice(0, 12) : [track, ...LIBRARY.slice(0, 11)])
    return invoke<void>('play_radio', { track: toBackendTrack(track) })
  },

  playSeed(seed: RadioSeed): Promise<void> {
    return call<void>('play_seed', { seed }, () => undefined)
  },

  playAt(index: number): Promise<void> {
    return call<void>('player_play_at', { index }, () => {
      const t = mockState.queue[index]
      if (!t) return
      mockState.queueIndex = index; mockState.track = t
      mockState.position = 0; mockState.duration = t.duration; mockState.playing = true
      emit()
    })
  },

  lyrics(track: Track, refresh = false): Promise<Lyrics> {
    return call<Lyrics>('lyrics_get', { track: toBackendTrack(track), refresh }, () => mockLyrics.get(track.id) ?? {
      plain: '', synced: ['First line of the demo', 'Second line', 'Third line', 'Last line'].map((l, i) => `[00:${String(i * 5).padStart(2, '0')}.00]${l}`).join('\n'),
    })
  },

  setLyrics(id: string, lyrics: Lyrics): Promise<void> {
    return call<void>('lyrics_set', { id, lyrics }, () => { mockLyrics.set(id, lyrics) })
  },

  async savedCards(): Promise<SavedCard[]> {
    if (!isTauri) return mockSaved
    return invoke<SavedCard[]>('library_saved')
  },

  async setSaved(card: Pick<Card, 'kind' | 'id' | 'title' | 'subtitle' | 'thumbnailUrl'>, saved: boolean): Promise<void> {
    if (!isTauri) {
      mockSaved = mockSaved.filter((c) => c.id !== card.id)
      if (saved) mockSaved.unshift({ ...card, savedAtMs: Date.now() })
      return
    }
    const { kind, id, title, subtitle, thumbnailUrl } = card
    const plain = { kind, id, title, subtitle, thumbnailUrl }
    await invoke<void>('library_set_saved', { card: plain, saved })
  },

  clearHistory(): Promise<void> { return call<void>('library_clear_history', undefined, () => undefined) },

  // ---- Windows dialogs, links, updates ----

  pickFolder(): Promise<string | null> { return call<string | null>('pick_folder', undefined, () => null) },
  pickBackupFile(save: boolean, sqlite?: boolean): Promise<string | null> { return call<string | null>('pick_backup_file', { save, sqlite }, () => null) },
  pickImage(): Promise<string | null> { return call<string | null>('pick_image', undefined, () => null) },
  openMusicFolder(): Promise<void> { return call<void>('open_music_folder', undefined, () => undefined) },
  openUrl(url: string): Promise<void> { return call<void>('open_url', { url }, () => { window.open(url, '_blank', 'noopener') }) },
  /** F11: the real window, not the page. */
  async toggleFullscreen(enabled?: boolean): Promise<boolean> {
    if (isTauri) return invoke<boolean>('window_fullscreen', { enabled })
    const on = Boolean(document.fullscreenElement)
    const next = enabled ?? !on
    if (next !== on) await (next ? document.documentElement.requestFullscreen() : document.exitFullscreen())
    return Boolean(document.fullscreenElement)
  },
  openAppFolder(logs: boolean): Promise<void> { return call<void>('open_app_folder', { logs }, () => undefined) },
  updateInstall(version: string): Promise<boolean> { return call<boolean>('update_install', { version }, () => false) },
  updateCancel(): Promise<boolean> { return call<boolean>('update_cancel', undefined, () => false) },
  onUpdateProgress(cb: (part: number) => void): void { void listenEvent<number>('update://progress', cb) },
  /** Short messages from the backend (YouTube blocked, speaker gone). */
  onNotice(cb: (text: string) => void): void { void listenEvent<string>('notice', cb) },
  updateCheck(): Promise<UpdateInfo> {
    return call('update_check', undefined, () => ({ current: '2.14.30', latest: '2.14.30', newer: false, notes: '', installable: false, url: 'https://github.com/KartikLangwan/K4Audio/releases' }))
  },
  updateYtdlp(): Promise<string> { return call<string>('ytdlp_update', undefined, () => 'yt-dlp is up to date') },
  /** The link this app was started with, if any (once). */
  startupLink(): Promise<string | null> { return call<string | null>('startup_link', undefined, () => null) },

  /** Gets a song's link ready before the click. */
  warm(track: Track): void { if (isTauri) void invoke('warm_track', { track: toBackendTrack(track) }).catch(() => undefined) },

  /** Looks up songs by name; null where nothing fits. At most 50 per call. */
  async matchSongs(items: WantedSong[]): Promise<Array<Track | null>> {
    if (!isTauri) return items.map((w) => LIBRARY.find((t) => `${w.title} ${w.artist}`.toLowerCase().includes(t.title.toLowerCase())) ?? null)
    return (await invoke<Array<unknown>>('import_match', { items })).map((t) => (t ? normalizeTrack(t) : null))
  },

  // ---- phone transfer ----

  transferStart(): Promise<TransferState> {
    return call<TransferState>('transfer_start', undefined, () => ({ status: 'waiting', invite: 'k4a1;192.168.1.2;50000;DEMO', qr: ['101', '010', '101'], untilMs: Date.now() + 300_000 }))
  },
  transferStop(): Promise<void> { return call<void>('transfer_stop', undefined, () => undefined) },
  transferState(): Promise<TransferState> { return call<TransferState>('transfer_state', undefined, () => ({ status: 'idle' })) },

  async getLibrary(): Promise<Track[]> {
    if (!isTauri) return LIBRARY.map((t) => ({ ...t, liked: liked.has(t.id) || t.liked }))
    const [raw, done] = await Promise.all([
      invoke<unknown>('library_list_songs', {}),
      doneIds(),
    ])
    return markDownloaded(asTracks(raw), done)
  },

  async getPlaylists(): Promise<Playlist[]> {
    if (!isTauri) return mockPlaylists(liked)
    const [builtins, summaries] = await Promise.all([
      builtInPlaylists(),
      invoke<BackendPlaylistSummary[]>('playlists_list').catch(() => [] as BackendPlaylistSummary[]),
    ])
    return [...builtins, ...(summaries ?? []).map(summaryToPlaylist)]
  },

  async getPlaylist(id: string): Promise<Playlist | null> {
    if (id.startsWith('album:')) {
      const name = id.slice(6)
      const tracks = (await api.getLibrary().catch(() => [] as Track[])).filter((t) => (t.album ?? 'Unknown album') === name)
      return tracks.length ? { id, title: name, description: tracks[0]?.artist, hue: tracks[0]?.hue ?? 265, tracks } : null
    }
    const all = await api.getPlaylists().catch(() => [] as Playlist[])
    const found = all.find((p) => p.id === id)
    if (found?.tracks.length || ['favorites', 'downloads', 'history'].includes(id)) return found ?? null
    if (!isTauri || !/^\d+$/.test(id)) return found ?? null
    try {
      const d = await invoke<BackendPlaylistDetail | null>('playlists_get', { id: Number(id) })
      return d ? detailToPlaylist(d) : found ?? null
    } catch { return found ?? null }
  },

  async createPlaylist(name: string, tracks: Track[] = []): Promise<Playlist> {
    if (!isTauri) {
      const p: Playlist = { id: `custom-${Date.now()}`, title: name, description: 'New playlist', hue: hashCode(name) % 360, tracks: [...tracks], kind: 'user' }
      customMockPlaylists.push(p)
      ls.set('k4.mock.playlists', customMockPlaylists)
      return p
    }
    const s = await invoke<BackendPlaylistSummary>('playlists_create', { name, tracks: tracks.map(toBackendTrack) })
    return { ...summaryToPlaylist(s), tracks }
  },

  async renamePlaylist(id: string, name: string): Promise<void> {
    if (!isTauri) {
      const p = customMockPlaylists.find((x) => x.id === id)
      if (p) { p.title = name; ls.set('k4.mock.playlists', customMockPlaylists) }
      return
    }
    // UI-AUDIT-2 C2: built-in ids ('favorites', …) would invoke with NaN and
    // come back as a raw serde error — refuse them here instead.
    if (!/^\d+$/.test(id)) throw new Error('Built-in playlists cannot be renamed')
    await invoke<void>('playlists_rename', { id: Number(id), name })
  },

  async deletePlaylist(id: string): Promise<void> {
    if (!isTauri) {
      customMockPlaylists = customMockPlaylists.filter((x) => x.id !== id)
      ls.set('k4.mock.playlists', customMockPlaylists)
      return
    }
    if (!/^\d+$/.test(id)) throw new Error('Built-in playlists cannot be deleted')
    await invoke<void>('playlists_delete', { id: Number(id) })
  },

  async addTracksToPlaylist(id: string, tracks: Track[]): Promise<number> {
    if (!isTauri) {
      const p = customMockPlaylists.find((x) => x.id === id)
      if (!p) return 0
      let added = 0
      for (const t of tracks) if (!p.tracks.some((x) => x.id === t.id)) { p.tracks.push(t); added++ }
      ls.set('k4.mock.playlists', customMockPlaylists)
      return added
    }
    return invoke<number>('playlists_add_tracks', { id: Number(id), tracks: tracks.map(toBackendTrack) })
  },

  async removeTrackFromPlaylist(id: string, trackId: string): Promise<void> {
    if (!isTauri) {
      const p = customMockPlaylists.find((x) => x.id === id)
      if (p) { p.tracks = p.tracks.filter((t) => t.id !== trackId); ls.set('k4.mock.playlists', customMockPlaylists) }
      return
    }
    if (!/^\d+$/.test(id)) throw new Error('Built-in playlists cannot be modified')
    await invoke<void>('playlists_remove_track', { playlistId: Number(id), trackId })
  },

  async moveTrackInPlaylist(id: string, from: number, to: number): Promise<void> {
    if (!isTauri) {
      const p = customMockPlaylists.find((x) => x.id === id)
      if (p && from >= 0 && to >= 0 && from < p.tracks.length && to < p.tracks.length) {
        const [t] = p.tracks.splice(from, 1)
        p.tracks.splice(to, 0, t)
        ls.set('k4.mock.playlists', customMockPlaylists)
      }
      return
    }
    if (!/^\d+$/.test(id)) throw new Error('Built-in playlists cannot be modified')
    await invoke<void>('playlists_move_track', { playlistId: Number(id), from, to })
  },

  /** YouTube Music autocomplete (search box dropdown). */
  async suggestions(query: string): Promise<string[]> {
    if (!isTauri) {
      const q = query.trim().toLowerCase()
      if (!q) return []
      const pool = [...new Set(LIBRARY.map((t) => t.title).concat(LIBRARY.map((t) => t.artist)))]
      return pool.filter((s) => s.toLowerCase().includes(q)).slice(0, 8)
    }
    return invoke<string[]>('search_suggestions', { query }).catch(() => [] as string[])
  },

  /** Library rows with the backend's sort/filters (LibraryScreen.kt SortMenu). */
  async getLibrarySorted(opts: { sort?: 'dateAdded' | 'title' | 'duration' | 'playTime'; order?: 'asc' | 'desc'; favoritesOnly?: boolean; localOnly?: boolean } = {}): Promise<Track[]> {
    if (!isTauri) {
      let items = LIBRARY.map((t) => ({ ...t, liked: liked.has(t.id) || t.liked }))
      if (opts.favoritesOnly) items = items.filter((t) => t.liked)
      if (opts.localOnly) items = items.filter((t) => t.id.startsWith('local:'))
      const dir = opts.order === 'asc' ? 1 : -1
      const key = opts.sort ?? 'dateAdded'
      items.sort((a, b) => {
        if (key === 'title') return a.title.localeCompare(b.title) * dir
        if (key === 'duration') return (a.duration - b.duration) * dir
        if (key === 'playTime') return (((a as { plays?: number }).plays ?? 0) - ((b as { plays?: number }).plays ?? 0)) * dir
        return 0 // mock order == dateAdded desc
      })
      return items
    }
    const raw = await invoke<unknown>('library_list_songs', {
      sort: opts.sort ?? 'dateAdded',
      order: opts.order ?? 'desc',
      favoritesOnly: !!opts.favoritesOnly,
      localOnly: !!opts.localOnly,
    })
    const done = await doneIds()
    return markDownloaded(asTracks(raw), done)
  },

  async getPlayerState(): Promise<PlayerState> {
    if (!isTauri) return structuredClone(mockState)
    await ensureExtras()
    const r = await invoke<BackendPlayerState>('player_state')
    return normalizeBackendPlayer(r)
  },

  subscribePlayer(cb: (s: PlayerState) => void): () => void {
    if (!isTauri) {
      subscribers.add(cb)
      cb(structuredClone(mockState))
      return () => { subscribers.delete(cb) }
    }
    let stopped = false
    let last: PlayerState | null = null
    let gen = 0 // bumped per event; a snapshot fetched before an event must not clobber it
    const offs: Array<() => void> = []
    const keep = (off: () => void) => { if (stopped) off(); else offs.push(off) }
    void ensureExtras().then(async () => {
      if (stopped) return
      keep(await listenEvent<BackendPlayerState>('player://state', (p) => {
        if (stopped) return
        gen++
        last = normalizeBackendPlayer(p)
        cb(last)
      }))
      keep(await listenEvent<{ positionSeconds: number; durationSeconds: number }>('player://position', (p) => {
        if (stopped || !last) return
        gen++
        last = { ...last, position: saneSeconds(p.positionSeconds), duration: saneSeconds(p.durationSeconds) || last.duration }
        cb(last)
      }))
      keep(await listenEvent<{ volume: number; muted: boolean }>('player://volume', (p) => {
        if (stopped) return
        extras.volume = p.volume / 100; extras.muted = p.muted
        if (last) { last = { ...last, volume: extras.volume, muted: extras.muted }; cb(last) }
      }))
      if (!stopped) {
        const g = gen
        const snap = await api.getPlayerState().catch(() => null)
        if (snap && !stopped && gen === g) { last = snap; cb(last) }
      }
    })
    return () => { stopped = true; for (const off of offs.splice(0)) off() }
  },

  /** Second-launch argv link (API.md `open-link` event). */
  onOpenLink(cb: (text: string) => void): () => void {
    let stopped = false
    let off: (() => void) | null = null
    void listenEvent<{ text: string }>('open-link', (p) => cb(p.text)).then((u) => { if (stopped) u(); else off = u })
    return () => { stopped = true; off?.() }
  },

  onOpenPlayer(cb: () => void): void { void listenEvent('open-player', cb) },

  /** Backend open_link: resolves + starts playback for YouTube/Spotify links. */
  async openLink(text: string): Promise<boolean> {
    if (!isTauri) return parseLink(text) !== null
    try {
      const r = await invoke<{ handled: boolean }>('open_link', { text })
      return Boolean(r?.handled)
    } catch { return false }
  },

  /** Any library/playlist/download-index mutation (API.md `library://changed`). */
  onLibraryChanged(cb: (reason: string) => void): () => void {
    let stopped = false
    let off: (() => void) | null = null
    void listenEvent<{ reason: string }>('library://changed', ({ reason }) => cb(reason)).then((u) => { if (stopped) u(); else off = u })
    return () => { stopped = true; off?.() }
  },

  /** error === undefined → done; otherwise failed with that message. */
  onDownloadEvent(cb: (id: string, error?: string) => void): () => void {
    if (!isTauri) {
      mockDlDoneSubs.add(cb)
      return () => { mockDlDoneSubs.delete(cb) }
    }
    let stopped = false
    let offs: Array<() => void> = []
    void Promise.all([
      listenEvent<{ id: string }>('download://done', (p) => cb(p.id)),
      listenEvent<{ id: string; error: string }>('download://failed', (p) => cb(p.id, p.error)),
    ]).then((u) => { if (stopped) u.forEach((x) => x()); else offs = u })
    return () => { stopped = true; offs.forEach((u) => u()) }
  },

  onDownloadProgress(cb: (p: DownloadProgress) => void): () => void {
    if (!isTauri) {
      mockDlProgressSubs.add(cb)
      return () => { mockDlProgressSubs.delete(cb) }
    }
    let stopped = false
    let off: (() => void) | null = null
    // Audit S3: a fraction of exactly 0 is a valid 0% — only fall back to the
    // bytes ratio when the backend sent no usable fraction at all.
    void listenEvent<DownloadProgress>('download://progress', (p) => {
      const f = p.fraction
      const frac = f != null && Number.isFinite(f) ? Math.min(1, Math.max(0, f)) : (p.totalBytes && p.bytes != null ? Math.min(1, Math.max(0, p.bytes / p.totalBytes)) : null)
      cb({ ...p, fraction: frac })
    }).then((u) => { if (stopped) u(); else off = u })
    return () => { stopped = true; off?.() }
  },

  async getDownloadsState(): Promise<DownloadsSnapshot> {
    if (!isTauri) {
      return {
        doneIds: LIBRARY.filter((t) => t.downloaded).map((t) => t.id),
        transfers: [...mockDownloads.values()].map((d) => ({ track: d.track, phase: d.phase, bytes: d.bytes, totalBytes: d.totalBytes })),
        failed: [],
      }
    }
    const r = await invoke<{ doneIds?: string[]; transfers?: Array<{ track: BackendTrack; phase: string; bytes: number; totalBytes: number | null }>; failed?: Array<{ id: string; message: string; track: BackendTrack }> }>('downloads_state')
    return {
      doneIds: r.doneIds ?? [],
      transfers: (r.transfers ?? []).map((d) => ({ track: normalizeTrack(d.track), phase: d.phase, bytes: saneSeconds(d.bytes), totalBytes: d.totalBytes != null && Number.isFinite(d.totalBytes) && d.totalBytes > 0 ? d.totalBytes : null })),
      failed: (r.failed ?? []).map((f) => ({ id: f.id, message: f.message, track: normalizeTrack(f.track) })),
    }
  },

  playTrack(track: Track, queue?: Track[]): Promise<void> {
    const q = queue?.length ? queue : [track]
    const startIndex = Math.max(0, q.findIndex((t) => t.id === track.id))
    return call<void>('player_play', {
      tracks: q.map(toBackendTrack), startIndex, startSeconds: 0, autoplay: true,
    }, () => {
      mockState.queue = [...q]
      mockState.queueIndex = startIndex
      mockState.track = mockState.queue[startIndex]
      mockState.position = 0; mockState.duration = track.duration; mockState.playing = true
      emit()
    })
  },

  /** Shuffle: starts with a random song, not always the first. */
  async shufflePlay(tracks: Track[]): Promise<void> {
    if (!tracks.length) return
    await api.setShuffle(true)
    await api.playTrack(tracks[Math.floor(Math.random() * tracks.length)], tracks)
  },

  async playPlaylist(id: string, shuffle = false): Promise<void> {
    const p = await api.getPlaylist(id)
    if (!p?.tracks.length) return
    if (shuffle) await api.shufflePlay(p.tracks)
    else await api.playTrack(p.tracks[0], p.tracks)
  },

  togglePlay(): Promise<void> {
    return call<void>('player_toggle', undefined, () => {
      if (!mockState.track) return
      mockState.playing = !mockState.playing; emit()
    })
  },

  next(): Promise<void> {
    return call<void>('player_next', undefined, () => {
      if (!mockState.queue.length) return
      mockState.queueIndex = mockState.shuffle
        ? Math.floor(Math.random() * mockState.queue.length)
        : (mockState.queueIndex + 1) % mockState.queue.length
      mockState.track = mockState.queue[mockState.queueIndex]
      mockState.duration = mockState.track?.duration ?? 0; mockState.position = 0; mockState.playing = true
      emit()
    })
  },

  previous(): Promise<void> {
    return call<void>('player_previous', undefined, () => {
      if (mockState.position > 3) { mockState.position = 0; emit(); return }
      if (!mockState.queue.length) return
      mockState.queueIndex = (mockState.queueIndex - 1 + mockState.queue.length) % mockState.queue.length
      mockState.track = mockState.queue[mockState.queueIndex]
      mockState.duration = mockState.track?.duration ?? 0; mockState.position = 0; mockState.playing = true
      emit()
    })
  },

  /** Original parity (Main.kt): B cycles the A-B loop — mark A, mark B, clear. */
  cycleAbLoop(): Promise<{ a: number | null; b: number | null }> {
    return call<{ a: number | null; b: number | null }>('player_cycle_ab_loop', undefined, () => {
      // Mock: approximate the backend's 3-step cycle using existing fields.
      const a = (mockState as { abA?: number | null }).abA ?? null
      if (a == null) { (mockState as { abA?: number | null }).abA = mockState.position; return { a: mockState.position, b: null } }
      if ((mockState as { abB?: number | null }).abB == null && a != null && a !== mockState.position) { (mockState as { abB?: number | null }).abB = mockState.position; return { a, b: mockState.position } }
      (mockState as { abA?: number | null }).abA = null; (mockState as { abB?: number | null }).abB = null
      return { a: null, b: null }
    })
  },

  seek(position: number): Promise<void> {
    return call<void>('player_seek', { seconds: position }, () => { mockState.position = Math.max(0, Math.min(position, mockState.duration)); emit() })
  },

  setVolume(volume: number): Promise<void> {
    const v = Math.max(0, Math.min(1, volume))
    extras.volume = v
    if (v > 0) extras.muted = false
    return call<void>('player_set_volume', { percent: Math.round(v * 100) }, () => { mockState.volume = v; if (v > 0) mockState.muted = false; emit() })
  },

  setMuted(muted: boolean): Promise<void> {
    extras.muted = muted
    return call<void>('player_set_muted', { muted }, () => { mockState.muted = muted; emit() })
  },

  setShuffle(enabled: boolean): Promise<void> {
    extras.shuffle = enabled
    return call<void>('player_set_shuffle', { enabled }, () => { mockState.shuffle = enabled; emit() })
  },

  setRepeat(mode: RepeatMode): Promise<void> {
    return call<void>('player_set_repeat', { mode: repeatToBackend(mode) }, () => { mockState.repeat = mode; emit() })
  },

  setSleepTimer(minutes: number | null): Promise<void> {
    return call<void>('player_set_sleep_timer', { minutes }, () => {
      if (mockSleepTimer !== undefined) window.clearTimeout(mockSleepTimer)
      mockSleepTimer = minutes ? window.setTimeout(() => { mockState.playing = false; emit() }, minutes * 60000) : undefined
    })
  },

  setSpeed(speed: number): Promise<void> {
    return call<void>('player_set_speed', { speed }, () => { /* mock has no speed effect */ })
  },

  insertNext(track: Track): Promise<void> {
    return call<void>('player_insert_next', { track: toBackendTrack(track) }, () => {
      mockState.queue.splice(mockState.queueIndex + 1, 0, track); emit()
    })
  },

  addToQueue(track: Track): Promise<void> {
    return call<void>('player_add_to_queue', { tracks: [toBackendTrack(track)] }, () => {
      if (!mockState.queue.length) { mockState.queue = [track]; mockState.queueIndex = 0; mockState.track = track; mockState.duration = track.duration }
      else mockState.queue.push(track)
      emit()
    })
  },

  /** UI-AUDIT-2 S3: batched enqueue — player_add_to_queue takes an array, so
   *  "Enqueue" sends chunks instead of one serial IPC per song (and the UI
   *  guards double clicks with once()). Mock appends in one go. */
  async addTracksToQueue(tracks: Track[]): Promise<void> {
    if (!tracks.length) return
    if (!isTauri) {
      if (!mockState.queue.length) {
        mockState.queue = [...tracks]; mockState.queueIndex = 0
        mockState.track = tracks[0]; mockState.duration = tracks[0].duration
      } else mockState.queue.push(...tracks)
      emit()
      return
    }
    const list = tracks.map(toBackendTrack)
    for (let i = 0; i < list.length; i += 500) await invoke<void>('player_add_to_queue', { tracks: list.slice(i, i + 500) })
  },

  deleteAllDownloads(): Promise<void> {
    return call<void>('download_delete_all', undefined, () => {
      mockDownloads.clear()
      for (const t of LIBRARY) t.downloaded = false
    })
  },

  async appInfo(): Promise<Record<string, unknown>> {
    if (!isTauri) return { version: '2.14.30 (mock)', dataDir: '%APPDATA%\\K4 Audio (mock)', toolsDir: 'tools (mock)', cacheDir: 'cache (mock)', downloadsDir: 'downloads (mock)' }
    return invoke<Record<string, unknown>>('app_info')
  },

  async logTail(lines = 100): Promise<string[]> {
    if (!isTauri) return ['[mock] no backend log in browser preview']
    return invoke<string[]>('app_log_tail', { lines })
  },

  removeFromQueue(index: number): Promise<void> {
    return call<void>('player_remove_at', { index }, () => {
      if (index < 0 || index >= mockState.queue.length) return
      if (index === mockState.queueIndex) return // backend: removing the current track is a no-op
      mockState.queue.splice(index, 1)
      if (index < mockState.queueIndex) mockState.queueIndex--
      emit()
    })
  },

  clearQueue(): Promise<void> {
    return call<void>('player_clear_queue', undefined, () => {
      mockState.queue = mockState.track ? [mockState.track] : []
      mockState.queueIndex = 0; emit()
    })
  },

  moveQueueItem(from: number, to: number): Promise<void> {
    return call<void>('player_move', { from, to }, () => {
      const [item] = mockState.queue.splice(from, 1)
      if (!item) return
      mockState.queue.splice(to, 0, item)
      if (from === mockState.queueIndex) mockState.queueIndex = to
      else if (from < mockState.queueIndex && to >= mockState.queueIndex) mockState.queueIndex--
      else if (from > mockState.queueIndex && to <= mockState.queueIndex) mockState.queueIndex++
      emit()
    })
  },

  /** English meaning of lyric lines, one per line (mock: marks them). */
  async translateLyrics(lines: string[]): Promise<string[]> {
    if (!isTauri) return lines.map((l) => `(en) ${l}`)
    return invoke<string[]>('lyrics_translate', { lines })
  },

  /** The saved Favorites state of one song (false when unknown). */
  async isLiked(id: string): Promise<boolean> {
    if (!isTauri) return liked.has(id)
    return invoke<boolean>('library_is_liked', { id }).catch(() => false)
  },

  async toggleLike(trackOrId: string | Track): Promise<boolean> {
    const id = typeof trackOrId === 'string' ? trackOrId : trackOrId.id
    if (!isTauri) {
      const now = !liked.has(id)
      if (now) liked.add(id); else liked.delete(id)
      const t = LIBRARY.find((x) => x.id === id); if (t) t.liked = now
      const reg = trackRegistry.get(id); if (reg) reg.liked = now
      ls.set('k4.mock.liked', [...liked])
      return now
    }
    const track = typeof trackOrId === 'string' ? trackRegistry.get(id) : trackOrId
    if (!track) throw new Error('Track not loaded yet — play or open it first, then favorite it.')
    let current = Boolean(track.liked)
    try { current = await invoke<boolean>('library_is_liked', { id }) } catch { /* fall back to local flag */ }
    const nextLiked = !current
    await invoke<void>('library_toggle_like', { track: toBackendTrack(track), liked: nextLiked })
    track.liked = nextLiked
    register(track)
    return nextLiked
  },

  async downloadTrack(track: Track): Promise<void> {
    if (!isTauri) {
      if (mockDownloads.has(track.id)) return
      const total = 8_000_000
      mockDownloads.set(track.id, { track, phase: 'downloading', bytes: 0, totalBytes: total })
      const step = () => {
        const d = mockDownloads.get(track.id)
        if (!d) return
        d.bytes = Math.min(total, d.bytes + total / 6)
        const fraction = d.bytes / total
        for (const cb of mockDlProgressSubs) cb({ id: track.id, phase: d.phase, bytes: d.bytes, totalBytes: total, fraction })
        if (d.bytes >= total) {
          mockDownloads.delete(track.id)
          const t = LIBRARY.find((x) => x.id === track.id); if (t) t.downloaded = true
          track.downloaded = true
          const reg = trackRegistry.get(track.id); if (reg) reg.downloaded = true
          for (const cb of mockDlDoneSubs) cb(track.id)
        } else window.setTimeout(step, 160)
      }
      window.setTimeout(step, 160)
      return
    }
    await invoke<void>('download_start', { track: toBackendTrack(track) })
  },

  async cancelDownload(id: string): Promise<void> {
    if (!isTauri) { mockDownloads.delete(id); return }
    await invoke<void>('download_cancel', { id })
  },

  async deleteDownload(id: string): Promise<void> {
    if (!isTauri) {
      mockDownloads.delete(id)
      const t = LIBRARY.find((x) => x.id === id); if (t) t.downloaded = false
      const reg = trackRegistry.get(id); if (reg) reg.downloaded = false
      return
    }
    await invoke<void>('download_delete', { id })
  },

  async getAudioDevices(): Promise<string[]> {
    if (!isTauri) return ['System default', 'Speakers', 'Headphones', 'HDMI output']
    await ensureDeviceMap()
    // UI-AUDIT-2 S2: player_audio_devices returns [] while libmpv loads
    // (API.md). Retry in the background — never block init() on it — so a slow
    // first enumeration doesn't leave only 'System default' for the session.
    if (!deviceNameByLabel.size) {
      void (async () => {
        for (let i = 0; i < 5 && !deviceNameByLabel.size; i++) {
          await new Promise((r) => setTimeout(r, 1000))
          await ensureDeviceMap(true)
        }
      })()
    }
    return [...deviceNameByLabel.keys()]
  },

  /** Re-enumerate WASAPI devices (audit S1) so a newly plugged device is
   *  selectable and its label resolves before the setting is saved. */
  async refreshDevices(): Promise<string[]> {
    if (!isTauri) return ['System default', 'Speakers', 'Headphones', 'HDMI output']
    await ensureDeviceMap(true)
    return [...deviceNameByLabel.keys()]
  },

  async cacheStats(): Promise<{ bytes: number; files: number; maxBytes: number }> {
    if (!isTauri) {
      const mb = ls.get<Partial<Settings>>('k4.mock.settings', {}).cacheMb ?? DEFAULT_SETTINGS.cacheMb
      return { bytes: mb * 1_000_000, files: 0, maxBytes: 1073741824 }
    }
    return invoke<{ bytes: number; files: number; maxBytes: number }>('stream_cache_stats')
  },

  async getSettings(): Promise<Settings> {
    if (!isTauri) {
      const saved = ls.get<Partial<Settings>>('k4.mock.settings', {})
      const out = { ...DEFAULT_SETTINGS, ...saved, eqBands: saved.eqBands ?? DEFAULT_SETTINGS.eqBands }
      // Migrate pre-contract labels ('High (320 kbps)', device names) to current UI labels.
      const q = String(saved.audioQuality ?? '')
      out.audioQuality = q === 'Balanced' ? 'Balanced' : q === 'DataSaver' || q === 'Data saver' ? 'Data saver' : 'High'
      if (out.outputDevice === 'auto' || (typeof out.outputDevice === 'string' && out.outputDevice.startsWith('wasapi/'))) out.outputDevice = 'System default'
      // UI-AUDIT-2 C6: pitch reaches the live mpv chain verbatim — clamp to the
      // UI slider range (0.5–2) whatever a tampered store may contain.
      if (typeof out.pitch !== 'number' || !Number.isFinite(out.pitch)) out.pitch = 1
      else if (out.pitch < 0.5 || out.pitch > 2) out.pitch = Math.min(2, Math.max(0.5, out.pitch))
      out.importedColorSchemes = sanitizeImportedSchemes(saved.importedColorSchemes)
      return out
    }
    const raw = await invoke<Record<string, unknown>>('get_settings').catch(() => ({} as Record<string, unknown>))
    captureExtras(raw)
    await ensureDeviceMap()
    const ui = { ...DEFAULT_SETTINGS, ...(raw as Partial<Settings>) }
    for (const k of BACKEND_LIVE_KEYS) delete (ui as unknown as Record<string, unknown>)[k]
    ui.audioQuality = qualityFromBackend(raw.audioQuality)
    ui.outputDevice = typeof raw.audioDevice === 'string'
      ? (deviceLabelByName.get(raw.audioDevice) ?? (raw.audioDevice === 'auto' ? 'System default' : raw.audioDevice))
      : 'System default'
    ui.resumePlayback = typeof raw.resumeOnStart === 'boolean' ? raw.resumeOnStart : (ui.resumePlayback ?? DEFAULT_SETTINGS.resumePlayback)
    if (typeof raw.speed === 'number' && Number.isFinite(raw.speed)) ui.speed = Math.max(0.25, Math.min(3, raw.speed))
    if (typeof raw.ytCookies !== 'string' || !['None', 'Chrome', 'Edge', 'Firefox'].includes(raw.ytCookies)) ui.ytCookies = 'None'
    if (typeof raw.smartFallback !== 'boolean') ui.smartFallback = true
    if (typeof raw.persistentQueue !== 'boolean') ui.persistentQueue = true
    if (typeof raw.minimizeToTray !== 'boolean') ui.minimizeToTray = DEFAULT_SETTINGS.minimizeToTray
    const mode = String(raw.themeMode ?? '').toLowerCase()
    ui.themeMode = mode === 'light' || mode === 'system' ? mode : 'dark'
    ui.scheme = typeof ui.scheme === 'string' && ui.scheme ? ui.scheme : (mode === 'light' ? 'k4-light' : 'k4-dark')
    ui.microAnimations = ui.microAnimations !== false
    if (!BACKGROUNDS.some(([id]) => id === ui.backgroundStyle)) ui.backgroundStyle = 'GlowAura'
    ui.navPosition = ui.navPosition === 'Bottom' ? 'Bottom' : 'Side'
    ui.islandPosition = ui.islandPosition === 'Left' || ui.islandPosition === 'Right' ? ui.islandPosition : 'Center'
    ui.hiddenNav = typeof ui.hiddenNav === 'string' ? ui.hiddenNav : ''
    ui.panelOpacity = Math.max(15, Math.min(100, Number(ui.panelOpacity) || 70))
    ui.glassStrength = Math.max(0, Math.min(100, Number(ui.glassStrength ?? 70)))
    ui.backdropBlur = Math.max(0, Math.min(100, Number(ui.backdropBlur) || 0))
    ui.backdropDim = Math.max(0, Math.min(90, Number(ui.backdropDim) || 0))
    if (ui.blurLevel !== 1 && ui.blurLevel !== 2) ui.blurLevel = 2
    if (ui.motionIntensity !== 'subtle') ui.motionIntensity = 'full'
    if (typeof raw.localFolders === 'string') {
      ui.libraryFolders = raw.localFolders.split(';').map((s) => s.trim()).filter(Boolean)
    }
    if (!Array.isArray(ui.eqBands) || ui.eqBands.length !== 5) ui.eqBands = [...DEFAULT_SETTINGS.eqBands]
    // Pre-contract stores used eqEnabled; the real key wins when present.
    if (typeof raw.equalizerEnabled !== 'boolean' && typeof raw.eqEnabled === 'boolean') ui.equalizerEnabled = raw.eqEnabled
    // Real 10-band gains: keep a valid CSV, else the Flat preset.
    const gains = String(ui.equalizerGains ?? '').split(',').map((s) => Number.parseFloat(s.trim()))
    if (gains.length !== 10 || gains.some((g) => !Number.isFinite(g))) ui.equalizerGains = DEFAULT_SETTINGS.equalizerGains
    else ui.equalizerGains = gains.map((g) => Math.max(-12, Math.min(12, g)).toFixed(1)).join(',')
    if (ui.uiScale !== 90 && ui.uiScale !== 110 && ui.uiScale !== 125) ui.uiScale = 100
    if (ui.cornerRadius !== 8 && ui.cornerRadius !== 34) ui.cornerRadius = 22
    if (ui.uiFont !== 'system') ui.uiFont = 'poppins'
    if (![0, 25, 50, 75, 100].includes(ui.wideStage)) ui.wideStage = Math.max(0, Math.min(100, Math.round(ui.wideStage ?? 0)))
    if (ui.reverb !== 'SmallRoom' && ui.reverb !== 'LargeHall') ui.reverb = 'None'
    if (typeof ui.pitch !== 'number' || !Number.isFinite(ui.pitch)) ui.pitch = 1
    // UI-AUDIT-2 C6: the backend stores pitch unclamped (player.rs applies it
    // verbatim) — clamp on load to the same 0.5–2 range the sliders enforce.
    else if (ui.pitch < 0.5 || ui.pitch > 2) ui.pitch = Math.min(2, Math.max(0.5, ui.pitch))
    ui.importedColorSchemes = sanitizeImportedSchemes(raw.importedColorSchemes)
    // The Kotlin picker stores the name without the Tauri picker prefix.
    if (raw.scheme === raw.colorScheme && ui.importedColorSchemes.some((s) => s.name === ui.scheme)) {
      ui.scheme = `imported:${ui.scheme}`
    }
    return ui
  },

  async saveSettings(s: Partial<Settings>): Promise<void> {
    if (!isTauri) { ls.set('k4.mock.settings', { ...ls.get('k4.mock.settings', {}), ...s }); return }
    const patch: Record<string, unknown> = { ...s }
    delete patch.outputDevice
    delete patch.resumePlayback
    delete patch.libraryFolders
    for (const key of ['accentColorHex', 'colorScheme', 'glassmorphism', 'reducedMotion', 'equalizerPreset']) delete patch[key]
    for (const k of BACKEND_LIVE_KEYS) delete patch[k]
    if (s.audioQuality !== undefined) patch.audioQuality = qualityToBackend(s.audioQuality)
    if (s.outputDevice !== undefined) patch.audioDevice = deviceNameByLabel.get(s.outputDevice)
      ?? (s.outputDevice.startsWith('wasapi/') ? s.outputDevice : 'auto')
    if (s.resumePlayback !== undefined) patch.resumeOnStart = s.resumePlayback
    if (s.libraryFolders !== undefined) patch.localFolders = s.libraryFolders.join(';')
    if ('importedColorSchemes' in patch) patch.importedColorSchemes = sanitizeImportedSchemes(s.importedColorSchemes)
    await invoke<unknown>('update_settings', { patch })
  },

  async scanLibrary(folders: string[] = []): Promise<Track[]> {
    if (!isTauri) return []
    // The backend always adds the user's Music folder and the saved folders.
    const raw = await invoke<BackendTrack[]>('library_scan_local', { folders })
    return asTracks(raw)
  },

  clearCache(): Promise<void> {
    return call<void>('stream_cache_clear', undefined, () => {
      const s = { ...ls.get<Partial<Settings>>('k4.mock.settings', {}), cacheMb: 0 }
      ls.set('k4.mock.settings', s)
    })
  },

  async resetSettings(): Promise<void> {
    if (!isTauri) { ls.set('k4.mock.settings', DEFAULT_SETTINGS); return }
    await api.saveSettings({ ...DEFAULT_SETTINGS })
  },

  async getVersion(): Promise<string> {
    if (!isTauri) return '2.14.30 (mock)'
    try {
      const info = await invoke<{ version?: string }>('app_info')
      return info?.version ? String(info.version) : '2.14.30'
    } catch { return '2.14.30' }
  },

  async checkTools(): Promise<{ ytDlp: string; libmpv: string; qjs: string }> {
    if (!isTauri) return { ytDlp: '2026.08.19 (mock)', libmpv: 'available (mock)', qjs: 'available (mock)' }
    try {
      const info = await invoke<{ ytDlpAvailable?: boolean; libmpvAvailable?: boolean; qjsAvailable?: boolean }>('app_info')
      return {
        ytDlp: info?.ytDlpAvailable ? 'available' : 'not found',
        libmpv: info?.libmpvAvailable ? 'available' : 'not found',
        qjs: info?.qjsAvailable ? 'available' : 'not found',
      }
    } catch { return { ytDlp: 'not found', libmpv: 'not found', qjs: 'not found' } }
  },

  async getStartup(): Promise<boolean> {
    if (!isTauri) return mockStartup
    return invoke<boolean>('startup_get')
  },

  async setStartup(enabled: boolean): Promise<void> {
    if (!isTauri) {
      // Smoke hook: localStorage k4.mock.startupFail=1 makes the mock reject,
      // so the UI rollback path is assertable in browser tests.
      if (ls.get<unknown>('k4.mock.startupFail', false)) throw new Error('Mock startup registration failed')
      mockStartup = enabled
      ls.set('k4.mock.startup', enabled)
      return
    }
    await invoke<void>('startup_set', { enabled })
  },

  async importSchemes(text: string): Promise<ImportedScheme[]> {
    if (!isTauri) {
      const incoming = mockParseColorIni(text)
      const saved = ls.get<Partial<Settings>>('k4.mock.settings', {})
      const merged = sanitizeImportedSchemes(saved.importedColorSchemes)
      for (const s of incoming) {
        const at = merged.findIndex((x) => x.name === s.name)
        if (at >= 0) merged[at] = s
        else if (merged.length < 8) merged.push(s)
        else throw new Error('Too many imported colour schemes (max 8)')
      }
      ls.set('k4.mock.settings', { ...saved, importedColorSchemes: merged })
      return incoming
    }
    const raw = await invoke<unknown>('scheme_import', { text })
    return sanitizeImportedSchemes(raw)
  },

  async exportLibrary(path: string, sqlite?: boolean): Promise<void> {
    if (!isTauri) { ls.set('k4.mock.backupPath', mockValidateBackupPath(path)); return }
    await invoke<void>('library_export', { path, sqlite })
  },

  async importLibrary(path: string, mergeSqlite = false): Promise<boolean> {
    if (!isTauri) {
      const p = mockValidateBackupPath(path)
      if (ls.get<string>('k4.mock.backupPath', '') !== p) throw new Error('Backup file not found')
      return false
    }
    return invoke<boolean>('library_import', { path, stageSqlite: !mergeSqlite, sqliteOnly: mergeSqlite })
  },

  libraryRestoreStatus(): Promise<{ pending: boolean; error: string | null }> {
    return call('library_restore_status', undefined, () => ({ pending: false, error: null }))
  },
  cancelLibraryRestore(): Promise<void> { return call('library_cancel_restore', undefined, () => undefined) },
  restartForLibraryRestore(): Promise<void> { return call('library_restart_for_restore', undefined, () => undefined) },
  confirmMainWindowReady(): Promise<boolean> { return call('main_window_ready', undefined, () => false) },
  setWindowCaption(dark: boolean | null, background: string, foreground: string): Promise<void> {
    return call('window_set_caption', { dark, background, foreground }, () => undefined)
  },

  async ytdlpVersion(): Promise<YtdlpVersion> {
    if (!isTauri) return { installed: '2026.08.19', latest: '2026.08.19', outdated: false }
    const r = await invoke<unknown>('ytdlp_version').catch(() => null) as Record<string, unknown> | null
    return {
      installed: typeof r?.installed === 'string' ? r.installed : null,
      latest: typeof r?.latest === 'string' ? r.latest : null,
      outdated: r?.outdated === true,
    }
  },
}

export { repeatFromBackend }

/** Mock catalog exposed for the "generate a big list" demo + tests. */
export const mockCatalog = LIBRARY

/** `[mm:ss.xx]line` lyrics as timed lines. */
export function parseLrc(text: string): Array<{ at: number; text: string }> {
  const out: Array<{ at: number; text: string }> = []
  for (const raw of text.split(/\r?\n/)) {
    const times = [...raw.matchAll(/\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g)]
    if (!times.length) continue
    const line = raw.replace(/\[[^\]]*\]/g, '').replace(/<\d+:\d+[.:]\d+>/g, '').trim()
    for (const m of times) out.push({ at: Number(m[1]) * 60 + Number(m[2]) + Number(`0.${m[3] ?? 0}`), text: line })
  }
  return out.sort((x, y) => x.at - y.at)
}
