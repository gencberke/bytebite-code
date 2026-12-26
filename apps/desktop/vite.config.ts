import { readFileSync, readdirSync } from 'node:fs'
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

// PDF.js requests these by their original names only when a page needs them.
function documentAssets(): Plugin {
  return {
    name: 'bytebite-code:document-assets',
    apply: 'build',
    buildStart() {
      for (const dir of ['cmaps', 'iccs', 'standard_fonts', 'wasm']) {
        const base = new URL(`./node_modules/pdfjs-dist/${dir}/`, import.meta.url)
        for (const name of readdirSync(base)) {
          if (name.startsWith('quickjs')) continue
          this.emitFile({ type: 'asset', fileName: `pdfjs/${dir}/${name}`, source: readFileSync(new URL(name, base)) })
        }
      }
      for (const path of ['pdfjs-dist/LICENSE', '@silurus/ooxml/LICENSE', '@silurus/ooxml/THIRD_PARTY_NOTICES.md']) {
        this.emitFile({
          type: 'asset',
          fileName: `licenses/${path}`,
          source: readFileSync(new URL(`./node_modules/${path}`, import.meta.url))
        })
      }
    }
  }
}

export default defineConfig({
  plugins: [documentAssets(), react(), tailwindcss(), refreshStylesOnNewFiles(), appPageOnlyForPackage()],
  resolve: {
    alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) }
  },
  build: {
    rollupOptions: {
      input: { app: page('index'), fixtures: page('fixtures') }
    }
  }
})
