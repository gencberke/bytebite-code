import { disabledAndBusy, iconButtons, variantsAtEachSize } from '@/components/ui/button.fixture'
import { galleryFixture } from './gallery-fixtures'

export default {
  Variants: galleryFixture(variantsAtEachSize),
  Icons: galleryFixture(iconButtons),
  'Disabled and busy': galleryFixture(disabledAndBusy)
}
