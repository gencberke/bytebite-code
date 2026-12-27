import type { RefObject } from 'react'
import type { SessionController } from '@/app/session-controller'
import type { SessionSource } from '@/app-source/session-source'
import type { ProviderState } from '@/app-source/provider-source'
import { Extensions } from '@/components/extensions/extensions'
import type { ExtensionSources } from '@/components/extensions/extension-view'
import { useExtensionLibrary } from './extension-library'

function publicSources({
  searchRegistry,
  findSkills,
  addSkill,
  addSkillFolder
}: NonNullable<SessionSource['extensions']>): ExtensionSources | undefined {
  return searchRegistry && findSkills && addSkill && addSkillFolder
    ? { searchRegistry, findSkills, addSkill, addSkillFolder }
    : undefined
}

export function ExtensionsScreen({
  controller,
  source,
  providers,
  onBack,
  onClose,
  onAsk,
  opening
}: {
  controller: SessionController
  source: NonNullable<SessionSource['extensions']>
  providers?: ProviderState
  onBack: RefObject<(() => boolean) | null>
  onClose: () => void
  /** Prepares a message for the user to finish and send. */
  onAsk: (text: string) => void
  opening?: { harness?: string; folder?: string; query?: string; noMatch?: boolean }
}) {
  const { library, loading, error, refresh, projects, harnesses, context } = useExtensionLibrary(
    controller,
    source,
    providers
  )
  return (
    <Extensions
      key={context}
      library={library}
      opening={
        opening?.harness
          ? {
              harness: opening.harness,
              project: projects.find((p) => p.root === opening.folder)?.id ?? 'profile-only',
              query: opening.query ?? '',
              noMatch: opening.noMatch,
              kind: ''
            }
          : undefined
      }
      loading={loading}
      error={error}
      projects={projects}
      harnesses={harnesses}
      refresh={refresh}
      onBack={onBack}
      onClose={onClose}
      onAsk={onAsk}
      sources={publicSources(source)}
    />
  )
}
