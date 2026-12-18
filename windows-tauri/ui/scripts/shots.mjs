// Screenshots (Playwright-core driving installed Edge/Chrome).
//   npm run build && npm run preview   (serves :1420)
//   node scripts/shots.mjs
import { chromium } from 'playwright-core'
import { existsSync, statSync } from 'node:fs'

const EXE = ['C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe'].find((p) => existsSync(p))
if (!EXE) { console.error('FAIL no Edge/Chrome found'); process.exit(1) }
const BASE = `http://localhost:${process.env.K4_PORT ?? 1420}`

const browser = await chromium.launch({ executablePath: EXE, headless: true })
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  page.on('pageerror', (e) => console.log('pageerror:', String(e)))
  const shot = async (hash, sel, path) => {
    await page.goto(`${BASE}/${hash}`)
    await page.waitForSelector(sel)
    await page.waitForTimeout(500)
    await page.screenshot({ path })
    console.log(path, statSync(path).size)
  }

  // ---- dark (default mock settings) ----
  await shot('#/home', '.trow', 'shots/home.png')
  await shot('#/discover', '.genre-grid', 'shots/discover.png')
  await page.locator('.trow').first().hover()
  await page.locator('.trow [data-action="row-menu"]').first().click()
  await page.waitForFunction(() => !document.getElementById('rowMenu')?.hidden)
  await page.waitForTimeout(400)
  await page.screenshot({ path: 'shots/row-menu.png' })
  console.log('shots/row-menu.png', statSync('shots/row-menu.png').size)
  await page.keyboard.press('Escape')
  await shot('#/search', '#screenSearch', 'shots/search.png')
  await page.fill('#screenSearch', 'monsoon')
  await page.waitForFunction(() => document.querySelector('.row-play[aria-label^="Play Monsoon Raga"]') !== null)
  await page.waitForTimeout(500)
  await page.screenshot({ path: 'shots/search-results.png' })
  console.log('shots/search-results.png', statSync('shots/search-results.png').size)
  await page.fill('#screenSearch', 'https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC')
  await page.waitForFunction(() => document.body.textContent.includes('song found'))
  await page.waitForTimeout(500)
  await page.screenshot({ path: 'shots/search-link.png' })
  console.log('shots/search-link.png', statSync('shots/search-link.png').size)
  await shot('#/library', '#libVList .trow', 'shots/library.png')
  await shot('#/playlists', '.media-card', 'shots/playlists.png')
  await shot('#/playlist/favorites', '.pl-head', 'shots/playlist-favorites.png')
  await shot('#/playlist/pl-top', '.pl-head', 'shots/playlist.png')
  await shot('#/queue', '.queue-row', 'shots/queue.png')
  await page.locator('.playerbar [data-action="open-now"]').first().click()
  await page.waitForSelector('.np-title')
  await page.waitForTimeout(500)
  await page.screenshot({ path: 'shots/now-playing.png' })
  console.log('shots/now-playing.png', statSync('shots/now-playing.png').size)

  await shot('#/settings/appearance', '.scheme-btn', 'shots/settings-appearance.png')
  await shot('#/settings/appearance', '.scheme-btn', 'shots/settings.png')
  await shot('#/settings/system', '[data-set-page="system"]', 'shots/settings-system.png')
  await shot('#/settings/player', '[data-set-page="player"]', 'shots/settings-player.png')
  await shot('#/settings/effects', '[data-set-page="effects"]', 'shots/settings-effects.png')
  await shot('#/settings/layout', '[data-set-page="layout"]', 'shots/settings-layout.png')
  await shot('#/settings/library', '[data-set-page="library"]', 'shots/settings-library.png')
  await shot('#/settings/transfer', '[data-set-page="transfer"]', 'shots/settings-transfer.png')
  await shot('#/settings/advanced', '[data-set-page="advanced"]', 'shots/settings-advanced.png')
  await shot('#/settings/about', '[data-set-page="about"]', 'shots/settings-about.png')
  await page.goto(`${BASE}/#/settings/appearance`)
  await page.waitForSelector('#setSearch')
  await page.fill('#setSearch', 'eq')
  await page.waitForSelector('#setSearchResults [data-action="set-jump"]')
  await page.waitForTimeout(400)
  await page.screenshot({ path: 'shots/settings-search.png' })
  console.log('shots/settings-search.png', statSync('shots/settings-search.png').size)

  // ---- light + reduced motion (settles entry animations instantly) ----
  await page.evaluate(() => localStorage.setItem('k4.mock.settings', JSON.stringify({ scheme: 'k4-light', themeMode: 'light', reduceMotion: true })))
  await page.goto(`${BASE}/#/home`)
  await page.reload()
  await shot('#/home', '.trow', 'shots/light-home.png')
  await shot('#/library', '#libVList .trow', 'shots/light-library.png')
  await page.locator('.playerbar [data-action="open-now"]').first().click()
  await page.waitForSelector('.np-title')
  await page.waitForTimeout(500)
  await page.screenshot({ path: 'shots/light-now-playing.png' })
  console.log('shots/light-now-playing.png', statSync('shots/light-now-playing.png').size)
  await shot('#/queue', '.queue-row', 'shots/light-queue.png')
  await shot('#/settings/appearance', '.scheme-btn', 'shots/light-settings.png')
  await shot('#/settings/library', '[data-set-page="library"]', 'shots/light-settings-library.png')
} finally {
  await browser.close()
}
