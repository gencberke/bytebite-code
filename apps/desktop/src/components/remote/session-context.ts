import { createContext } from 'react'
import type { RemotePeer } from '@/remote-source/peer'

export const RemoteSessionContext = createContext<
  | {
      peer: RemotePeer
      saveDownload?: (name: string, blob: Blob) => Promise<void>
    }
  | undefined
>(undefined)
