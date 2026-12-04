/// <reference types="vitest/config" />
import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'

// Tauri expects a fixed dev port and keeps its own output on screen.
export default defineConfig(({ mode }) => ({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: { target: 'es2021', outDir: 'dist' },
  // Component tests mount Svelte in jsdom, so they need the browser build of Svelte.
  resolve: mode === 'test' ? { conditions: ['browser'] } : undefined,
  test: { include: ['src/**/*.test.ts'] },
}))
