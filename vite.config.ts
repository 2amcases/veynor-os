import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';
import { VitePWA } from 'vite-plugin-pwa';
import { vey } from './lang/vite.ts';

// Strict Content Security Policy on production builds only (Vite's dev server
// needs inline scripts). Blocks injected scripts and limits network access to
// the Veynor backend.
const CSP = [
  "default-src 'self'",
  // wasm-unsafe-eval lets the on-device Whisper model (Subtitles) run WebAssembly.
  "script-src 'self' 'wasm-unsafe-eval'",
  "worker-src 'self'",
  "style-src 'self' 'unsafe-inline'",
  // Map tiles, book covers and podcast artwork come from many hosts.
  "img-src 'self' data: blob: https:",
  // Podcast episodes are served from each show's own host.
  "media-src 'self' blob: https:",
  // Podcast RSS feeds live on each show's own server, so any https host is
  // allowed here. Scripts stay locked to Veynor's own files.
  // Home Cloud Sync (#72) talks to a server the user runs at home, usually on
  // a .local name or a LAN address over plain http.
  "connect-src 'self' https: http://localhost:* http://127.0.0.1:* http://*.local:*",
  // Browser embeds remote websites; its iframe sandbox isolates their scripts.
  "frame-src https: http:",
  "object-src 'none'",
  "base-uri 'self'",
].join('; ');

const csp: Plugin = {
  name: 'veynor-csp',
  apply: 'build',
  transformIndexHtml: html => html.replace('<head>', `<head>\n    <meta http-equiv="Content-Security-Policy" content="${CSP}" />`),
};

export default defineConfig({
  // Vite cannot see imports inside .vey files when it starts. Listing React here stops a screen that loads later from failing
  // with "504 Outdated Optimize Dep".
  optimizeDeps: { include: ['react', 'react-dom', 'react-dom/client', 'react/jsx-runtime'] },
  server: { allowedHosts: ['clikey.store', 'www.clikey.store'] },
  // Web workers (Unzipper, Subtitles) are written in Vey too.
  worker: { plugins: () => [vey()] },
  plugins: [
    // Veynor OS is written in Vey (.vey). The plugin compiles it; React renders the views.
    vey(),
    react(),
    csp,
    // Installable and fully offline: every file the OS needs is cached on first load.
    VitePWA({
      // Keep a downloaded update waiting until the user approves its restart.
      registerType: 'prompt',
      includeAssets: ['icon.svg', 'apple-touch-icon.png'],
      manifest: {
        id: '/',
        name: 'Veynor OS',
        short_name: 'Veynor',
        description: 'Your apps, notes and files in one calm place. Works offline.',
        display: 'fullscreen',
        orientation: 'any',
        background_color: '#050507',
        theme_color: '#050507',
        // Phones ignore SVG icons, so they get real pictures. Android cuts the maskable one into its own shape.
        icons: [
          { src: 'icon-192.png', sizes: '192x192', type: 'image/png' },
          { src: 'icon-512.png', sizes: '512x512', type: 'image/png' },
          { src: 'icon-maskable-512.png', sizes: '512x512', type: 'image/png', purpose: 'maskable' },
          { src: 'icon.svg', sizes: 'any', type: 'image/svg+xml' },
        ],
      },
      // Whisper's 27 MB runtime (.wasm) isn't precached; only Subtitles needs
      // it, and the browser caches it the first time it's used.
      // keyboard/*.txt is the on-screen keyboard's word file, so typing help works offline too.
      workbox: { globPatterns: ['**/*.{js,css,html,svg}', 'keyboard/*.txt'], maximumFileSizeToCacheInBytes: 3 * 1024 * 1024 },
    }),
  ],
});