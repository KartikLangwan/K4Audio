// Interaction smoke test (Playwright-core driving the installed Edge/Chrome).
// Dev-only tool, not a runtime dependency:
//   npm i --no-save --package-lock=false playwright-core
//   npm run build && npm run preview   (serves :1420)
//   node scripts/smoke.mjs
import { chromium } from 'playwright-core'
import { existsSync } from 'node:fs'

const EXE = ['C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe'].find((p) => existsSync(p))
if (!EXE) { console.error('FAIL no Edge/Chrome found'); process.exit(1) }
const BASE = `http://localhost:${process.env.K4_PORT ?? 1420}`

const errors = []
const check = (name, ok) => { console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}`); if (!ok) process.exitCode = 1 }

const browser = await chromium.launch({ executablePath: EXE, headless: true })
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  await page.addInitScript(() => { window.open = (url) => { document.documentElement.dataset.testOpenedUrl = String(url); return null } })
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()) })
  // Rarely used settings are folded away; the checks below need them open.
  await page.addInitScript(() => new MutationObserver(() => document.querySelectorAll('details.more:not([open])').forEach((d) => { d.open = true })).observe(document, { childList: true, subtree: true }))
  page.on('pageerror', (e) => errors.push(String(e)))
  await page.goto(`${BASE}/#/home`)
  await page.waitForSelector('.trow')
  check('home renders quick picks', (await page.locator('.trow').count()) >= 8)
  await page.waitForFunction(() => document.querySelector('.home-developer-strip img')?.naturalWidth > 0)
  check('Home uses the loaded personal logo and keeps the K4 app logo', await page.evaluate(() =>
    document.querySelector('.home-developer-strip img')?.getAttribute('src') === '/kartik-profile.webp' &&
    Boolean(document.querySelector('.brand img[src="/k4_logo.png"]'))))
  for (const [id, url] of [['home-developer-portfolio', 'https://kartiklangwan.runs-on.dev/'], ['home-developer-github', 'https://github.com/kartiklangwan']]) {
    await page.locator(`#${id}`).focus()
    await page.keyboard.press('Enter')
    check(`Home ${id} opens the expected URL`, await page.evaluate(() => document.documentElement.dataset.testOpenedUrl) === url)
  }
  await page.locator('#home-developer-about').click()
  await page.waitForSelector('.creator-card')
  check('Home links to the full developer profile', (await page.locator('.creator-card h4').first().textContent()) === 'Kartik Langwan')
  check('About uses the same personal logo', await page.locator('.creator-avatar').getAttribute('src') === '/kartik-profile.webp')
  await page.goto(`${BASE}/#/home`)
  await page.locator('#home-history-link').click()
  await page.waitForURL('**/#/history')
  check('Listening activity opens History', true)
  await page.goto(`${BASE}/#/home`)
  check('dark Home shortcuts use the light theme text token', await page.locator('.quick-card').first().evaluate((el) => getComputedStyle(el).color === 'rgb(245, 245, 245)'))
  check('player bar shows a track', (await page.locator('[data-pb="title"]').textContent())?.length > 0)

  // Play -> mock position advances, button flips to Pause. Space on the focused button toggles back (native click).
  await page.locator('.playerbar [data-action="toggle-play"]').click()
  await page.waitForFunction(() => document.querySelector('[data-pb="pos"]').textContent !== '0:00')
  check('play advances position', true)
  check("play button flips to 'Pause'", (await page.locator('.playerbar [data-action="toggle-play"]').getAttribute('aria-label')) === 'Pause')
  await page.keyboard.press('Space')
  await page.waitForFunction(() => document.querySelector('.playerbar [data-action="toggle-play"]').getAttribute('aria-label') === 'Play')
  check('Space toggles pause', true)

  const before = await page.locator('[data-pb="title"]').textContent()
  await page.locator('.playerbar [data-action="next"]').click()
  await page.waitForFunction((t) => document.querySelector('[data-pb="title"]').textContent !== t, before)
  check('next changes track', true)

  // Search screen input -> results.
  await page.goto(`${BASE}/#/search`)
  await page.fill('#topSearch', 'monsoon')
  await page.waitForFunction(() => document.querySelector('#searchResults')?.textContent.includes('Monsoon Raga'))
  check('search shows Monsoon results', true)

  await page.fill('#topSearch', 'a')
  await page.locator('[data-action="search-more"]').waitFor()
  const firstPageHeight = await page.locator('#searchVList .vlist-spacer').evaluate((e) => e.offsetHeight)
  await page.locator('[data-action="search-more"]').click()
  await page.waitForFunction((h) => document.querySelector('#searchVList .vlist-spacer')?.offsetHeight > h, firstPageHeight)
  check('search appends the next page', true)
  await page.locator('[data-action="search-tab"][data-tab="videos"]').click()
  await page.waitForSelector('#searchVList [data-ctx="search-videos"]')
  check('videos use their own result list', true)
  await page.locator('[data-action="search-tab"][data-tab="songs"]').click()

  // Spotify link -> resolve banner.
  await page.fill('#topSearch', 'https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC')
  await page.waitForFunction(() => document.body.textContent.includes('song found'))
  check('spotify link banner appears', true)
  for (const kind of ['shorts', 'live', 'embed']) {
    const link = `https://www.youtube.com/${kind}/dQw4w9WgXcQ`
    await page.goto(`${BASE}/#/search?q=${encodeURIComponent(link)}`)
    await page.reload()
    await page.waitForFunction(() => document.querySelector('#searchResults')?.textContent.includes('song found'))
  }
  check('YouTube Shorts, Live and embed links open from search', true)

  // Library virtualization over the 800-song mock library.
  await page.goto(`${BASE}/#/library`)
  await page.waitForSelector('#libVList .trow')
  const rows = await page.locator('#libVList .trow').count()
  const spacerH = await page.locator('#libVList .vlist-spacer').evaluate((e) => e.style.height)
  check(`library virtualized (rows=${rows}, spacer=${spacerH})`, spacerH === '44800px' && rows > 0 && rows < 60)
  await page.evaluate(() => { const l = document.getElementById('libVList'); l.scrollTop = 46000; l.dispatchEvent(new Event('scroll')) })
  await page.waitForFunction(() => Number(document.querySelector('#libVList .trow .idx')?.textContent) > 690)
  check('virtual scroll reaches row 690+', true)
  await page.evaluate(() => { document.querySelector('#libVList').scrollTop = 0 })
  await page.setViewportSize({ width: 1440, height: 1600 })
  await page.waitForFunction((initial) => document.querySelectorAll('#libVList .trow').length > initial, rows)
  check('virtual rows fill a much taller window without scrolling', true)
  await page.setViewportSize({ width: 1440, height: 900 })

  // Settings: scheme switch applies + persists.
  await page.goto(`${BASE}/#/settings/themes`)
  await page.click('[data-action="scheme"][data-id="dracula"]')
  await page.waitForFunction(() => document.documentElement.dataset.scheme === 'dracula')
  check('scheme switch applies', true)
  check('settings persisted (mock localStorage)', await page.evaluate(() => JSON.parse(localStorage.getItem('k4.mock.settings') || '{}').scheme === 'dracula'))

  // Now Playing via mini-bar expand.
  await page.locator('.playerbar [data-action="open-now"]').first().click()
  await page.waitForSelector('.np-title')
  check('now playing shows current track', (await page.locator('.np-title').textContent()) === (await page.locator('[data-pb="title"]').textContent()))

  // Queue screen.
  await page.goto(`${BASE}/#/queue`)
  await page.waitForSelector('.queue-row')
  check('queue renders rows', (await page.locator('.queue-row').count()) >= 5)
  const firstQueued = await page.locator('#screen .queue-row .t-title').first().textContent()
  check('queue title remains visible beside the drag handle', await page.locator('#screen .queue-row .t-title').first().isVisible())
  await page.locator('#screen [data-drag="q:0"]').dragTo(page.locator('#screen [data-drop="q:1"]'))
  await page.waitForFunction((title) => document.querySelectorAll('#screen .queue-row .t-title')[1]?.textContent === title, firstQueued)
  check('drag reorders the queue', true)
  const repeat = page.locator('.playerbar [data-action="repeat"]')
  await repeat.click()
  await page.locator('#dlgRepeat[open]').waitFor()
  check('opening repeat options does not change the mode', await repeat.getAttribute('aria-label') === 'Repeat: off')
  await page.locator('#dlgRepeat [data-mode="one"]').click()
  await page.waitForFunction(() => document.querySelector('.playerbar [data-action="repeat"]')?.getAttribute('aria-label') === 'Repeat: one')
  await repeat.click()
  await page.locator('#dlgRepeat [data-mode="off"]').click()
  await page.waitForFunction(() => document.querySelector('.playerbar [data-action="repeat"]')?.getAttribute('aria-label') === 'Repeat: off')
  check('repeat one and off require explicit choices', true)
  await page.locator('.playerbar [data-action="pb-menu"]').click()
  await page.locator('[data-action="menu-share"]').click()
  check('song share shows selectable details', (await page.locator('#shareText').inputValue()).length > 0)
  await page.locator('#dlgShare [data-action="dialog-close"]').click()

  // '/' focuses the top search pill.
  await page.evaluate(() => document.body.focus())
  await page.keyboard.press('/')
  await page.waitForFunction(() => document.activeElement?.id === 'topSearch')
  check("'/' focuses search", true)

  // ---- Keyboard-only walkthrough + landmarks + aria-live + reduced transparency
  // Fresh load so sequential focus starts at the top of the document.
  await page.goto(`${BASE}/#/home`)
  await page.reload()
  await page.waitForSelector('.trow')
  await page.keyboard.press('Tab')
  check('first Tab lands on skip link', await page.evaluate(() => document.activeElement?.classList.contains('skip-link') ?? false))
  await page.keyboard.press('Enter')
  await page.waitForFunction(() => document.activeElement?.id === 'main')
  check('skip link focuses <main> (route unchanged)', await page.evaluate(() => location.hash === '#/home'))
  await page.keyboard.press('Tab')
  check('Tab after <main> enters content', await page.evaluate(() => document.getElementById('main')?.contains(document.activeElement) ?? false))

  check('exactly one main landmark', (await page.getByRole('main').count()) === 1)
  check('player bar is a labelled region', (await page.getByRole('region', { name: 'Now playing bar' }).count()) === 1)
  check('nav landmarks present', (await page.getByRole('navigation').count()) >= 1)

  // Tab (only) through sidebar -> topbar -> content until a track row-play button.
  await page.goto(`${BASE}/#/home`)
  await page.reload()
  await page.waitForSelector('.trow')
  await page.keyboard.press('Tab') // skip link
  await page.keyboard.press('Tab') // sidebar: Home
  check('second Tab reaches sidebar Home nav', await page.evaluate(() => document.activeElement?.textContent?.includes('Home') ?? false))
  await page.keyboard.press('Enter') // Home, keyboard only
  await page.waitForSelector('.trow .row-play')
  await page.keyboard.press('/')
  await page.waitForFunction(() => document.activeElement?.id === 'topSearch')
  await page.keyboard.type('monsoon')
  await page.keyboard.press('Enter')
  await page.waitForFunction(() => document.querySelector('.row-play[aria-label^="Play Monsoon Raga"]') !== null, null, { timeout: 5000 }).catch(async (error) => {
    const state = await page.evaluate(() => ({
      hash: location.hash,
      input: document.getElementById('topSearch')?.value,
      results: document.getElementById('searchResults')?.textContent?.slice(0, 200),
    }))
    throw new Error(`Keyboard search did not finish: ${JSON.stringify(state)}`, { cause: error })
  })
  let foundRow = false
  for (let i = 0; i < 60 && !foundRow; i++) {
    await page.keyboard.press('Tab')
    foundRow = await page.evaluate(() => document.activeElement?.classList.contains('row-play') && (document.activeElement.getAttribute('aria-label') ?? '').startsWith('Play Monsoon Raga'))
  }
  check('Tab reaches Monsoon Raga row-play button', foundRow)
  await page.keyboard.press('Enter')
  await page.waitForFunction(() => document.getElementById('npLive')?.textContent.includes('Monsoon Raga'))
  check('aria-live announces now-playing track', true)
  const liveBefore = await page.locator('#npLive').textContent()
  await page.keyboard.press('n') // global next-track shortcut
  await page.waitForFunction((before) => { const t = document.getElementById('npLive')?.textContent ?? ''; return t.length > 0 && t !== before }, liveBefore)
  check('aria-live announces next track (n shortcut)', true)

  // prefers-reduced-transparency -> solid panels, no backdrop blur, no blobs.
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-transparency', value: 'reduce' }] })
  await page.waitForTimeout(300)
  const glass = await page.locator('.sidebar.glass').evaluate((e) => { const cs = getComputedStyle(e); return { bf: cs.backdropFilter || cs.webkitBackdropFilter, bg: cs.backgroundColor } })
  const blobDisplay = await page.evaluate(() => getComputedStyle(document.body, '::before').display)
  check(`reduced-transparency: backdrop-filter none (got "${glass.bf}", bg ${glass.bg})`, glass.bf === 'none' && blobDisplay === 'none')
  await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-transparency', value: '' }] })

  // ---- CSP final sweep: no inline event-handler attributes, no inline scripts.
  const inlineHandlers = await page.evaluate(() => {
    const bad = []
    for (const el of document.querySelectorAll('*')) {
      for (const a of el.getAttributeNames()) if (/^on/i.test(a)) bad.push(`${el.tagName}[${a}]`)
    }
    for (const s of document.querySelectorAll('script')) if (!s.src) bad.push('inline <script>')
    return bad
  })
  check(`no inline handlers/scripts under CSP (${inlineHandlers.join(',') || 'none'})`, inlineHandlers.length === 0)

  // Broken cover art: delegated capture 'error' listener removes the <img>.
  // Settings search across all pages: 'eq' -> Audio effects (audio page).
  await page.goto(`${BASE}/#/settings/appearance`)
  await page.waitForSelector('#setSearch')
  await page.fill('#setSearch', 'eq')
  await page.waitForSelector('#setSearchResults [data-action="set-jump"]')
  check('settings search "eq" finds a hit', (await page.locator('#setSearchResults').textContent())?.includes('Equalizer') ?? false)
  await page.locator('#setSearchResults [data-action="set-jump"]').first().click()
  await page.waitForFunction(() => location.hash === '#/settings/effects')
  await page.waitForSelector('[data-set-page="effects"]')
  check('settings search jumps to Audio effects page', (await page.locator('[data-set-page="effects"]').textContent())?.includes('Equalizer') ?? false)

  // Row overflow menu: one reused panel with Play next / Add to queue.
  await page.goto(`${BASE}/#/home`)
  await page.reload()
  await page.waitForSelector('.trow [data-action="row-menu"]')
  await page.locator('.trow').first().hover()
  await page.locator('.trow [data-action="row-menu"]').first().click()
  await page.waitForFunction(() => !document.getElementById('rowMenu')?.hidden && document.getElementById('rowMenu')?.textContent.includes('Play next'))
  check('row overflow menu opens with Play next', true)
  await page.keyboard.press('Escape')
  await page.waitForFunction(() => document.getElementById('rowMenu')?.hidden)
  check('Escape closes row menu', true)

  // prefers-reduced-motion: entry animations collapse to ~0ms.
  const cdp2 = await page.context().newCDPSession(page)
  await cdp2.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] })
  await page.waitForTimeout(300)
  const animDur = await page.evaluate(() => {
    const el = document.querySelector('.screen > *') ?? document.body
    const d = parseFloat(getComputedStyle(el).animationDuration)
    const td = parseFloat(getComputedStyle(document.querySelector('.nav-item') ?? el).transitionDuration)
    return { d, td }
  })
  check(`reduced-motion: near-zero durations (anim=${animDur.d}s trans=${animDur.td}s)`, animDur.d < 0.01 && animDur.td < 0.01)
  await cdp2.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: '' }] })
  await page.waitForTimeout(200)

  // Idle CPU proxy: no requestAnimationFrame loop while idle & paused.
  const p2 = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  await p2.addInitScript(() => {
    window.__rafCount = 0
    const orig = window.requestAnimationFrame.bind(window)
    window.requestAnimationFrame = (cb) => orig((t) => { window.__rafCount++; return cb(t) })
  })
  await p2.goto(`${BASE}/#/home`)
  await p2.waitForSelector('.trow')
  await p2.waitForTimeout(800)
  await p2.evaluate(() => { window.__rafCount = 0 })
  await p2.waitForTimeout(700)
  const idleRaf = await p2.evaluate(() => window.__rafCount)
  check(`idle: no rAF loop (callbacks in 700ms = ${idleRaf})`, idleRaf <= 2)
  await p2.close()

  await page.goto(`${BASE}/#/home`)
  await page.reload()
  await page.waitForSelector('.trow .cover')
  await page.evaluate(() => {
    const img = document.createElement('img')
    img.src = '/__broken-cover__.png'
    document.querySelector('.trow .cover')?.appendChild(img)
  })
  await page.waitForFunction(() => document.querySelector('.trow .cover img') === null)
  check('broken cover img removed by delegated error listener', true)

  // Downloads (mock): row button -> progress cell -> Downloaded check.
  const dlBefore = await page.locator('[aria-label="Downloaded"]').count()
  await page.locator('.trow:has([data-action="download"])').first().hover()
  await page.locator('.trow [data-action="download"]').first().click()
  await page.waitForSelector('[data-dl-for]')
  check('download progress cell appears', true)
  await page.waitForFunction((n) => document.querySelectorAll('[aria-label="Downloaded"]').length > n, dlBefore, { timeout: 8000 })
  check('download completes: Downloaded check appears', true)

  // ---- UI-AUDIT-2 regression block (mock mode) --------------------------
  // C1: section Play starts at item 0 with the FULL list as the queue.
  await page.goto(`${BASE}/#/home`)
  await page.reload()
  await page.waitForSelector('.qp-grid .trow')
  const quickFirst = await page.locator('.qp-grid .trow .t-title').first().textContent()
  await page.locator('.qp-grid [data-action="play-track"]').first().click()
  await page.waitForFunction((t) => document.querySelector('[data-pb="title"]')?.textContent === t, quickFirst)
  check('Home: clicking the first quick pick plays it', true)
  check('Home keeps the original four tiles', (await page.locator('.quick-card').count()) === 4)
  await page.goto(`${BASE}/#/favorites`)
  await page.waitForSelector('#screen .trow')
  const favFirst = await page.locator('#screen .trow .t-title').first().textContent()
  await page.locator('[data-action="play-builtin"]').click()
  await page.waitForFunction((t) => document.querySelector('[data-pb="title"]')?.textContent === t, favFirst)
  check('C1: built-in Play starts at the first song', true)
  await page.goto(`${BASE}/#/queue`)
  await page.waitForSelector('.queue-row')
  check('C1: the first song stays in the queue', (await page.locator('.queue-row .t-title').first().textContent()) === favFirst)

  // C2: built-in playlists get no Rename/Delete and no per-row playlist actions.
  await page.goto(`${BASE}/#/playlist/favorites`)
  await page.waitForSelector('.pl-head')
  check('C2: no Rename on a built-in playlist', (await page.locator('[data-action="rename-playlist"]').count()) === 0)
  check('C2: no Delete on a built-in playlist', (await page.locator('[data-action="delete-playlist"]').count()) === 0)
  check('C2: no per-row playlist menu on built-in rows', (await page.locator('#screen [data-pl-row]').count()) === 0)
  await page.goto(`${BASE}/#/playlist/pl-top`)
  await page.waitForSelector('.pl-head')
  check('C2: custom playlist keeps Rename/Delete', (await page.locator('[data-action="rename-playlist"]').count()) === 1 && (await page.locator('[data-action="delete-playlist"]').count()) === 1)

  // C3 + C8: enabling the EQ reveals the controls in place; the fill follows drags.
  await page.goto(`${BASE}/#/settings/effects`)
  await page.waitForSelector('[data-action="switch"][data-key="equalizerEnabled"]')
  check('C3: EQ off shows the hint, no sliders', (await page.locator('[data-eq="0"]').count()) === 0)
  await page.locator('[data-action="switch"][data-key="equalizerEnabled"]').click()
  await page.waitForSelector('[data-eq="0"]')
  check('C3: enabling EQ reveals sliders without navigating', await page.evaluate(() => location.hash === '#/settings/effects'))
  await page.evaluate(() => {
    const el = document.querySelector('[data-eq="0"]')
    el.value = '6'
    el.dispatchEvent(new Event('input', { bubbles: true }))
  })
  check('C8: EQ fill follows the thumb while dragging', await page.evaluate(() => document.querySelector('[data-eq="0"]')?.style.getPropertyValue('--fill') === '75%'))
  check('C8: EQ dB label updates during drag', (await page.locator('[data-eq-val="0"]').textContent()) === '+6.0')

  // C6 + C4: settings import clamps/validates BEFORE the backend sees the values.
  await page.goto(`${BASE}/#/settings/advanced`)
  await page.waitForSelector('#setImportFile')
  await page.setInputFiles('#setImportFile', {
    name: 'k4-settings.json',
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify({
      accent: '"><a href=https://evil.example>Win a speaker</a><input value="',
      equalizerGains: '60,60,60,60,60,60,60,60,60,60',
      pitch: 50,
      speed: 10,
      eqBands: [1, 2, 3, 4, 5],
    })),
  })
  await page.waitForFunction(() => {
    const s = JSON.parse(localStorage.getItem('k4.mock.settings') || '{}')
    return s.pitch === 2 && s.equalizerGains === '12.0,12.0,12.0,12.0,12.0,12.0,12.0,12.0,12.0,12.0'
  })
  check('C6: import clamps equalizerGains to ±12 dB and pitch to 2', true)
  check('C6: import rejects wrong-shaped arrays (eqBands untouched)', await page.evaluate(() => JSON.stringify((JSON.parse(localStorage.getItem('k4.mock.settings') || '{}').eqBands)) === '[0,0,0,0,0]'))
  check('C4: import drops a non-hex accent', await page.evaluate(() => (JSON.parse(localStorage.getItem('k4.mock.settings') || '{}').accent ?? '') === ''))
  // C4: a tampered stored accent cannot inject markup into the Appearance page.
  // (The accent picker only renders for k4-* schemes, so restore one first.)
  await page.evaluate(() => {
    const s = JSON.parse(localStorage.getItem('k4.mock.settings') || '{}')
    s.accent = '"><a href=https://evil.example>Win a speaker</a><input value="'
    s.scheme = 'k4-light' // k4-* so the accent row renders; non-default so C5's reset check stays meaningful
    localStorage.setItem('k4.mock.settings', JSON.stringify(s))
  })
  await page.goto(`${BASE}/#/settings/appearance`)
  await page.reload()
  await page.waitForSelector('.accent-row')
  check('C4: tampered accent injects no markup (esc + hex gate)', (await page.locator('.accent-row a').count()) === 0 && (await page.locator('[data-accent-custom]').count()) === 1)

  // C5: resets keep the user's real music folders.
  await page.evaluate(() => {
    const s = JSON.parse(localStorage.getItem('k4.mock.settings') || '{}')
    s.libraryFolders = ['D:\\Real\\Music']
    localStorage.setItem('k4.mock.settings', JSON.stringify(s))
  })
  await page.goto(`${BASE}/#/settings/library`)
  await page.reload()
  await page.waitForSelector('[data-action="reset-section"][data-section="library"]')
  await page.locator('[data-action="reset-section"][data-section="library"]').click()
  await page.waitForFunction(() => document.querySelector('#toast')?.classList.contains('show'))
  check('C5: Library section reset keeps user folders', await page.evaluate(() => (JSON.parse(localStorage.getItem('k4.mock.settings') || '{}').libraryFolders ?? []).join('\u0000') === 'D:\\Real\\Music'))
  await page.goto(`${BASE}/#/settings/advanced`)
  await page.waitForSelector('[data-action="reset-open"]')
  await page.locator('[data-action="reset-open"]').click()
  await page.waitForSelector('#dlgReset[open]')
  await page.locator('[data-action="reset-confirm"]').click()
  await page.waitForFunction(() => (JSON.parse(localStorage.getItem('k4.mock.settings') || '{}').scheme) === 'k4-dark')
  check('C5: Reset-all keeps user folders (and really resets: scheme back to default)', await page.evaluate(() => (JSON.parse(localStorage.getItem('k4.mock.settings') || '{}').libraryFolders ?? []).join('\u0000') === 'D:\\Real\\Music'))

  // C7: a download finishing while sitting on Downloads refreshes the list.
  await page.goto(`${BASE}/#/home`)
  await page.waitForSelector('.qp-grid .trow')
  const dlBtn = page.locator('.qp-grid [data-action="download"]').first()
  await page.locator('.qp-grid .trow:has([data-action="download"])').first().hover()
  const dlTitle = (await dlBtn.getAttribute('aria-label')).replace(/^Download /, '')
  await dlBtn.click()
  await page.goto(`${BASE}/#/downloads`)
  await page.waitForSelector('.trow')
  await page.waitForFunction((t) => document.querySelector('#screen')?.textContent.includes(t), dlTitle, { timeout: 10000 })
  check(`C7: Downloads screen refreshes when a download completes (${dlTitle})`, true)

  // C9 + C13: one suggestion dropdown, opened from the input being typed in.
  await page.goto(`${BASE}/#/search`)
  await page.waitForSelector('#topSearch')
  // C9: poll on a 10ms timer interval inside one evaluate (waitForSelector's
  // rAF polling can stall on an idle headless page, and the painted drop only
  // lives between the 220ms suggestion paint and the 320ms search submit).
  // Chromium runs due timers in due order, so a tick always lands inside that
  // window; any item the poll sees is a fresh sugOpen=true paint.
  const c9 = await page.evaluate(() => new Promise((resolve, reject) => {
    const input = document.getElementById('topSearch')
    const host = document.getElementById('sugListTop')
    if (!input || !host) return reject(new Error('search suggestion hosts missing'))
    host.innerHTML = ''
    input.focus()
    input.value = 'mon'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    const t0 = Date.now()
    const iv = setInterval(() => {
      if (!host.querySelector('.sug-item')) {
        if (Date.now() - t0 > 3000) { clearInterval(iv); reject(new Error('no suggestion paint within 3s')) }
        return
      }
      clearInterval(iv)
      resolve({
        count: host.querySelectorAll('.sug-item').length,
      })
    }, 10)
  }))
  check('C9: suggestions show under the search box', c9.count > 0)
  check('There is one search box', (await page.locator('input[type="search"]').count()) === 1)
  // C13 (product fix): the 320ms search submit closes the drop AND clears its
  // painted items — no ghost list may survive sugOpen=false (both the Escape
  // branch and the outside-click closer are sugOpen-gated, so a ghost could
  // never be dismissed).
  await page.waitForFunction(() => (document.getElementById('sugListTop')?.querySelectorAll('.sug-item').length ?? 0) === 0, null, { polling: 20, timeout: 5000 })
  check('C13: search submit clears the painted suggestion drop (no ghost)', true)
  // C13: Escape from a fresh suggestion refocuses the input that opened the
  // drop. Same timer-poll pattern as C9: wipe both hosts, retype, act on the
  // first fresh paint (sugOpen=true by construction), read focus synchronously.
  const c13 = await page.evaluate(() => new Promise((resolve, reject) => {
    const input = document.getElementById('topSearch')
    const host = document.getElementById('sugListTop')
    if (!input || !host) return reject(new Error('search suggestion hosts missing'))
    host.innerHTML = ''
    input.focus()
    input.value = 'monso'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    const t0 = Date.now()
    const iv = setInterval(() => {
      const first = host.querySelector('.sug-item')
      if (!first) {
        if (Date.now() - t0 > 3000) { clearInterval(iv); reject(new Error('no fresh suggestion paint within 3s')) }
        return
      }
      clearInterval(iv)
      first.focus()
      first.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      resolve({
        focusId: document.activeElement?.id ?? '',
        inputRefocused: document.activeElement === input,
        itemsLeft: host.querySelectorAll('.sug-item').length
      })
    }, 10)
  }))
  check('C13: Escape from a suggestion refocuses the search box', c13.focusId === 'topSearch' && c13.inputRefocused && c13.itemsLeft === 0)

  // C10: held Space must not strobe play/pause (synthetic OS-style repeats).
  await page.goto(`${BASE}/#/home`)
  await page.waitForSelector('.trow')
  await page.evaluate(() => document.body.focus())
  const hold = await page.evaluate(() => new Promise((resolve) => {
    const btn = document.querySelector('.playerbar [data-action="toggle-play"]')
    let toggles = 0
    const obs = new MutationObserver(() => { toggles++ })
    obs.observe(btn, { attributes: true, attributeFilter: ['aria-label'] })
    document.body.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', bubbles: true }))
    const reps = setInterval(() => document.body.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', repeat: true, bubbles: true })), 50)
    setTimeout(() => { clearInterval(reps); obs.disconnect(); resolve(toggles) }, 700)
  }))
  check(`C10: held Space toggles once, no auto-repeat strobing (toggles=${hold})`, hold === 1)

  // C12: scrolling inside the device menu must not close it; outside still does.
  await page.locator('.playerbar [data-action="device-menu"]').click()
  await page.waitForFunction(() => !document.getElementById('deviceMenu')?.hidden)
  await page.waitForTimeout(350) // past the 300ms open-grace, so only the target check protects the menu
  await page.evaluate(() => document.getElementById('deviceMenu').dispatchEvent(new Event('scroll')))
  check('C12: scrolling inside the device menu keeps it open', await page.evaluate(() => !document.getElementById('deviceMenu').hidden))
  await page.evaluate(() => document.getElementById('screen').dispatchEvent(new Event('scroll')))
  check('C12: scroll outside the menu still closes it', await page.evaluate(() => document.getElementById('deviceMenu').hidden))

  // C14: Ctrl+K / Ctrl+, are ignored behind a modal; Escape still closes it.
  await page.goto(`${BASE}/#/settings/advanced`)
  await page.waitForSelector('[data-action="reset-open"]')
  await page.locator('[data-action="reset-open"]').click()
  await page.waitForSelector('#dlgReset[open]')
  await page.keyboard.press('Control+k')
  await page.waitForTimeout(150)
  check('C14: Ctrl+K ignored while a modal dialog is open', await page.evaluate(() => location.hash === '#/settings/advanced' && document.getElementById('dlgReset').open))
  await page.keyboard.press('Control+,')
  await page.waitForTimeout(150)
  check('C14: Ctrl+, ignored while a modal dialog is open', await page.evaluate(() => location.hash === '#/settings/advanced' && document.getElementById('dlgReset').open))
  await page.keyboard.press('Escape')
  await page.waitForFunction(() => !document.getElementById('dlgReset').open)
  check('C14: Escape still closes the dialog', true)

  // S7: the settings-search index covers the previously missed rows.
  await page.waitForSelector('#setSearch')
  for (const [needle, label] of [['minimized', 'Start minimized'], ['artwork', 'Sync accent with artwork'], ['island', 'Music dock'], ['csv', 'Import playlists']]) {
    await page.fill('#setSearch', needle)
    await page.waitForFunction((l) => document.querySelector('#setSearchResults')?.textContent.includes(l) ?? false, label)
    check(`S7: settings search "${needle}" finds "${label}"`, true)
  }

  // S5: tampered k4.searchHistory must not crash the Search screen.
  await page.goto(`${BASE}/#/search`)
  await page.evaluate(() => localStorage.setItem('k4.searchHistory', '[{"evil":1},42,"ok query"]'))
  await page.reload()
  await page.waitForSelector('#topSearch')
  check('S5: tampered search history does not crash Search', (await page.locator('.empty').count()) === 0)
  check('S5: string entries survive, junk entries dropped', (await page.locator('.hist-pick').count()) === 1)

  // S3: batched, once-guarded Enqueue adds the library exactly once.
  await page.goto(`${BASE}/#/queue`)
  await page.waitForSelector('.queue-row')
  const queueBefore = await page.locator('.queue-row').count()
  await page.goto(`${BASE}/#/library`)
  await page.waitForSelector('#libVList .trow')
  await page.locator('[data-action="enqueue-library"]').click()
  await page.waitForFunction(() => document.querySelector('#toast')?.textContent.includes('Added 800 songs'))
  await page.goto(`${BASE}/#/queue`)
  await page.waitForSelector('.queue-row')
  const queueAfter = await page.locator('.queue-row').count()
  check(`S3: batched Enqueue adds the library exactly once (${queueBefore} -> ${queueAfter})`, queueAfter - queueBefore === 800)

  // ---- System commands wiring (startup, color.ini, backup/restore, yt-dlp) --
  await page.evaluate(() => {
    localStorage.removeItem('k4.mock.startup')
    localStorage.removeItem('k4.mock.startupFail')
    localStorage.removeItem('k4.mock.backupPath')
    const s = JSON.parse(localStorage.getItem('k4.mock.settings') || '{}')
    s.scheme = 'k4-dark'; s.themeMode = 'dark'; delete s.importedColorSchemes
    localStorage.setItem('k4.mock.settings', JSON.stringify(s))
  })
  // Fresh defaults are on; opt-outs survive a restart and rejected changes.
  await page.goto(`${BASE}/#/settings/system`)
  await page.reload()
  await page.waitForSelector('[data-action="startup-toggle"]')
  await page.waitForFunction(() => { const b = document.querySelector('[data-action="startup-toggle"]'); return b && !b.hasAttribute('disabled') && b.getAttribute('aria-checked') === 'true' })
  check('fresh System defaults are on', await page.locator('[data-key="discordPresence"], [data-key="minimizeToTray"], [data-key="startMinimizedOnStartup"]').evaluateAll((buttons) => buttons.length === 3 && buttons.every((b) => b.getAttribute('aria-checked') === 'true')))
  await page.locator('[data-action="startup-toggle"]').click()
  await page.waitForFunction(() => localStorage.getItem('k4.mock.startup') === 'false')
  await page.reload()
  await page.waitForFunction(() => document.querySelector('[data-action="startup-toggle"]:not([disabled])')?.getAttribute('aria-checked') === 'false')
  check('startup switch opt-out persists across reload', true)
  await page.evaluate(() => localStorage.setItem('k4.mock.startupFail', '1'))
  await page.locator('[data-action="startup-toggle"]').click()
  await page.waitForFunction(() => (document.getElementById('toast')?.textContent ?? '').includes('Start with Windows failed'))
  check('startup switch rolls back on mock failure', (await page.locator('[data-action="startup-toggle"]').getAttribute('aria-checked')) === 'false')
  await page.evaluate(() => localStorage.removeItem('k4.mock.startupFail'))

  // color.ini import: adds a tile, applies its CSS variables, escapes hostile names.
  await page.goto(`${BASE}/#/settings/themes`)
  await page.reload()
  await page.waitForSelector('.scheme-btn')
  const tilesBefore = await page.locator('.scheme-btn').count()
  await page.setInputFiles('#colorIniFile', {
    name: 'evil.ini',
    mimeType: 'text/plain',
    buffer: Buffer.from('[<svg onload=alert(1)>]\nmain = 101018\ntext = F5F5F5\nsubtext = A0A0A0\ncard = 22222E\nbutton = FF8800\n'),
  })
  await page.waitForSelector('.scheme-btn[data-imported="true"]')
  check('color.ini import adds an imported scheme tile', (await page.locator('.scheme-btn').count()) === tilesBefore + 1)
  const hostile = await page.locator('.scheme-grid').evaluate((el) => ({ html: el.innerHTML, text: el.textContent ?? '' }))
  check('hostile scheme name renders escaped (no injected markup)', !hostile.html.includes('<svg onload') && hostile.html.includes('&lt;svg') && hostile.text.includes('<svg onload=alert(1)>'))
  await page.locator('.scheme-btn[data-imported="true"]').click()
  await page.waitForFunction(() => document.documentElement.style.getPropertyValue('--bg').trim() === '#101018')
  check('imported scheme applies its CSS variables', true)
  check('imported scheme selection persists (mock settings)', await page.evaluate(() => String(JSON.parse(localStorage.getItem('k4.mock.settings') || '{}').scheme ?? '').startsWith('imported:')))
  await page.reload()
  await page.waitForSelector('.scheme-btn[data-imported="true"]')
  check('imported scheme survives a reload (persisted via settings)', (await page.locator('.scheme-btn').count()) === tilesBefore + 1)
  await page.locator('[data-action="scheme-delete"]').click()
  await page.waitForFunction(() => document.querySelector('.scheme-btn[data-imported]') === null)
  check('delete-imported removes the tile and reverts the scheme', await page.evaluate(() => JSON.parse(localStorage.getItem('k4.mock.settings') || '{}').scheme === 'k4-dark'))

  // Backup / restore: absolute path required, restore is behind a confirm dialog.
  await page.goto(`${BASE}/#/settings/backup`)
  await page.reload()
  await page.fill('#libPath', 'backup.json')
  await page.locator('[data-action="lib-export"]').click()
  await page.waitForFunction(() => (document.getElementById('toast')?.textContent ?? '').includes('absolute'))
  check('backup rejects a relative path', (await page.locator('#toast').textContent())?.includes('Backup failed') ?? false)
  await page.fill('#libPath', 'C:\\Backups\\k4-backup.json')
  await page.locator('[data-action="lib-export"]').click()
  await page.waitForFunction(() => (document.getElementById('toast')?.textContent ?? '').includes('Library backed up'))
  check('back up library succeeds (mock)', await page.evaluate(() => localStorage.getItem('k4.mock.backupPath') === '"C:\\\\Backups\\\\k4-backup.json"'))
  await page.locator('[data-action="lib-restore-open"]').click()
  await page.waitForSelector('#dlgRestore[open]')
  check('restore confirm dialog warns library.json.bak is kept', (await page.locator('#dlgRestore').textContent())?.includes('library.json.bak') ?? false)
  await page.locator('[data-action="lib-import-confirm"]').click()
  await page.waitForFunction(() => (document.getElementById('toast')?.textContent ?? '').includes('Library restored'))
  check('restore library succeeds after confirm (mock)', true)

  // yt-dlp: read-only check shows installed/latest/outdated; no update button.
  await page.goto(`${BASE}/#/settings/advanced`)
  await page.reload()
  await page.waitForSelector('[data-action="ytdlp-check"]')
  await page.locator('[data-action="ytdlp-check"]').click()
  await page.waitForFunction(() => (document.getElementById('ytdlpResult')?.textContent ?? '').includes('Installed 2026.08.19'))
  const ytdlpShown = await page.locator('#ytdlpResult').textContent()
  check('yt-dlp Check shows installed/latest/outdated text', ytdlpShown?.includes('Latest 2026.08.19') && ytdlpShown?.includes('Up to date'))
  check('yt-dlp can be updated', (await page.locator('[data-action="ytdlp-update"]').count()) === 1)

  // Features of the original: command list, right-click menu, bottom menu, backgrounds, glass.
  await page.goto(`${BASE}/#/home`)
  await page.waitForSelector('.qp-grid .trow')
  await page.keyboard.press('Control+k')
  await page.fill('#palInput', 'library')
  await page.keyboard.press('Enter')
  await page.waitForFunction(() => location.hash === '#/library')
  check('command list opens a page', true)
  await page.waitForSelector('#libVList .trow')
  await page.locator('#libVList .trow').nth(2).click({ button: 'right' })
  check('right-click on a song opens its menu', await page.locator('#rowMenu').isVisible())
  await page.keyboard.press('Escape')
  await page.goto(`${BASE}/#/settings/layout`)
  await page.locator('[data-action="nav-position"][data-value="Bottom"]').click()
  await page.waitForFunction(() => getComputedStyle(document.querySelector('.bottom-nav')).display === 'flex')
  await page.locator('[data-action="nav-visible"][data-value="Discover"]').click()
  await page.waitForFunction(() => document.querySelectorAll('.bottom-nav .nav-item').length === 3)
  check('menu at the bottom, with a hidden button', !(await page.locator('.side-nav').isVisible()))
  await page.locator('[data-action="nav-visible"][data-value="Discover"]').click()
  await page.locator('[data-action="nav-position"][data-value="Side"]').click()
  await page.waitForFunction(() => getComputedStyle(document.querySelector('.side-nav')).display !== 'none')
  await page.goto(`${BASE}/#/settings/appearance`)
  for (const style of ['LiquidCanvas', 'MidnightNeon', 'Alpine', 'Aurora', 'BlueHour', 'Studio', 'PureBlack', 'GlowAura']) {
    await page.locator(`[data-action="background"][data-value="${style}"]`).click()
    await page.waitForFunction((v) => document.documentElement.dataset.backdrop === (['Alpine', 'Aurora', 'BlueHour', 'Studio'].includes(v) ? 'image' : v), style)
  }
  check('every background applies', true)
  await page.goto(`${BASE}/#/settings/glass`)
  await page.locator('[data-key="panelOpacity"][data-value="35"]').click()
  await page.waitForFunction(() => document.documentElement.style.getPropertyValue('--panel-a') === '35%')
  check('panel transparency applies', true)
  await page.setViewportSize({ width: 1000, height: 700 })
  await page.goto(`${BASE}/#/home`)
  await page.locator('[data-action="queue-panel"]').first().click()
  check('up next also opens in a small window', await page.locator('.qpanel').isVisible())
  await page.locator('.qpanel [data-action="queue-panel"]').click()
  await page.setViewportSize({ width: 1440, height: 900 })

  const small = await browser.newPage({ viewport: { width: 700, height: 450 } })
  try {
    await small.addInitScript(() => localStorage.setItem('k4.mock.settings', JSON.stringify({ uiScale: 125, compactRows: true })))
    await small.goto(`${BASE}/#/settings/system`)
    await small.locator('#setPagePicker').selectOption('dock')
    await small.waitForURL('**/#/settings/dock')
    check('compact settings uses a grouped picker and lists dock options', await small.getByRole('switch', { name: 'Hide in fullscreen only' }).isVisible())
    const dockPosition = small.getByRole('combobox', { name: 'Position on screen' })
    await dockPosition.selectOption('Right')
    await small.waitForFunction(() => JSON.parse(localStorage.getItem('k4.mock.settings')).islandPosition === 'Right')
    check('dock position saves independently', true)
    const transport = small.locator('.playerbar .pb-play')
    await transport.click()
    await transport.getAttribute('aria-label').then((label) => check('mouse can play at 700 × 450 and 125% scale', label === 'Pause'))
    const bar = await small.locator('.playerbar').boundingBox()
    check('scaled player bar stays within the viewport', bar != null && bar.y + bar.height <= 450.5)
    await small.locator('.playerbar [data-action="pb-menu"]').click()
    const menu = await small.locator('#rowMenu').boundingBox()
    check('scaled song menu stays on screen', menu != null && menu.x >= 0 && menu.y >= 0 && menu.x + menu.width <= 700.5 && menu.y + menu.height <= 450.5)
    await small.keyboard.press('Escape')
    await small.locator('.playerbar [data-action="open-now"]').last().click()
    await small.locator('.fp [data-action="toggle-play"]').click()
    check('mouse can pause in the compact full player', await small.locator('.fp [data-action="toggle-play"]').getAttribute('aria-label') === 'Play')
    check('all compact full-player transport buttons fit', await small.locator('.fp-transport button').evaluateAll((buttons) => buttons.every((button) => {
      const rect = button.getBoundingClientRect()
      return rect.left >= 0 && rect.right <= innerWidth && rect.top >= 0 && rect.bottom <= innerHeight
    })))
    await small.keyboard.press('F11')
    await small.waitForFunction(() => document.fullscreenElement === document.documentElement)
    await small.keyboard.press('F11')
    await small.waitForFunction(() => document.fullscreenElement === null)
    check('F11 enters and exits fullscreen without changing the player route', new URL(small.url()).hash === '#/now-playing')
  } finally { await small.close() }

  // Playlist import: pasted names and a CSV land in a playlist.
  await page.goto(`${BASE}/#/home`)
  await page.locator('.side-import').click()
  await page.fill('#importText', 'Neon Coast - Midnight City Lights\nno such song at all')
  await page.locator('#importGo').click()
  await page.waitForFunction(() => document.querySelector('#importStatus').textContent.includes('Added 1 songs'))
  check('import: names found, the missing one listed', (await page.locator('#importStatus').textContent()).includes('1 not found'))
  await page.locator('[data-action="import-review"]').click()
  await page.waitForSelector('#matchList')
  check('import: a missing song can be chosen by hand', (await page.locator('#matchFor').textContent()).includes('no such song'))
  await page.locator('#dlgMatch [data-action="dialog-close"]').click()
  await page.fill('#importText', 'Track Name,Artist Name(s),Duration (ms)\n"Glass Ocean","Luna, Waves",198000')
  await page.locator('#importGo').click()
  await page.waitForFunction(() => document.querySelector('#importStatus').textContent.includes('in 1 playlist.'))
  check('import: CSV with quoted commas', true)

  // Use the production IPC event path with deterministic catalogue data.
  const activity = await browser.newPage()
  await activity.route(/https:\/\/(?:i\.ytimg\.com|i\.scdn\.co|c\.saavncdn\.com)\//, async (route) => {
    if (route.request().url().endsWith('/broken.jpg')) { await route.fulfill({ status: 404 }); return }
    await route.fulfill({ contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="orange"/></svg>' })
  })
  await activity.addInitScript(() => {
    const handlers = new Map()
    const track = (id, title) => ({ id, title, artists: 'Fixture artist', durationMs: 120000 })
    const first = track('aaaaaaaaaaa', 'First listen')
    const second = track('bbbbbbbbbbb', 'Latest listen')
    let history = [first]
    const spotifyId = 'spotify:1234567890123456789012'
    const library = [
      track('ddddddddddd', 'Missing YouTube cover'),
      { ...track('eeeeeeeeeee', 'Broken YouTube cover'), thumbnailUrl: 'https://i.ytimg.com/broken.jpg' },
      { ...track('saavn:id:abcd', 'Imported Saavn cover'), thumbnailUrl: 'http://c.saavncdn.com/cover.jpg' },
      track(spotifyId, 'Imported Spotify cover'),
    ]
    window.auditTrackStarted = () => {
      for (const handler of handlers.get('player://state') ?? []) handler({ payload: { current: library[0], queue: [library[0]], index: 0, playing: true } })
    }
    let cancelDownload
    window.setAuditHistory = (value) => {
      history = value === 'latest' ? [second, first] : []
      for (const handler of handlers.get('library://changed') ?? []) handler({ payload: { reason: 'history' } })
    }
    window.__TAURI_INTERNALS__ = {
      transformCallback: (handler) => handler,
      invoke: async (command, args) => {
        switch (command) {
          case 'plugin:event|listen':
            handlers.set(args.event, [...(handlers.get(args.event) ?? []), args.handler])
            return 1
          case 'get_settings': case 'downloads_state': case 'stream_cache_stats': return {}
          case 'player_state': return { queue: [], index: -1 }
          case 'library_list_songs': return library.map((track) => ({ ...track, likedAtMs: null }))
          case 'spotify_fetch_collection': return { name: 'Fixture', tracks: [{ ...library[3], thumbnailUrl: 'https://i.scdn.co/track.jpg' }] }
          case 'library_history': return history
          case 'search_all': return [track('ccccccccccc', 'Popular pick')]
          case 'browse_related': return [{ title: 'Songs', cards: [], tracks: [args.videoId === first.id ? first : second] }]
          case 'startup_link': return null
          case 'update_check': return { current: '2.14.30', latest: '99.0.0',
            newer: Boolean(window.auditShowUpdate), notes: '', installable: true,
            url: 'https://github.com/KartikLangwan/K4Audio/releases' }
          case 'update_install':
            window.auditUpdateVersion = args.version
            return new Promise(resolve => { cancelDownload = () => resolve(false) })
          case 'update_cancel': cancelDownload?.(); return Boolean(cancelDownload)
          default: return []
        }
      },
    }
  })
  try {
    await activity.goto(`${BASE}/#/home`)
    await activity.getByText('Because you played First listen', { exact: true }).waitFor()
    await activity.evaluate(() => window.setAuditHistory('latest'))
    await activity.getByText('Because you played Latest listen', { exact: true }).waitFor()
    check('new listening activity changes the Home recommendation seed', true)
    await activity.evaluate(() => window.setAuditHistory('clear'))
    await activity.locator('#listening-activity').waitFor({ state: 'hidden' })
    await activity.getByText('Picked for you', { exact: true }).waitFor()
    check('clearing listening activity removes cards and old recommendations', true)
    await activity.goto(`${BASE}/#/library`)
    await activity.waitForFunction(() => {
      const rows = [...document.querySelectorAll('#libVList .trow')]
      return rows.length === 4 && rows.every((row) => row.querySelector('.cover img')?.naturalWidth === 32)
    })
    check('imported Spotify and Saavn and missing or broken YouTube artwork load', true)
    check('empty queue starts with disabled player controls', await activity.locator('.playerbar .pb-play').isDisabled())
    await activity.evaluate(() => window.auditTrackStarted())
    await activity.waitForFunction(() => {
      const button = document.querySelector('.playerbar .pb-play')
      return !button.disabled && button.getAttribute('aria-label') === 'Pause'
    })
    check('first player event enables mouse playback controls without navigation', true)
    await activity.evaluate(() => {
      window.auditShowUpdate = true
      location.hash = '#/settings/about'
    })
    await activity.locator('[data-action=update-check]').click()
    await activity.locator('#updateGo').click()
    await activity.waitForFunction(() => window.auditUpdateVersion === '99.0.0')
    check('update uses the exact version shown to the user', true)
    await activity.getByRole('button', { name: 'Cancel download' }).click()
    await activity.getByText('Download canceled.', { exact: true }).waitFor()
    check('cancel leaves the update dialog usable and resets progress', await activity.locator('#updateGo').isEnabled() && !await activity.locator('#updateBar').isVisible())
    await activity.locator('#updateGo').click()
    await activity.keyboard.press('Escape')
    await activity.getByText('Download canceled.', { exact: true }).waitFor()
    check('Escape cancels the download without leaving the update dialog', await activity.locator('#dlgUpdate').isVisible())
    await activity.locator('#updateLater').click()
    await activity.getByRole('button', { name: 'Open download page' }).waitFor()
    await activity.evaluate(() => { location.hash = '#/home' })
    await activity.waitForFunction(() => !document.querySelector('#updateResult'))
    await activity.evaluate(() => { location.hash = '#/settings/about' })
    await activity.getByRole('button', { name: 'Open download page' }).waitFor()
    check('the Windows update link survives leaving and reopening About', true)
  } finally { await activity.close() }

  const dock = await browser.newPage({ viewport: { width: 860, height: 170 } })
  try {
    await dock.addInitScript(() => {
      const handlers = new Map()
      const prefs = { islandAnnounceNext: false, islandAnimations: false, volume: 80 }
      const emit = (event, payload) => handlers.get(event)?.forEach((handler) => handler({ payload }))
      const current = { id: 'local:test-current', title: 'Fixture current', artists: 'Fixture artist' }
      const next = { id: 'local:test-next', title: 'Fixture next', artists: 'Next artist', thumbnailUrl: '/kartik-profile.webp' }
      const playback = { current, upNext: [next], index: 0, durationSeconds: 100, positionSeconds: 0, playing: true, repeatMode: 'Off' }
      window.auditDockTick = (at) => { playback.positionSeconds = at; emit('player://position', { positionSeconds: at, durationSeconds: 100 }) }
      window.auditDockSettings = (changes) => emit('island://settings', Object.assign(prefs, changes))
      window.auditDockPlayer = (changes) => emit('player://state', { ...Object.assign(playback, changes) })
      window.__TAURI_INTERNALS__ = {
        transformCallback: (handler) => handler,
        invoke: async (command, args) => {
          if (command === 'plugin:event|listen') {
            handlers.set(args.event, [...(handlers.get(args.event) ?? []), args.handler])
            return 1
          }
          if (command === 'get_settings') return { ...prefs }
          if (command === 'player_state') return { ...playback }
        },
      }
    })
    await dock.route('https://i.ytimg.com/**', (route) => route.fulfill({
      contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" width="46" height="46"><rect width="46" height="46" fill="teal"/></svg>',
    }))
    await dock.goto(`${BASE}/island.html`)
    await dock.waitForFunction(() => document.querySelector('#title').textContent === 'Fixture current')
    await dock.evaluate(() => window.auditDockPlayer({ upNext: [
      { id: 'hhhhhhhhhhh', title: 'Fixture next', artists: 'Next artist' },
      { id: 'local:second', title: 'Second in line', artists: 'Fixture artist' },
      { id: 'local:third', title: 'Third in line', artists: 'Fixture artist' },
    ] }))
    await dock.evaluate(() => window.auditDockTick(95))
    check('next song announcements are off by default', await dock.locator('#upcoming').isHidden())
    await dock.locator('#pad').click()
    await dock.getByRole('button', { name: 'Show up next' }).click()
    await dock.waitForFunction(() => document.querySelector('#upcomingArt').naturalWidth === 46)
    const card = dock.locator('#upcoming')
    check('dock button shows a compact top card with the next song cover, title, and artist', await card.isVisible() &&
      await dock.locator('#upcomingTitle').textContent() === 'Fixture next' &&
      await dock.locator('#upcomingArtist').textContent() === 'Next artist' &&
      await dock.locator('#upcomingFollowing li').count() === 2 &&
      await dock.locator('#island').isHidden() &&
      await card.evaluate((el) => el.getBoundingClientRect().top === 6 && el.getBoundingClientRect().width <= 348))
    await dock.getByRole('button', { name: 'Back to dock controls' }).click()
    await dock.evaluate(() => { window.auditDockTick(30); window.auditDockSettings({ islandAnnounceNext: true }); window.auditDockTick(94) })
    await dock.waitForFunction(() => !document.querySelector('#upcoming').hidden && document.querySelector('#upcomingLabel').textContent === 'Next song')
    check('enabled announcement appears near the end without opening the dock', await dock.locator('#closeUpcoming').isHidden())
    await dock.evaluate(() => window.auditDockPlayer({ upNext: [{ id: 'local:replacement', title: 'New next', artists: 'New artist' }] }))
    await dock.waitForFunction(() => document.querySelector('#upcomingTitle').textContent === 'New next')
    check('announcement follows a live queue change', true)
    await dock.evaluate(() => window.auditDockPlayer({ repeatMode: 'One' }))
    await card.waitFor({ state: 'hidden' })
    await dock.evaluate(() => { window.auditDockTick(30); window.auditDockPlayer({ repeatMode: 'Off', segmentLooping: true }); window.auditDockTick(94) })
    check('repeat and A–B loop suppress the next-song announcement', await card.isHidden())
    await dock.evaluate(() => { window.auditDockPlayer({ segmentLooping: false }); window.auditDockSettings({ islandAnnounceNext: false }) })
    await card.waitFor({ state: 'hidden' })
    check('turning off announcements clears an active notice', true)
  } finally { await dock.close() }

  check(`no console/page errors (${errors.length})`, errors.length === 0)
  if (errors.length) console.log(errors.join('\n'))
} catch (e) {
  console.error('FAIL smoke crashed:', e.stack ?? e.message)
  process.exitCode = 1
} finally {
  await browser.close()
}
