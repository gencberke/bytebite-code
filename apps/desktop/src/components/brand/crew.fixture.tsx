// Design (pending, GEN-271): the crew, each drawn once from its silhouette
// (scripts/crew-silhouettes.mjs, drawn by scripts/crew-sketches.mjs) from the view that makes it
// recognizable: seven from above, Lumo and Nori from the side. No faces. The owner judges each at
// the `mark` size without its caption; `hero` shows the fine builds.
import { defineFixture } from '@/fixtures/define-fixture'
import { AsciiDrawing } from './ascii-drawing'
import { crewSketches } from './crew-sketches'

type Member = keyof typeof crewSketches

const crewNames: Record<Member, string> = {
  manta: 'Manta, manta ray',
  tide: 'Tide, sea turtle',
  kali: 'Kali, octopus',
  puff: 'Puff, pufferfish',
  bala: 'Bala, whale shark',
  thres: 'Thres, thresher shark',
  reef: 'Reef, reef shark',
  lumo: 'Lumo, anglerfish',
  nori: 'Nori, seahorse'
}

const members = Object.keys(crewNames) as Member[]

function Sheet({ size }: { size: 'hero' | 'mark' }) {
  return (
    <div
      className={
        size === 'mark'
          ? 'grid w-200 grid-cols-3 gap-x-6 gap-y-8 bg-chat-canvas p-8'
          : 'grid w-300 grid-cols-3 gap-x-8 gap-y-12 bg-chat-canvas p-8'
      }
    >
      {members.map((name) => (
        <figure key={name} className="flex flex-col items-center justify-end gap-3">
          <AsciiDrawing text={crewSketches[name][size]} size={size} />
          <figcaption className="text-xs text-chat-foreground-faint">{crewNames[name]}</figcaption>
        </figure>
      ))}
    </div>
  )
}

/** The coarser builds at the size beside an empty surface's title. */
export const mark = defineFixture({ render: () => <Sheet size="mark" /> })

/** The fine builds at the size above a greeting. */
export const hero = defineFixture({ render: () => <Sheet size="hero" /> })
