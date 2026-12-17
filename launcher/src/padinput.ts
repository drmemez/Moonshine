// The parts of controller navigation that need no page: what a pad holds,
// when a held direction repeats, and which control lies in a direction.

export type Direction = 'up' | 'down' | 'left' | 'right'
export type Command = Direction | 'press' | 'back' | 'prevView' | 'nextView' | 'prevSection' | 'nextSection' | 'play' | 'help'

export interface PadState {
  buttons: readonly { pressed: boolean; value: number }[]
  axes: readonly number[]
}

export interface Box { left: number; top: number; right: number; bottom: number }

const STICK = 0.5
const TRIGGER = 0.5
const FIRST_REPEAT_MS = 400
const NEXT_REPEAT_MS = 110

const isDirection = (command: Command): command is Direction =>
  command === 'up' || command === 'down' || command === 'left' || command === 'right'

/** What a standard-mapping pad holds, with the stick read on its stronger axis only. */
export function held(pad: PadState): Set<Command> {
  const button = (i: number) => !!pad.buttons[i]?.pressed
  const x = pad.axes[0] ?? 0
  const y = pad.axes[1] ?? 0
  const down = new Set<Command>()
  const vertical = Math.abs(y) >= Math.abs(x)
  if (button(12) || (vertical && y < -STICK)) down.add('up')
  if (button(13) || (vertical && y > STICK)) down.add('down')
  if (button(14) || (!vertical && x < -STICK)) down.add('left')
  if (button(15) || (!vertical && x > STICK)) down.add('right')
  if (button(0)) down.add('press')
  if (button(1)) down.add('back')
  if (button(4)) down.add('prevView')
  if (button(5)) down.add('nextView')
  if ((pad.buttons[6]?.value ?? 0) > TRIGGER) down.add('prevSection')
  if ((pad.buttons[7]?.value ?? 0) > TRIGGER) down.add('nextSection')
  if (button(9)) down.add('play')
  if (button(3)) down.add('help')
  return down
}

/** Turns held controls into commands: buttons once per press, directions repeating while held. */
export class Repeat {
  private next = new Map<Command, number>()

  /** Takes what is held now as already handled, so nothing fires until it is pressed again. */
  prime(down: Set<Command>): void {
    this.next = new Map([...down].map(command => [command, Infinity]))
  }

  fire(now: number, down: Set<Command>): Command[] {
    for (const command of [...this.next.keys()]) if (!down.has(command)) this.next.delete(command)
    const out: Command[] = []
    for (const command of down) {
      const due = this.next.get(command)
      if (due === undefined) {
        out.push(command)
        this.next.set(command, isDirection(command) ? now + FIRST_REPEAT_MS : Infinity)
      } else if (now >= due) {
        out.push(command)
        this.next.set(command, now + NEXT_REPEAT_MS)
      }
    }
    return out
  }
}

function score(from: Box, to: Box, direction: Direction): number {
  const horizontal = direction === 'left' || direction === 'right'
  const sign = direction === 'right' || direction === 'down' ? 1 : -1
  const centre = (box: Box) => horizontal ? (box.left + box.right) / 2 : (box.top + box.bottom) / 2
  // The near edge must lie past the middle of where focus is: a wide control
  // that starts beside it, like the search box above the section list, is not "right".
  const near = horizontal ? (sign > 0 ? to.left : to.right) : (sign > 0 ? to.top : to.bottom)
  if ((near - centre(from)) * sign <= 0) return Infinity
  const gap = horizontal
    ? (sign > 0 ? to.left - from.right : from.left - to.right)
    : (sign > 0 ? to.top - from.bottom : from.top - to.bottom)
  const [a1, a2, b1, b2] = horizontal
    ? [from.top, from.bottom, to.top, to.bottom]
    : [from.left, from.right, to.left, to.right]
  // How far apart the two are across the move: 0 when they line up.
  const aside = Math.max(0, Math.max(a1, b1) - Math.min(a2, b2))
  return Math.max(0, gap) + aside * 2
}

/** The index of the box to move to from `from`, or -1 when nothing lies that way. */
export function nearest(from: Box, boxes: readonly Box[], direction: Direction): number {
  let best = -1
  let bestScore = Infinity
  boxes.forEach((box, index) => {
    const value = score(from, box, direction)
    if (value < bestScore) {
      bestScore = value
      best = index
    }
  })
  return best
}
