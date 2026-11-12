import type { Turn } from '@/generated/contracts'
import type { ComposerTurnState } from '@/components/composer/composer-view'

export function composerTurn(turn: Turn | undefined): ComposerTurnState {
  return turn?.status === 'working' || turn?.status === 'stopping' ? turn.status : 'idle'
}
