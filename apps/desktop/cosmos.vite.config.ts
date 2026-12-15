import { mergeConfig } from 'vite'
import appConfig from './vite.config.ts'

export default mergeConfig(appConfig, {
  cacheDir: './node_modules/.vite-cosmos',
  optimizeDeps: {
    include: ['react-cosmos/client', 'react-cosmos-plugin-vite/dom']
  },
  plugins: [
    {
      name: 'bytebite-code:cosmos-loopback',
      enforce: 'post',
      // Cosmos's Vite plugin supplies 0.0.0.0 inline. Limit its renderer too.
      config: () => ({ server: { host: '127.0.0.1' } })
    }
  ]
})
