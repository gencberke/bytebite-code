// GEN-250 composite, accepted for now at `7c427ac` (D-62): where file links open, in General
// settings. This page shows only these rows.
import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsSaveStatus } from './application-settings'
import { applicationSettings, appSettingsPages } from './application-settings-samples'
import { FileLinkRows, type EditorSetting, type FileLinkTarget } from './file-link-settings'
import { SettingsPage } from './settings-page'
import { SettingsGroup } from './settings-rows'

const ignore = () => {}
function Sample({ openIn, editor }: { openIn: FileLinkTarget; editor: EditorSetting | null }) {
  return (
    <div className="h-190 w-275">
      <SettingsPage
        pageId="general"
        pages={appSettingsPages}
        onPageChange={ignore}
        onClose={ignore}
        saveStatus={<SettingsSaveStatus view={applicationSettings.save} onRetry={ignore} />}
      >
        <SettingsGroup title="Workspace">
          <FileLinkRows openIn={openIn} editor={editor} onOpenIn={ignore} onEditor={ignore} />
        </SettingsGroup>
      </SettingsPage>
    </div>
  )
}

/** The default: file links open in the side panel. */
export const sidePanel = defineFixture({ render: () => <Sample openIn="side-panel" editor="vscode" /> })
/** Restored: file links open the editor directly. */
export const editor = defineFixture({ render: () => <Sample openIn="editor" editor="cursor" /> })
export const unrecognizedEditor = defineFixture({ render: () => <Sample openIn="side-panel" editor={null} /> })
