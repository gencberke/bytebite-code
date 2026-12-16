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
    name: 'bytebite-code:refresh-styles-on-new-files',
    apply: 'serve',
    configureServer(server) {
      server.watcher.on('add', (file) => {
        if (/\.(ts|tsx)$/.test(file)) server.watcher.emit('change', stylesheet)
      })
    }
  }
}

const page = (name: string) => fileURLToPath(new URL(`./${name}.html`, import.meta.url))

/**
 * The package build (`vite build --mode package`, GEN-28) takes the app page only. Every other
 * build also carries the fixture gallery, which the native parity cases open.
 */
function appPageOnlyForPackage(): Plugin {
  return {
    name: 'bytebite-code:app-page-only-for-package',
    apply: 'build',
    config(config, { mode }) {
      if (mode !== 'package') return
      // Vite 8 reads Rolldown's options; Rollup's name stays as the alias the config uses.
      const input = { app: page('index') }
      config.build = { ...config.build, rollupOptions: { input }, rolldownOptions: { input } }
    }
  }
}

export default defineConfig({
  plugins: [react(), tailwindcss(), refreshStylesOnNewFiles(), appPageOnlyForPackage()],
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) }
  },
  build: {
    rollupOptions: {
      input: { app: page('index'), fixtures: page('fixtures') }
    }
  }
})
