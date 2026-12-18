// Read-only audits (no deps): backend contract + WCAG contrast.
//   node scripts/audit.mjs
// Compares every invoke()/event name used in src/api.ts against
// windows-tauri/API.md and src-tauri/src/commands.rs (Tauri v2: Rust
// snake_case params arrive as camelCase JS keys), and every colour
// scheme in src/style.css against WCAG AA (4.5:1 for text pairings).
import { readFileSync } from 'node:fs'

const api = readFileSync(new URL('../src/api.ts', import.meta.url), 'utf8')
const css = readFileSync(new URL('../src/style.css', import.meta.url), 'utf8')
const cmdsRs = readFileSync(new URL('../../src-tauri/src/commands.rs', import.meta.url), 'utf8')
const apiMd = readFileSync(new URL('../../API.md', import.meta.url), 'utf8')

let fail = 0
const say = (ok, msg) => { console.log(`${ok ? 'PASS' : 'FAIL'}  ${msg}`); if (!ok) fail++ }

// ---- 1. command names: api.ts vs commands.rs vs API.md -------------------
const used = new Set()
for (const m of api.matchAll(/(?:invoke|call)(?:<[^>]*>)?\(\s*'([a-z_]+)'/g)) used.add(m[1])
for (const m of api.matchAll(/invoke<[^>]*>\(\s*'([a-z_]+)'/g)) used.add(m[1])
const rustCmds = new Set([...cmdsRs.matchAll(/#\[tauri::command\]\s*\n(?:#\[.*\]\s*\n)*pub async fn (\w+)/g)].map((m) => m[1]))
const mdCmds = new Set([...rustCmds].filter((c) => apiMd.includes('`' + c + '`')))
console.log(`commands: rs=${rustCmds.size} api.md-table=${mdCmds.size} ui-used=${used.size}`)
say([...used].every((c) => rustCmds.has(c)), `every ui invoke name exists in commands.rs (${[...used].filter((c) => !rustCmds.has(c)).join(',') || 'none missing'})`)
say([...used].every((c) => mdCmds.has(c) || apiMd.includes('`' + c + '`')), 'every ui invoke name documented in API.md')
say(rustCmds.size === mdCmds.size, `API.md table == commands.rs (${rustCmds.size} vs ${mdCmds.size})`)
const SYSTEM_CMDS = ['startup_get', 'startup_set', 'scheme_import', 'library_export', 'library_import', 'ytdlp_version']
say(SYSTEM_CMDS.every((c) => used.has(c) && rustCmds.has(c) && apiMd.includes('`' + c + '`')),
  `all 6 system commands wired in UI + commands.rs + API.md (${SYSTEM_CMDS.filter((c) => !used.has(c)).join(',') || 'all used'})`)

// arg keys: for each used command, JS keys must equal camelCased Rust params (minus `state`)
const camel = (s) => s.replace(/_([a-z])/g, (_, c) => c.toUpperCase())
const rustParams = {}
for (const m of cmdsRs.matchAll(/#\[tauri::command\]\s*\n(?:#\[.*\]\s*\n)*pub async fn (\w+)\(([^)]*)\)/g)) {
  const params = m[2].split(',').map((p) => p.trim().split(':')[0].trim()).filter((p) => p && p !== 'state')
  rustParams[m[1]] = params.map(camel)
}
// JS arg keys per call site: crude but effective for this file (keys before ':' or shorthand)
const badArgs = []
for (const m of api.matchAll(/(?:invoke|call)(?:<[\s\S]*?>)?\(\s*'([a-z_]+)'\s*(?:,\s*\{([\s\S]*?)\})?(?=[,)])/g)) {
  const [, cmd, body] = m
  if (!body || !rustParams[cmd]) continue
  const keys = [...body.matchAll(/(?:^|,)\s*([A-Za-z_][\w]*)\s*(?=[:,}])|\b([A-Za-z_][\w]*):/g)].map((x) => x[1] || x[2]).filter(Boolean)
  // shorthand {query, limit} and key:value both captured above; filter nested-object keys roughly
  for (const k of keys) if (!rustParams[cmd].includes(k) && k !== 'kind' && k !== 'id') badArgs.push(`${cmd}:{${k}} (rust:${rustParams[cmd].join('|') || 'none'})`)
}
say(badArgs.length === 0, `invoke arg keys are camelCase rust params ${badArgs.length ? badArgs.join(' ') : '(all ok)'}`)

// ---- 2. events -------------------------------------------------------------
const usedEvents = new Set([...api.matchAll(/listenEvent(?:<[^>]*>)?\(\s*'([^']+)'/g)].map((m) => m[1]))
const mdEvents = new Set([...apiMd.matchAll(/\| `([a-z:\/-]+)` \|/g)].map((m) => m[1]))
console.log(`events ui=${[...usedEvents].join(', ')}`)
say([...usedEvents].every((e) => mdEvents.has(e)), 'every listened event is in API.md events table')

// ---- 3. contrast ------------------------------------------------------------
const lum = (hex) => {
  const n = parseInt(hex.slice(1), 16)
  const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4 }
  return 0.2126 * f((n >> 16) & 255) + 0.7152 * f((n >> 8) & 255) + 0.0722 * f(n & 255)
}
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05) }
const schemes = {}
for (const m of css.matchAll(/html\[data-scheme="([\w-]+)"\]\s*\{([^}]*)\}/g)) {
  const v = {}
  for (const vm of m[2].matchAll(/(--[\w-]+):\s*(#[0-9a-fA-F]{6})/g)) v[vm[1]] = vm[2]
  schemes[m[1]] = v
}
console.log(`schemes=${Object.keys(schemes).length}`)
for (const [name, v] of Object.entries(schemes)) {
  const pairs = [
    ['--text', '--bg'], ['--text', '--panel'], ['--text', '--panel2'],
    ['--sub', '--bg'], ['--sub', '--panel'], ['--sub', '--panel2'],
    ['--accent', '--bg'], ['--accent', '--panel'], ['--accent', '--panel2'],
    ['--accent-ink', '--accent'], ['--danger', '--bg'], ['--danger', '--panel'], ['--danger', '--panel2'],
  ]
  const bad = pairs.filter(([a, b]) => ratio(v[a], v[b]) < 4.5).map(([a, b]) => `${a} on ${b}=${ratio(v[a], v[b]).toFixed(2)}`)
  say(bad.length === 0, `${name}${bad.length ? ' — ' + bad.join(', ') : ' AA ok'}`)
}
// Info only: preset/custom accents use the better of white/#17171c ink; mid-luminance
// accents cannot reach 4.5 with either ink (user-chosen colours, not scheme tokens).
const mainTs = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8')
const accents = mainTs.match(/const ACCENTS = \[([^\]]*)\]/)?.[1].match(/#[0-9a-fA-F]{6}/g) ?? []
for (const a of accents) {
  const best = Math.max(ratio(a, '#ffffff'), ratio(a, '#17171c'))
  console.log(`INFO  preset accent ${a}: best-ink contrast ${best.toFixed(2)}${best < 4.5 ? ' (<4.5, user-chosen accent)' : ''}`)
}
// ---- artwork sizing: rows must not load 544 px pictures ------------------
const { sizedArtwork } = await import('../src/cover.ts')
say(sizedArtwork('https://lh3.googleusercontent.com/a=w544-h544-l90-rj', 120) === 'https://lh3.googleusercontent.com/a=w120-h120-l90-rj', 'artwork: Google picture resized')
say(sizedArtwork('https://yt3.ggpht.com/b=s800-c-k', 120) === 'https://yt3.ggpht.com/b=s120-c-k', 'artwork: ggpht =s size resized')
say(sizedArtwork('https://c.saavncdn.com/519/x-500x500.jpg', 120) === 'https://c.saavncdn.com/519/x-150x150.jpg', 'artwork: JioSaavn small copy')
say(sizedArtwork('https://i.ytimg.com/vi/abcdefghijk/maxresdefault.jpg', 120) === 'https://i.ytimg.com/vi/abcdefghijk/mqdefault.jpg', 'artwork: YouTube thumbnail medium copy')
say(sizedArtwork('https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg', 544) === 'https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg', 'artwork: large covers kept')
say(sizedArtwork('http://asset.localhost/C%3A/x.png', 120) === 'http://asset.localhost/C%3A/x.png', 'artwork: local files untouched')
const { romanize, hasDevanagari } = await import('../src/romanize.ts')
say(romanize('तुम ही हो') === 'tum hi ho', 'lyrics: Hindi line in Roman letters')
say(romanize('ज़िंदगी') === 'zindagi' && romanize('समझना') === 'samajhna', 'lyrics: silent and spoken a')
say(hasDevanagari('दिल') && !hasDevanagari('Tum hi ho'), 'lyrics: Hindi script detected')
console.log(fail ? `\n${fail} FAIL` : '\nALL PASS')
process.exitCode = fail ? 1 : 0
