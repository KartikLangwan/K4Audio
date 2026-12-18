// Makes src/icons.ts from the original app's icon files, so both apps draw the same icons.
// Run: node scripts/icons.mjs
import fs from 'node:fs'
const APP = '../../app/src/main/res/drawable/', PC = '../../windows/src/main/desktopRes/drawable/'
const names = {
  home: 'home', discover: 'globe', search: 'search', library: 'library', heart: 'heart', heartO: 'heart_outline', history: 'history',
  download: 'download', playlist: 'playlist', gear: 'settings', chevL: 'chevron_back', chevR: 'chevron_forward', lyrics: 'text', list: 'list',
  vol: 'volume_up', playT: 'play', pause: 'pause', prev: 'play_skip_back', next: 'play_skip_forward', shuffle: 'shuffle', repeat: 'repeat',
  repeatAll: 'repeat_on', repeat1: 'repeat_one', expand: 'expand', dots: 'ellipsis_horizontal', music: 'musical_notes', device: 'speaker_output',
}
const out = Object.entries(names).map(([key, file]) => {
  const xml = fs.readFileSync(fs.existsSync(APP + file + '.xml') ? APP + file + '.xml' : PC + file + '.xml', 'utf8')
  const size = /viewportWidth="(\d+)"/.exec(xml)[1]
  const paths = [...xml.matchAll(/<path([\s\S]*?)\/>/g)].map(([, a]) => {
    const at = (n) => new RegExp(`android:${n}="([^"]*)"`).exec(a)?.[1]
    const fill = at('fillColor'), stroke = at('strokeColor')
    return `<path d="${at('pathData').replace(/\s+/g, ' ')}" fill="${fill && !/^#00/.test(fill) ? 'currentColor' : 'none'}"`
      + (at('fillType') ? ' fill-rule="evenodd"' : '') + (stroke ? ` stroke="currentColor" stroke-width="${at('strokeWidth')}"` : ' stroke="none"') + '/>'
  })
  return `  ${key}: ['${size}', '${paths.join('')}'],`
})
fs.writeFileSync('src/icons.ts', `/* Made by scripts/icons.mjs from the original app's icons. Do not edit by hand. */\nexport const ICONS: Record<string, [size: string, paths: string]> = {\n${out.join('\n')}\n}\nexport const svgIcon = (name: string, px: number) => {\n  const [size, paths] = ICONS[name]\n  return \`<svg width="\${px}" height="\${px}" viewBox="0 0 \${size} \${size}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">\${paths}</svg>\`\n}\n`)
