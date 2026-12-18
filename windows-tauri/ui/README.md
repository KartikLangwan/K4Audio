# K4 Audio — Tauri UI (frontend)

Vanilla TypeScript + Vite. No framework, one runtime dependency
(`@tauri-apps/api`). All backend access goes through `src/api.ts`, which
implements the contract in `../API.md` (v1) and falls back to a built-in mock
backend in a plain browser, so the UI runs standalone with `npm run dev`.

## Run

```bash
npm install
npm run dev        # http://localhost:1420 (mock backend in browser)
npm run build      # tsc --noEmit + vite build -> dist/
npm run preview    # serve dist/ on :1420
```

In the Tauri app, the backend agent's `tauri.conf.json` should point
`frontendDist` at `../ui/dist` and `devUrl` at `http://localhost:1420`.

## Layout

- `src/api.ts` — the only backend boundary. Tauri commands/events per API.md
  (`player_*`, `search_all`, `spotify_*`, `open_link`, `library_*`,
  `playlists_*`, `downloads_state`, `get_settings`/`update_settings`,
  `player://state|position`, `library://changed`, `open-link`), with the
  mock fallback. Backend `Track` shapes are normalized to the UI `Track`
  here; UI-owned settings keys (appearance, EQ…) round-trip through
  `update_settings` as preserved unknown keys.
- `src/main.ts` — hash router (`#/home`, `#/search?q=…`, `#/library`,
  `#/playlists`, `#/playlist/:id`, `#/queue`, `#/now-playing`,
  `#/settings/<page>`), all screens, virtualized song lists, keyboard
  shortcuts, player-bar sync.
- `src/style.css` — liquid glass (backdrop blur + sheen + rim light),
  colour schemes ported from `windows/.../ui/ColorSchemes.kt`,
  dark/light + accent, `prefers-reduced-motion` respected.
  Animations are `transform`/`opacity` only.

## Screenshots

`shots/` — headless-Chrome captures of every screen (mock backend):

```powershell
& 'C:\Program Files\Google\Chrome\Application\chrome.exe' --headless=new --disable-gpu `
  --hide-scrollbars --window-size=1440,900 --virtual-time-budget=6000 `
  --screenshot=shots/home.png 'http://localhost:1420/#/home'
```
