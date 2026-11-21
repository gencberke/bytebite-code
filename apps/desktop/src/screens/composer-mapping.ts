import type { Turn } from '@/generated/contracts'
import type { SendBlock } from '@/app/send-block'
import type { ComposerBlock } from '@/components/composer/composer-availability'
import type { ComposerTurnState } from '@/components/composer/composer-view'

export function composerTurn(turn: Pick<Turn, 'status'> | undefined): ComposerTurnState {
  return turn?.status === 'working' || turn?.status === 'stopping' ? turn.status : 'idle'
}

/** The composer's reason for a blocked send. Each kind maps to the same kind; type checking keeps them aligned. */
export function composerBlock(block: SendBlock | undefined): ComposerBlock | undefined {
  return block
}
