// What a user gives their own agent so it can draw a scene (D-98). The agent sees neither this
// repository nor the app, so the prompt carries the whole format and what makes a drawing work.
import { MOST, sceneFields } from './scene-definition'

/** A small whole scene, shown in the prompt. */
export const sceneExample = {
  name: 'Lighthouse Bay',
  field: 'water',
  moments: [10, 40],
  shapes: {
    whale: [
      {
        half: [
          [0.18, 0.02],
          [0.35, 0.07],
          [0.6, 0.15],
          [0.85, 0.12],
          [1, 0.005]
        ]
      },
      {
        smooth: [
          [0.62, 0.12],
          [0.5, 0.3],
          [0.44, 0.27],
          [0.52, 0.1]
        ],
        mirror: true
      },
      {
        smooth: [
          [0.22, 0.01],
          [0.02, 0.2],
          [0.08, 0]
        ],
        mirror: true
      },
      { ellipse: [0.7, 0, 0.2, 0.07], tone: 0.4 },
      { ellipse: [0.86, 0.07, 0.02, 0.02], tone: 2, mirror: true }
    ],
    buoy: [
      { ellipse: [0.5, 0, 0.45, 0.45] },
      { ellipse: [0.5, 0, 0.26, 0.26], tone: 0.1 },
      { ellipse: [0.5, 0, 0.12, 0.12], tone: 2 }
    ]
  },
  cast: [
    { shape: 'buoy', length: 0.1, ink: 0.5, course: { kind: 'hover', at: [0.12, 0.88], drift: 0.01, period: 14 } },
    {
      shape: 'whale',
      length: 0.36,
      ink: 1,
      wiggle: 0.05,
      beat: 0.3,
      course: { kind: 'loop', center: [0.58, 0.21], radius: [0.25, 0.07], period: 90, offset: 0.6 }
    }
  ]
}

/** One line for each piece and figure, so the example stays short enough to read. */
function example() {
  const { shapes, cast, ...rest } = sceneExample
  const pieces = Object.entries(shapes).map(
    ([name, parts]) => `    "${name}": [\n${parts.map((part) => `      ${JSON.stringify(part)}`).join(',\n')}\n    ]`
  )
  const head = Object.entries(rest).map(([key, value]) => `  "${key}": ${JSON.stringify(value)}`)
  const figures = cast.map((figure) => `    ${JSON.stringify(figure)}`)
  return `{\n${head.join(',\n')},\n  "shapes": {\n${pieces.join(',\n')}\n  },\n  "cast": [\n${figures.join(',\n')}\n  ]\n}`
}

export function scenePrompt(folder: string) {
  return `Draw an animated scene for ByteBite Code, my desktop app for coding agents. It plays behind the New session page, drawn entirely in text characters like living ASCII art.

First ask me what the scene should show, unless I already said. Then write one JSON file into this folder, creating the folder if it is missing:

${folder}

Name the file after the scene, such as lighthouse-bay.json. Write only that file. It holds data, never code.

## Format

- "name": the name shown in the app, up to 40 characters.
- "field": what fills the background. One of ${sceneFields.map((field) => `"${field}"`).join(', ')}.
- "moments": 1 to ${MOST.moments} times in seconds from 0 to 10000. A visit starts at one of them, so pick times when the main figure is whole and in view.
- "shapes": 1 to ${MOST.shapes} named drawings, each a list of 1 to ${MOST.parts} pieces.
- "cast": 1 to ${MOST.cast} figures, from the furthest to the nearest. Later ones pass over earlier ones.

### Pieces

A shape is drawn in its own units: s runs from the tail (0) to the head (1), n runs across from the middle (0). Points are [s, n], with s from -0.1 to 1.1 and n from -0.6 to 0.6. Only what lies within -0.05 to 1.05 and -0.55 to 0.55 is drawn. A piece has exactly one of:

- "half": [[s, n], ...] a smooth symmetrical body, given as one side from tail to head
- "smooth": [[s, n], ...] a closed curve through the points
- "polygon": [[s, n], ...] a closed outline with straight sides
- "ellipse": [s, n, radius along s, radius along n], with radii of at least 0.004
- "line": [[s, n], ...] with "width": 0.004 to 0.6, for limbs, antennae and stripes

and may have:

- "mirror": true to draw it on both sides of the middle
- "cut": true to remove it from what earlier pieces filled
- "tone": 0 to 2 to shade what earlier pieces filled without changing the outline. 0 is empty, 1 is normal, 2 is dense.

Pieces are painted in order. All outlines of a file together may have ${MOST.outline} points, where "smooth" and "half" count each point eight times, "half" and "mirror" double.

### Figures

- "shape": a name from "shapes"
- "length": size as a share of the scene's height, 0.02 to 1.5
- "ink": 0 to 1, how strongly it is drawn. Faint figures look far away.
- "wiggle": 0 to 0.3, how far the tail swings
- "flap": 0 to 0.8, how far wings fold at each beat
- "beat": 0 to 3 tail or wing beats a second
- "soft": true to draw it by its shading alone, without an outline, for clouds, planets and smoke
- "course": where it goes, with "period" (10 to 600 seconds for one round) and "offset" (0 to 1, where in the round it starts), and one "kind":
  - "loop": "center": [x, y], "radius": [x, y], optional "reverse": true
  - "pass": crosses the scene at height "y", with optional "direction": 1 or -1, "drift": 0 to 0.2, "slope": -45 to 45 degrees, "spin": degrees each crossing
  - "hover": stays "at": [x, y], with optional "drift": 0 to 0.2, "heading": degrees, "sway": 0 to 90 degrees

x and y are shares of the scene: 0, 0 is the top left and 1, 1 the bottom right. With heading 0 the head points right; -90 stands a figure upright with its head up.

## What makes it look good

- The greeting and the message box cover the middle, from about y 0.4 to 0.8. Nothing is drawn there, so keep the main figure around y 0.2 and smaller ones near y 0.9.
- Use one main figure (length 0.3 to 0.4, ink 1), two or three middle ones (0.15 to 0.3, ink 0.5 to 0.8) and a few small, faint ones.
- A character is about 0.01 of the scene's height, so details smaller than 0.03 of a figure disappear. Prefer bold, simple silhouettes that can be recognized by their outline.
- Give every large shape tones: a light base, then dark stripes, patches, eyes or seams. Without them it reads as a gray blob.
- Draw from nature or real machines, with true proportions. Avoid cartoon faces, mascots and thick limbs.
- Move slowly. Loops of 60 to 100 seconds feel calm.

## Example

${example()}

Check that the file is valid JSON and inside every limit above. Then tell me to open Settings, Appearance in ByteBite Code and choose the scene under New session scene. If the app lists a problem with the file there, I will paste it here for you to fix.
`
}
