/** Provider images are kept in step with the WebView's image CSP. Older imports used HTTP or // URLs. */
export function artworkUrl(value: string | null | undefined, fileUrl: (path: string) => string): string | undefined {
  const src = value?.trim()
  if (!src) return undefined
  const spotifyImage = /^spotify:image:([0-9a-f]{40})$/i.exec(src)?.[1]
  if (spotifyImage) return `https://i.scdn.co/image/${spotifyImage}`
  if (/^data:image\/(?:png|jpe?g|webp|gif|avif);base64,/i.test(src)) return src
  if (/^(?:https?:)?\/\//i.test(src)) {
    try {
      const url = new URL(src, 'https://i.ytimg.com')
      if (url.username || url.password || url.port) return undefined
      const allowed = ['ytimg.com', 'ggpht.com', 'googleusercontent.com', 'scdn.co', 'spotifycdn.com', 'saavncdn.com', 'sndcdn.com']
      if (!allowed.some((host) => url.hostname === host || url.hostname.endsWith(`.${host}`))) return undefined
      url.protocol = 'https:'
      return url.href
    } catch { return undefined }
  }
  let path = src
  if (/^file:/i.test(src)) {
    const local = src.replace(/^file:\/*/i, '')
    try { path = decodeURIComponent(local) } catch { path = local }
  }
  if (/^[A-Za-z]:[\\/]/.test(path)) return fileUrl(path.replace(/\//g, '\\'))
  return undefined
}

/** The same provider picture at about [px] pixels: a 44 px row needs no 544 px image (each one
 * decoded is ~1.2 MB in the WebView, a 120 px copy ~60 KB). Unknown URLs are left alone. */
export function sizedArtwork(src: string, px: number): string {
  if (/^https:\/\/[^/]*(googleusercontent\.com|ggpht\.com)\//.test(src)) {
    return src.replace(/=w\d+-h\d+(?=-[\w-]*$|$)/, `=w${px}-h${px}`).replace(/=s\d+(?=-[\w-]*$|$)/, `=s${px}`)
  }
  if (/^https:\/\/[^/]*saavncdn\.com\//.test(src)) return src.replace(/-(?:50x50|150x150|500x500)\.(jpg|png|webp)$/, `-${px <= 150 ? '150x150' : '500x500'}.$1`)
  if (px <= 400) return src.replace(/^(https:\/\/i\d?\.ytimg\.com\/vi\/[\w-]{11})\/(?:maxresdefault|sddefault|hqdefault)\.jpg$/, '$1/mqdefault.jpg')
  return src
}

export function youtubeCover(id = ''): string | undefined {
  return /^[\w-]{11}$/.test(id) ? `https://i.ytimg.com/vi/${id}/mqdefault.jpg` : undefined
}

export const spotifyCoverId = (id = '') => /^spotify:([a-z0-9]{22})$/i.exec(id)?.[1]

/** The main colour of a cover, from a 16x16 copy; null when it is grey or cannot be read. */
export function coverColor(url: string): Promise<string | null> {
  return new Promise((done) => {
    const img = new Image()
    img.crossOrigin = 'anonymous'
    img.onload = () => {
      try {
        const c = document.createElement('canvas'); c.width = c.height = 16
        const ctx = c.getContext('2d')!
        ctx.drawImage(img, 0, 0, 16, 16)
        const d = ctx.getImageData(0, 0, 16, 16).data
        let r = 0, g = 0, b = 0, n = 0
        for (let i = 0; i < d.length; i += 4) {
          const mx = Math.max(d[i], d[i + 1], d[i + 2]), mn = Math.min(d[i], d[i + 1], d[i + 2])
          if (mx - mn < 24) continue // skip greys: want the colourful pixels
          r += d[i]; g += d[i + 1]; b += d[i + 2]; n++
        }
        done(n ? `#${[r / n, g / n, b / n].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}` : null)
      } catch { done(null) /* no CORS on this picture */ }
    }
    img.onerror = () => done(null)
    img.src = url
  })
}
