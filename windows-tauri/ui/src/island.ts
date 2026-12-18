/* The music island (port of MusicIsland.kt). It mirrors the player; all state lives in the Rust backend,
   which also tells it when the pointer is on it (island.rs). */
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { api, parseLrc, providerArtwork } from './api'
import { coverColor, sizedArtwork, spotifyCoverId, youtubeCover } from './cover'
import { svgIcon } from './icons'

interface Song { id: string; title: string; artists: string | null; thumbnailUrl: string | null }
interface State {
  current: Song | null
  upNext: Song[]
  index: number
  repeatMode: 'Off' | 'One' | 'All'
  segmentLooping: boolean
  playing: boolean
  buffering: boolean
  durationSeconds: number
  positionSeconds: number
}
interface Prefs {
  volume: number
  muted: boolean
  reduceMotion?: boolean
  islandHoverOpen?: boolean
  islandPosition?: string
  islandArtwork?: boolean
  islandAnimations?: boolean
  islandAnnounceNext?: boolean
}

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T
const run = (cmd: string, args?: Record<string, unknown>) => { void invoke(cmd, args).catch(() => undefined) }
const island = el('island'), seek = el<HTMLInputElement>('seek'), vol = el<HTMLInputElement>('vol')
const clock = (s: number) => { s = Math.max(0, Math.floor(s)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}` }

/** The same springs as the original, as CSS easing curves. `seconds` must match the transition in island.css. */
function spring(damping: number, stiffness: number, seconds: number): string {
  const w = Math.sqrt(stiffness), d = w * Math.sqrt(1 - damping * damping)
  const at = (t: number) => 1 - Math.exp(-damping * w * t) * (Math.cos(d * t) + (damping * w / d) * Math.sin(d * t))
  return `linear(${Array.from({ length: 33 }, (_, i) => (i === 32 ? 1 : at((i / 32) * seconds)).toFixed(3)).join(',')})`
}
island.style.setProperty('--spring-w', spring(0.58, 400, 0.62))
island.style.setProperty('--spring-h', spring(0.52, 200, 0.85))

for (const [id, name, px] of [
  ['prev', 'prev', 18], ['next', 'next', 18], ['mute', 'vol', 18], ['words', 'lyrics', 17],
  ['previewNext', 'list', 17], ['closeUpcoming', 'chevL', 16],
] as const) el(id).innerHTML = svgIcon(name, px)
document.querySelector('.note')!.innerHTML = '<img src="/k4_logo.png" width="38" height="38" alt="">'

/* ---- open and fold ---- */
let state: State | null = null
let open = false, lyricsOn = false, hoverOpens = true, hovered = false
let showArtwork = true
let activeSlider: HTMLInputElement | null = null
let stagger: number | undefined
let manualPreview = false
let lastShape = ''
/** Tells the window which part of it takes the mouse; `held` keeps it all while a slider is dragged. */
function reportShape() {
  const width = Math.max(1, Math.min(innerWidth - 24, manualPreview ? 348 : !open ? 192 : !state?.current ? 300 : lyricsOn ? 800 : 520))
  const height = manualPreview ? card.offsetHeight + 6 : !open ? 36 : state?.current ? 136 : 74
  const position = document.body.dataset.position
  const left = position === 'left' ? 12 : position === 'right' ? innerWidth - width - 12 : (innerWidth - width) / 2
  const hold = !!activeSlider
  const key = `${left}|${width}|${height}|${hold}`
  if (key === lastShape) return
  lastShape = key
  run('island_shape', { left, width, height, hold })
}
window.addEventListener('resize', reportShape)
function setOpen(want: boolean) {
  if (open === want) return
  open = want
  island.classList.toggle('open', open)
  // Liquid: opening, the width goes first and the height follows; folding is the other way round.
  const [first, second, wait] = open ? ['wide', 'tall', 70] as const : ['tall', 'wide', 110] as const
  island.classList.toggle(first, open)
  window.clearTimeout(stagger)
  if (island.classList.contains('calm')) island.classList.toggle(second, open)
  else stagger = window.setTimeout(() => island.classList.toggle(second, open), wait)
  if (open) { paintArtwork(); paintTime(state?.positionSeconds ?? 0); if (lyricsOn) void loadWords() }
  paintUpcoming()
  reportShape()
}
const follow = () => { if (!activeSlider && !manualPreview) setOpen(hovered && (hoverOpens || open)) }
void listen<boolean>('island://hover', (e) => { hovered = e.payload; follow() })
el('pad').onclick = () => setOpen(true)
for (const slider of [seek, vol]) {
  slider.onpointerdown = (event) => { slider.setPointerCapture(event.pointerId); activeSlider = slider; reportShape() }
  slider.onlostpointercapture = () => { activeSlider = null; reportShape(); follow() }
}

/* ---- what is playing ---- */
let coverKey = ''
let artworkSequence = 0
const art = el<HTMLImageElement>('art'), soft = el<HTMLImageElement>('soft')
function drawArtwork(src: string | undefined, sequence: number, fallback?: string) {
  if (sequence !== artworkSequence) return
  if (src) {
    art.onerror = () => drawArtwork(fallback === src ? undefined : fallback, sequence)
    art.src = soft.src = sizedArtwork(src, 120)
  } else {
    art.onerror = null
    if (showArtwork) art.src = '/k4_logo.png'
    else art.removeAttribute('src')
    soft.removeAttribute('src')
  }
  soft.hidden = !src
  island.style.removeProperty('--tint')
  if (src) void coverColor(src).then((c) => {
    if (sequence === artworkSequence && c) island.style.setProperty('--tint', c)
  })
}
function paintArtwork() {
  const t = state?.current
  const src = showArtwork && t ? providerArtwork(t.thumbnailUrl) : undefined
  const fallback = showArtwork && t ? youtubeCover(t.id) : undefined
  const spotify = showArtwork && open && t && !src ? spotifyCoverId(t.id) : undefined
  const key = `${showArtwork}|${t?.id ?? ''}|${src ?? ''}|${spotify ?? ''}`
  art.hidden = !showArtwork
  if (key === coverKey) return
  coverKey = key
  const sequence = ++artworkSequence
  drawArtwork(src ?? fallback, sequence, fallback)
  if (spotify) void api.resolveLink(`spotify:track:${spotify}`).then((r) => {
    const resolved = r.tracks[0]?.artwork
    if (resolved) drawArtwork(resolved, sequence)
  }).catch(() => undefined)
}

function paint(s: State) {
  const before = state?.current?.id
  const changed = before !== s.current?.id || state?.index !== s.index
  state = s
  if (changed) {
    announcedKey = ''
    clearAnnouncement()
  } else {
    checkAnnouncement()
  }
  const t = s.current
  island.classList.toggle('none', !t)
  const toggle = el('toggle')
  const mode = s.buffering && s.playing ? 'buffering' : s.playing ? 'pause' : 'playT'
  if (toggle.dataset.mode !== mode) {
    toggle.dataset.mode = mode
    toggle.innerHTML = mode === 'buffering' ? '<span class="spin"></span>' : svgIcon(mode, 24)
    toggle.setAttribute('aria-label', s.playing ? 'Pause' : 'Play')
  }
  paintTime(s.positionSeconds)
  paintArtwork()
  paintUpcoming()
  if (t?.id === before) return
  reportShape()
  if (!t) return
  el('title').textContent = t.title
  el('artist').textContent = t.artists ?? ''
  if (before) { island.classList.add('bump'); window.setTimeout(() => island.classList.remove('bump'), 260) }
  words = null
  if (open && lyricsOn) void loadWords()
}
function paintTime(at: number) {
  if (state) state.positionSeconds = at
  if (!open) return
  const of = state?.durationSeconds ?? 0
  if (activeSlider !== seek && !previewSeek) seek.value = String(of > 0 ? Math.round((at / of) * 1000) : 0)
  const shown = activeSlider === seek || previewSeek ? (Number(seek.value) / 1000) * of : at
  seek.style.setProperty('--fill', `${Number(seek.value) / 10}%`)
  el('pos').textContent = clock(shown)
  el('left').textContent = `-${clock(of - shown)}`
  followWords(at)
}
let previewSeek = false
seek.oninput = () => {
  previewSeek = true
  paintTime(state?.positionSeconds ?? 0)
  previewSeek = false
}
seek.onchange = () => { const to = (Number(seek.value) / 1000) * (state?.durationSeconds ?? 0); run('player_seek', { seconds: to }); if (state) state.positionSeconds = to }
el('song').onclick = () => { hovered = false; setOpen(false); run('island_show_player') }
el('prev').onclick = () => run('player_previous')
el('toggle').onclick = () => run('player_toggle')
el('next').onclick = () => run('player_next')

/* ---- up-next card ---- */
let announceNext = false
let announcement = ''
let announcedKey = ''
let nextTimer: number | undefined
let manualTimer: number | undefined
let paintedNext = ''
let loadedPreview: { id: string; source: Promise<string | undefined> } | undefined
const card = el('upcoming'), cardArt = el<HTMLImageElement>('upcomingArt')
function paintUpcoming() {
  const visible = manualPreview || (!open && !!announcement)
  if (card.hidden === visible) card.hidden = !visible
  document.body.classList.toggle('show-upcoming', visible)
  if (!visible) { paintedNext = ''; return }
  const songs = state?.upNext ?? []
  const song = songs[0]
  const following = manualPreview ? songs.slice(1, 3) : []
  const label = state?.repeatMode === 'One' ? 'Repeating' : manualPreview ? 'Up next' : 'Next song'
  const key = JSON.stringify([label, manualPreview, showArtwork, song, following.map((track) => track.title)])
  if (key === paintedNext) return
  paintedNext = key
  card.dataset.manual = String(manualPreview)
  el('closeUpcoming').hidden = !manualPreview
  el('upcomingLabel').textContent = label
  el('upcomingTitle').textContent = song?.title ?? 'No next song queued'
  el('upcomingArtist').textContent = song?.artists ?? ''
  const list = el('upcomingFollowing')
  list.hidden = !following.length
  list.replaceChildren(...following.map((track) => {
    const row = document.createElement('li')
    const title = document.createElement('span')
    title.textContent = track.title
    row.append(title)
    return row
  }))
  if (manualPreview) reportShape()
  cardArt.hidden = !song || !showArtwork
  cardArt.onerror = null
  cardArt.removeAttribute('src')
  if (!song || !showArtwork) return
  const fallback = youtubeCover(song.id) ?? '/k4_logo.png'
  const source = providerArtwork(song.thumbnailUrl)
  cardArt.onerror = () => {
    if (cardArt.getAttribute('src') !== fallback) cardArt.src = fallback
    else cardArt.hidden = true
  }
  cardArt.src = source ? sizedArtwork(source, 120) : fallback
  const spotify = !source && spotifyCoverId(song.id)
  if (spotify) {
    if (loadedPreview?.id !== spotify) loadedPreview = {
      id: spotify, source: api.resolveLink(`spotify:track:${spotify}`).then((link) => link.tracks[0]?.artwork).catch(() => undefined),
    }
    void loadedPreview.source.then((artwork) => {
      if (artwork && paintedNext === key && !card.hidden) cardArt.src = artwork
    })
  }
}
function clearAnnouncement() {
  window.clearTimeout(nextTimer)
  if (announcement) { announcement = ''; paintUpcoming() }
}
function checkAnnouncement() {
  const s = state
  const next = s?.upNext?.[0]
  if (!announceNext || document.hidden || !s?.current || !next || !s.playing || s.buffering || s.segmentLooping || s.repeatMode === 'One' || s.durationSeconds <= 0) {
    clearAnnouncement()
    return
  }
  const key = JSON.stringify([s.index, s.current.id, next.id])
  const remaining = s.durationSeconds - s.positionSeconds
  const lead = Math.min(8, s.durationSeconds / 2)
  if (remaining > lead + 1) announcedKey = ''
  if (announcement && (announcement !== key || remaining > lead || remaining <= 0)) clearAnnouncement()
  if (remaining <= 0 || remaining > lead || announcedKey === key || open || manualPreview) return
  announcedKey = announcement = key
  paintUpcoming()
  nextTimer = window.setTimeout(clearAnnouncement, 5500)
}
function closePreview() {
  manualPreview = false
  window.clearTimeout(manualTimer)
  el('previewNext').setAttribute('aria-expanded', 'false')
  follow()
  paintUpcoming()
  reportShape()
}
el('previewNext').onclick = () => {
  manualPreview = true
  clearAnnouncement()
  el('previewNext').setAttribute('aria-expanded', 'true')
  window.clearTimeout(manualTimer)
  manualTimer = window.setTimeout(closePreview, 8000)
  paintUpcoming()
  reportShape()
}
el('closeUpcoming').onclick = closePreview

/* ---- volume ---- */
let volume = 80, muted = false
function paintVolume() {
  const shown = muted ? 0 : volume
  vol.value = String(shown)
  vol.style.setProperty('--fill', `${shown}%`)
  el('volText').textContent = muted ? 'Muted' : `${volume}%`
  el('mute').setAttribute('aria-label', muted ? 'Unmute' : 'Mute')
  el('mute').setAttribute('aria-pressed', String(muted))
  el('mute').classList.toggle('off', shown === 0)
}
function previewVolume(v: number) {
  volume = Math.max(0, Math.min(100, Math.round(v)))
  if (volume) muted = false
  paintVolume()
}
let pendingVolume: number | undefined
function commitVolume() {
  window.clearTimeout(pendingVolume)
  pendingVolume = undefined
  run('player_set_volume', { percent: volume })
}
vol.oninput = () => previewVolume(Number(vol.value))
vol.onchange = commitVolume
el('mute').onclick = () => { muted = !muted; paintVolume(); run('player_set_muted', { muted }) }
el('volRow').addEventListener('wheel', (e) => {
  if (!e.deltaY) return
  previewVolume((muted ? 0 : volume) + (e.deltaY < 0 ? 5 : -5))
  window.clearTimeout(pendingVolume)
  pendingVolume = window.setTimeout(commitVolume, 85)
}, { passive: true })

/* ---- lyrics ---- */
let words: { id: string; lines: Array<{ at: number; text: string }>; line: number } | null = null
el('words').onclick = () => {
  lyricsOn = !lyricsOn
  island.classList.toggle('lyr', lyricsOn)
  el('words').setAttribute('aria-pressed', String(lyricsOn))
  reportShape()
  if (lyricsOn) void loadWords()
}
async function loadWords() {
  const t = state?.current
  if (!t || words?.id === t.id) return
  const mine: NonNullable<typeof words> = { id: t.id, lines: [], line: -1 }
  words = mine
  const box = el('scroll')
  box.innerHTML = '<div class="msg"><span class="spin"></span></div>'
  const found = await invoke<{ plain: string; synced: string }>('lyrics_get', { track: t }).catch(() => ({ plain: '', synced: '' }))
  if (words !== mine) return
  mine.lines = parseLrc(found.synced)
  box.replaceChildren(...(mine.lines.length ? mine.lines.map((l) => {
    const p = document.createElement('p'); p.textContent = l.text || '♪'; p.onclick = () => run('player_seek', { seconds: l.at }); return p
  }) : [Object.assign(document.createElement('div'), { className: 'msg', textContent: found.plain.trim() ? 'Lyrics are not synced' : 'Lyrics not available' })]))
  followWords(state?.positionSeconds ?? 0)
}
function followWords(at: number) {
  if (!lyricsOn || !words?.lines.length) return
  let line = 0
  while (line + 1 < words.lines.length && words.lines[line + 1].at <= at + 0.3) line++
  if (line === words.line) return
  words.line = line
  const box = el('scroll')
  const rows = [...box.children] as HTMLElement[]
  rows.forEach((p, i) => { p.className = i === line ? 'on' : Math.abs(i - line) === 1 ? 'near' : '' })
  box.scrollTo({ top: rows[line].offsetTop - box.clientHeight / 2 + rows[line].clientHeight / 2, behavior: island.classList.contains('calm') ? 'auto' : 'smooth' })
}

/* ---- wiring ---- */
function prefs(p: Prefs) {
  volume = p.volume ?? 80; muted = !!p.muted; hoverOpens = p.islandHoverOpen !== false
  document.body.dataset.position = p.islandPosition === 'Left' ? 'left' : p.islandPosition === 'Right' ? 'right' : 'center'
  showArtwork = p.islandArtwork !== false
  if (!announceNext && p.islandAnnounceNext === true) announcedKey = ''
  announceNext = p.islandAnnounceNext === true
  island.classList.toggle('calm', !!p.reduceMotion || p.islandAnimations === false)
  paintArtwork()
  checkAnnouncement()
  paintUpcoming()
  reportShape()
  paintVolume()
}
let stateEvents = 0
void listen<State>('player://state', (e) => { stateEvents++; paint(e.payload) }).then(async () => {
  const before = stateEvents
  const snapshot = await invoke<State>('player_state').catch(() => null)
  if (snapshot && before === stateEvents) paint(snapshot)
})
void listen<{ positionSeconds: number; durationSeconds: number }>('player://position', (e) => {
  if (state) state.durationSeconds = e.payload.durationSeconds
  paintTime(e.payload.positionSeconds)
  checkAnnouncement()
})
let settingsEvents = 0
void listen<Prefs>('island://settings', (e) => { settingsEvents++; prefs(e.payload) }).then(async () => {
  const before = settingsEvents
  const snapshot = await invoke<Prefs>('get_settings').catch(() => null)
  if (snapshot && before === settingsEvents) prefs(snapshot)
})
void listen<{ volume: number; muted: boolean }>('player://volume', (e) => {
  if (activeSlider !== vol && pendingVolume === undefined) { volume = e.payload.volume; muted = e.payload.muted; paintVolume() }
})
reportShape()
document.addEventListener('visibilitychange', checkAnnouncement)
