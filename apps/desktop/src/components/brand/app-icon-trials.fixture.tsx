// DRAFT (GEN-271), not approved: four ways to redraw the app icon from ByteBite's own silhouette,
// beside today's icon (D-87). Drawn by scripts/app-icon-trials.mjs. The app's icon is unchanged.
import current from '@/fixtures/assets/icon-trials/current.svg'
import currentLight from '@/fixtures/assets/icon-trials/current-light.svg'
import flat from '@/fixtures/assets/icon-trials/flat.svg'
import flatLight from '@/fixtures/assets/icon-trials/flat-light.svg'
import head from '@/fixtures/assets/icon-trials/head.svg'
import headLight from '@/fixtures/assets/icon-trials/head-light.svg'
import characters from '@/fixtures/assets/icon-trials/characters.svg'
import charactersLight from '@/fixtures/assets/icon-trials/characters-light.svg'
import { defineFixture } from '@/fixtures/define-fixture'
import today from '../../../src-tauri/icons/icon.png'

const trials = [
  { name: 'Today', dark: today },
  { name: '1. Silhouette', dark: flat, light: flatLight },
  { name: '2. Current', dark: current, light: currentLight },
  { name: '3. Head', dark: head, light: headLight },
  { name: '4. Characters', dark: characters, light: charactersLight }
]
const sizes = [64, 32, 16]

/** Each at full size, then at the sizes the Dock, Finder and a menu use. */
export const comparison = defineFixture({
  width: 1240,
  render: () => (
    <div className="grid grid-cols-5 gap-6 bg-chat-canvas p-8">
      {trials.map(({ name, dark, light }) => (
        <figure key={name} className="flex flex-col items-center gap-6">
          <figcaption className="text-row text-chat-foreground">{name}</figcaption>
          <img src={dark} alt={`${name}, dark`} className="size-52" />
          <div className="flex items-end gap-4">
            {sizes.map((size) => (
              <img key={size} src={dark} alt="" style={{ width: size, height: size }} className="shrink-0" />
            ))}
          </div>
          {light ? <img src={light} alt={`${name}, light`} className="size-32" /> : null}
        </figure>
      ))}
    </div>
  )
})
