import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import vuetify from 'vite-plugin-vuetify'

export default defineConfig({
  plugins: [
    vue(),
    vuetify({ autoImport: true }),
  ],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // Permet aux webviews Tauri secondaires d'accéder au serveur de développement
    allowedHosts: 'all',
  },
  envPrefix: ['VITE_', 'TAURI_'],
  build: {
    target: ['es2024', 'chrome120', 'safari17'],
    minify: !process.env.TAURI_DEBUG ? 'esbuild' : false,
    sourcemap: !!process.env.TAURI_DEBUG,
  },
  optimizeDeps: {
    // Pré-bundle explicitement les sous-paquets @mapbox utilisés par
    // mapbox-gl-draw. Ils sont en CommonJS pur et Vite ne les détecte pas
    // toujours correctement (notamment sous Windows), ce qui provoque :
    //   "does not provide an export named 'default'"
    include: [
      '@mapbox/mapbox-gl-draw',
      '@mapbox/geojson-area',
      '@mapbox/geojson-extent',
      '@mapbox/geojson-normalize',
      '@mapbox/point-geometry',
    ],
    // Force l'injection d'un shim d'interop (export default) pour les
    // paquets CommonJS mal détectés.
    needsInterop: [
      '@mapbox/geojson-area',
    ],
  },
})