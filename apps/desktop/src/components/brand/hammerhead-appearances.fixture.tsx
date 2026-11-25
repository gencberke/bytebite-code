// Design (approved 2026-11-21): the Solid hammerhead icon in each macOS 26 icon appearance, and in a Dock
// like the owner's (Clear, dark). macOS renders Clear and Tinted itself from the icon's layers;
// this approximates that so the foreground shape can be judged. Colors are the asset's own.
import { defineFixture } from '@/fixtures/define-fixture'
import { IconAppearanceSheet, LayeredIcon } from '@/fixtures/macos-icon-appearances'
import { hammerheadLayers } from './hammerhead-sketches'

export const appearancesInTheDock = defineFixture({
  render: () => (
    <IconAppearanceSheet
      icon={(appearance, size) => <LayeredIcon layers={hammerheadLayers} appearance={appearance} size={size} />}
    />
  )
})
