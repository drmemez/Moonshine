import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import test from 'node:test'
import { held, nearest, Repeat } from '../src/padinput.ts'

const pad = (pressed = [], axes = [0, 0, 0, 0], triggers = [0, 0]) => ({
  buttons: Array.from({ length: 17 }, (_, i) => {
    const value = i === 6 ? triggers[0] : i === 7 ? triggers[1] : pressed.includes(i) ? 1 : 0
    return { pressed: value > 0.1, value }
  }),
  axes,
})

test('the d-pad, the left stick on its stronger axis, the face buttons, bumpers and triggers', () => {
  assert.deepEqual([...held(pad([12, 0]))].sort(), ['press', 'up'])
  assert.deepEqual([...held(pad([1, 4, 5]))].sort(), ['back', 'nextView', 'prevView'])
  assert.deepEqual([...held(pad([], [0.9, 0.6]))], ['right'])
  assert.deepEqual([...held(pad([], [-0.3, 0.8]))], ['down'])
  assert.deepEqual([...held(pad([], [0.4, -0.45]))], [])
  assert.deepEqual([...held(pad([], undefined, [0.3, 0.9]))], ['nextSection'])
  assert.deepEqual([...held(pad([], undefined, [0.7, 0]))], ['prevSection'])
})

test('buttons fire once per press; a held direction repeats after a pause', () => {
  const repeat = new Repeat()
  const down = (...commands) => new Set(commands)
  assert.deepEqual(repeat.fire(0, down('press', 'down')), ['press', 'down'])
  assert.deepEqual(repeat.fire(100, down('press', 'down')), [])
  assert.deepEqual(repeat.fire(399, down('press', 'down')), [])
  assert.deepEqual(repeat.fire(400, down('press', 'down')), ['down'])
  assert.deepEqual(repeat.fire(450, down('press', 'down')), [])
  assert.deepEqual(repeat.fire(510, down('press', 'down')), ['down'])
  assert.deepEqual(repeat.fire(520, down()), [])
  assert.deepEqual(repeat.fire(530, down('press')), ['press'])
})

test('what is already held when the launcher gets focus waits for its release', () => {
  const repeat = new Repeat()
  repeat.prime(new Set(['press', 'left']))
  assert.deepEqual(repeat.fire(0, new Set(['press', 'left'])), [])
  assert.deepEqual(repeat.fire(5000, new Set(['press', 'left'])), [])
  assert.deepEqual(repeat.fire(5016, new Set(['left'])), [])
  assert.deepEqual(repeat.fire(5032, new Set(['left', 'press'])), ['press'])
})

test('focus moves to the control that lines up in that direction', () => {
  const box = (left, top, width = 80, height = 30) => ({ left, top, right: left + width, bottom: top + height })
  // A settings list: label column on the left, controls on the right, a rail further left.
  const rail = box(0, 100, 40, 40)
  const a = box(600, 100)
  const b = box(600, 160)
  const c = box(700, 160)
  const farRightHigh = box(900, 20)
  const boxes = [rail, a, b, c, farRightHigh]
  assert.equal(nearest(a, boxes, 'down'), 2)
  assert.equal(nearest(b, boxes, 'right'), 3)
  assert.equal(nearest(b, boxes, 'up'), 1)
  assert.equal(nearest(a, boxes, 'left'), 0)
  assert.equal(nearest(c, boxes, 'down'), -1)
  // Lined up beats nearer but off to the side.
  const offset = box(640, 400)
  const aligned = box(600, 520)
  assert.equal(nearest(a, [offset, aligned], 'down'), 0)
  assert.equal(nearest(box(300, 100), [box(600, 400), box(600, 110)], 'right'), 1)
  // A wide control that starts beside focus is not to its right.
  const section = box(120, 90, 80, 20)
  const search = box(130, 60, 270, 20)
  const control = box(600, 95)
  assert.equal(nearest(section, [search, control], 'right'), 1)
  assert.equal(nearest(section, [search, control], 'up'), 0)
})

function rules(css) {
  const out = []
  for (const match of css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const declarations = match[2].split(';').map(d => d.trim().replace(/\s+/g, ' ')).filter(Boolean).sort().join('; ')
    for (const selector of match[1].split(',')) out.push([selector.trim().replace(/\s+/g, ' '), declarations])
  }
  return out
}

test('every focus ring has a pad-mode copy with the same declarations', () => {
  const dir = new URL('../src/', import.meta.url)
  const files = ['style.css', 'shell.css', 'vram-fit.css', 'mods.css', 'theme.css',
    ...readdirSync(new URL('pages/', dir)).filter(f => f.endsWith('.css')).map(f => 'pages/' + f),
    ...readdirSync(new URL('pages/settings/', dir)).filter(f => f.endsWith('.css')).map(f => 'pages/settings/' + f)]
  const pad = new Map(rules(readFileSync(new URL('padnav.css', dir), 'utf8')))
  let seen = 0
  for (const file of files) {
    for (const [selector, declarations] of rules(readFileSync(new URL(file, dir), 'utf8'))) {
      if (!selector.includes(':focus-visible')) continue
      seen++
      const twin = ':root.pad-nav ' + selector.replaceAll(':focus-visible', ':focus')
      assert.equal(pad.get(twin), declarations, file + ': ' + selector)
    }
  }
  assert.ok(seen >= 15, String(seen))
})
