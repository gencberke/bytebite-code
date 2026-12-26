import { fileURLToPath } from 'node:url'
import tailwindcss from '@tailwindcss/vite'
import { readFileSync } from 'node:fs'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

export default defineConfig({
  resolve: {
    alias: { '@': fileURLToPath(new URL('../desktop/src', import.meta.url)) },
    dedupe: ['react', 'react-dom']
  },
  plugins: [
    tailwindcss(),
    react(),
    {
      name: 'bytebite-shared-resources',
      generateBundle() {
        const license = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8')
        this.emitFile({
          type: 'asset',
          fileName: 'licenses.txt',
          source: [
            license('../../LICENSE'),
            license('../../THIRD_PARTY_NOTICES.md'),
            'jsQR (https://github.com/cozmo/jsQR), Iroh and iroh-relay, Apache-2.0',
            license('./node_modules/jsqr/LICENSE')
          ].join('\n\n')
        })
        this.emitFile({
          type: 'asset',
          fileName: 'icon.png',
          source: readFileSync(new URL('../desktop/src-tauri/icons/icon.png', import.meta.url))
        })
      }
    }
  ],
  build: { assetsInlineLimit: 0, target: ['safari16.4', 'chrome110', 'firefox115'] }
})
