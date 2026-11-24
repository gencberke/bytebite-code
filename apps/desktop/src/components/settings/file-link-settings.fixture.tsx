// Pending GEN-250 composite (D-62): where file links open, in General settings. The approved
// Settings fixtures stay as they are; this page shows the Editor group as it would become.
import { defineFixture } from '@/fixtures/define-fixture'
import { ApplicationSettings, SettingsSaveStatus } from './application-settings'
import { applicationSettings } from './application-settings-samples'
import type { ApplicationSettingsView } from './application-settings-view'
import { FileLinkSettings, type EditorSetting, type FileLinkTarget } from './file-link-settings'
import { SettingsPage } from './settings-page'

const ignore = () => {}
// The existing groups without their Editor group, which the new one replaces.
const others: ApplicationSettingsView = { ...applicationSettings, editor: undefined }

function Sample({ openIn, editor }: { openIn: FileLinkTarget; editor: EditorSetting | null }) {
  return (
    <div className="h-190 w-275">
      <SettingsPage
        pageId="general"
        pages={['general', 'session-view', 'providers']}
        onPageChange={ignore}
        onClose={ignore}
      >
        <SettingsSaveStatus view={others.save} onRetry={ignore} />
        {/* First here so the picture shows it; in the page it keeps the Editor group's place, last. */}
        <FileLinkSettings openIn={openIn} editor={editor} onOpenIn={ignore} onEditor={ignore} />
        <ApplicationSettings
          view={others}
          onKeepRunning={ignore}
          onAutoContinue={ignore}
          onFollowUpBehavior={ignore}
          onTitleModel={ignore}
          onTitleEffort={ignore}
          onDefaultPermissions={ignore}
        />
      </SettingsPage>
    </div>
  )
}

/** The default: file links open in the side panel. */
export const sidePanel = defineFixture({ render: () => <Sample openIn="side-panel" editor="vscode" /> })
/** Restored: file links open the editor directly. */
export const editor = defineFixture({ render: () => <Sample openIn="editor" editor="cursor" /> })
export const unrecognizedEditor = defineFixture({ render: () => <Sample openIn="side-panel" editor={null} /> })
