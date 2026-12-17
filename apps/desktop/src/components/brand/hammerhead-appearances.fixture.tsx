// Akıntı (GEN-339). The ICNS fallback has a built-in margin. Icon Composer's Clear and
// Tinted exports fill their entire canvas, so place them inside the same macOS tile.
import clearDark from '@/fixtures/assets/akinti-ClearDark.png'
import clearLight from '@/fixtures/assets/akinti-ClearLight.png'
import tinted from '@/fixtures/assets/akinti-TintedDark.png'
import { defineFixture } from '@/fixtures/define-fixture'
import { appearanceNames, IconAppearanceSheet, tileBox } from '@/fixtures/macos-icon-appearances'
import fallback from '../../../src-tauri/icons/icon.png'

const artwork = { default: fallback, dark: fallback, clearDark, clearLight, tinted }

export const appearancesInTheDock = defineFixture({
  render: () => (
    <IconAppearanceSheet
      icon={(appearance, size) => (
        <div className="relative shrink-0" style={{ width: size, height: size }}>
          <img
            alt={`ByteBite Code icon, ${appearanceNames[appearance]}`}
            src={artwork[appearance]}
            className="absolute"
            style={artwork[appearance] === fallback ? { width: size, height: size } : tileBox(size)}
          />
        </div>
      )}
    />
  )
})
