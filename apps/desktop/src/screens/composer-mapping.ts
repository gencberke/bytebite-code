import type { Turn } from '@/generated/contracts'
import type { ComposerTurnState } from '@/components/composer/composer-view'

export function composerTurn(turn: Pick<Turn, 'status'> | undefined): ComposerTurnState {
  return turn?.status === 'working' || turn?.status === 'stopping' ? turn.status : 'idle'
}
