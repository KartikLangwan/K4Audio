import { defineConfig } from 'vite'

export default defineConfig({
  base: './',
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  preview: { port: 1420 },
  build: { target: 'es2022', rollupOptions: { input: ['index.html', 'island.html'] } },
})
