import { fileURLToPath, URL } from 'node:url'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig, type Plugin } from 'vite'

const stylesheet = fileURLToPath(new URL('./src/styles/main.css', import.meta.url))

/**
 * In dev, Tailwind misses classes in source files created after the server started until
 * main.css is processed again. Reprocess it whenever a source file is added.
 */
function refreshStylesOnNewFiles(): Plugin {
  return {
    name: 'sphyrna:refresh-styles-on-new-files',
    apply: 'serve',
    configureServer(server) {
      server.watcher.on('add', (file) => {
        if (/\.(ts|tsx)$/.test(file)) server.watcher.emit('change', stylesheet)
      })
    }
  }
}

export default defineConfig({
  plugins: [react(), tailwindcss(), refreshStylesOnNewFiles()],
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) }
  },
  build: {
    rollupOptions: {
      input: {
        app: fileURLToPath(new URL('./index.html', import.meta.url)),
        mock: fileURLToPath(new URL('./mock.html', import.meta.url)),
        fixtures: fileURLToPath(new URL('./fixtures.html', import.meta.url))
      }
    }
  }
})
