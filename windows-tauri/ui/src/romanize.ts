/** Hindi (Devanagari) lyrics in the Roman letters people type ("तुम ही हो" → "tum hi ho"). Runs
 * on the device, no network. ponytail: rule-based schwa deletion (word end + before a written
 * vowel); a dictionary would fix rare words if they ever matter. */
const CONS: Record<string, string> = {
  क: 'k', ख: 'kh', ग: 'g', घ: 'gh', ङ: 'n', च: 'ch', छ: 'chh', ज: 'j', झ: 'jh', ञ: 'n',
  ट: 't', ठ: 'th', ड: 'd', ढ: 'dh', ण: 'n', त: 't', थ: 'th', द: 'd', ध: 'dh', न: 'n',
  प: 'p', फ: 'ph', ब: 'b', भ: 'bh', म: 'm', य: 'y', र: 'r', ल: 'l', व: 'v', श: 'sh',
  ष: 'sh', स: 's', ह: 'h', क़: 'q', ख़: 'kh', ग़: 'gh', ज़: 'z', ड़: 'r', ढ़: 'rh', फ़: 'f', य़: 'y',
}
const VOWEL: Record<string, string> = { अ: 'a', आ: 'aa', इ: 'i', ई: 'ee', उ: 'u', ऊ: 'oo', ए: 'e', ऐ: 'ai', ओ: 'o', औ: 'au', ऋ: 'ri', ऑ: 'o' }
const MATRA: Record<string, string> = { 'ा': 'aa', 'ि': 'i', 'ी': 'ee', 'ु': 'u', 'ू': 'oo', 'े': 'e', 'ै': 'ai', 'ो': 'o', 'ौ': 'au', 'ृ': 'ri', 'ॉ': 'o' }
const NUKTA = '़', VIRAMA = '्'

type Syl = { c: string; v: string; inherent: boolean; tail: string }

function word(w: string): string {
  const chars = [...w.normalize('NFC')]
  const syls: Syl[] = []
  for (let i = 0; i < chars.length; i++) {
    let ch = chars[i]
    if (chars[i + 1] === NUKTA) { ch += NUKTA; i++ }
    const last = syls[syls.length - 1]
    if (CONS[ch] !== undefined) {
      const next = chars[i + 1]
      if (next === VIRAMA) { syls.push({ c: CONS[ch], v: '', inherent: false, tail: '' }); i++ }
      else if (next && MATRA[next] !== undefined) { syls.push({ c: CONS[ch], v: MATRA[next], inherent: false, tail: '' }); i++ }
      else syls.push({ c: CONS[ch], v: 'a', inherent: true, tail: '' })
    } else if (VOWEL[ch] !== undefined) syls.push({ c: '', v: VOWEL[ch], inherent: false, tail: '' })
    else if (ch === 'ं' || ch === 'ँ') { if (last) last.tail += 'n'; else syls.push({ c: '', v: '', inherent: false, tail: 'n' }) }
    else if (ch === 'ः') { if (last) last.tail += 'h' }
    else if (ch === '।' || ch === '॥') syls.push({ c: '', v: '.', inherent: false, tail: '' })
    else if (ch >= '०' && ch <= '९') syls.push({ c: '', v: String(ch.charCodeAt(0) - 0x966), inherent: false, tail: '' })
    else syls.push({ c: '', v: ch, inherent: false, tail: '' })
  }
  const sounding = syls.filter((s) => s.v)
  // The final inherent "a" is silent (कल → kal), and so is one before a written vowel (समझना → samajhna).
  if (sounding.length > 1) {
    const end = sounding[sounding.length - 1]
    if (end.inherent && !end.tail) end.v = ''
    for (let i = 1; i < sounding.length - 1; i++) {
      const s = sounding[i]
      if (s.inherent && !s.tail && !sounding[i + 1].inherent && sounding[i + 1].c && sounding[i - 1].v && !sounding[i - 1].tail) s.v = ''
    }
  }
  return syls.map((s) => s.c + s.v + s.tail).join('')
}

export const hasDevanagari = (text: string) => /[\u0900-\u097F]/.test(text)

export function romanize(text: string): string {
  return text.replace(/[\u0900-\u097F]+/g, (w) => word(w).replace(/aa\b/g, 'a').replace(/ee\b/g, 'i').replace(/oo\b/g, 'u'))
}
