import assert from 'node:assert/strict'
import test from 'node:test'
import { steadyCap } from '../src/steady-cap.ts'

const report = { seconds: 1800, medianMs: 8.3, playKnown: true }
const offer = (cap, medianMs, more = {}) => steadyCap({ ...report, medianMs, ...more }, cap)?.cap

test('a cap the median frame meets, or nearly, gets no offer', () => {
  assert.equal(offer(120, 8.3), undefined)
  assert.equal(offer(120, 9.0), undefined)
  assert.equal(offer(60, 16.7), undefined)
})

test('the offer is the highest steady cap a tenth under the median', () => {
  assert.equal(offer(120, 9.5), 90)
  assert.equal(offer(120, 10.5), 60)
  assert.equal(offer(240, 5.5), 144)
  assert.equal(offer(240, 5.4), 165)
  assert.equal(offer(60, 25), 30)
  assert.deepEqual(steadyCap({ ...report, medianMs: 12.5 }, 120), { typical: 80, cap: 60 })
})

test('never 40, never under 30, and nothing from the game cap or a short or menu-blind session', () => {
  assert.equal(offer(60, 22), 30)
  assert.equal(offer(60, 40), undefined)
  assert.equal(offer(30, 50), undefined)
  assert.equal(offer(Number.NaN, 50), undefined)
  assert.equal(offer(120, 10.5, { seconds: 120 }), undefined)
  assert.equal(offer(120, 10.5, { playKnown: false }), undefined)
  assert.equal(offer(120, 0), undefined)
})

test('no offer when the screen may have set the pace', () => {
  assert.equal(steadyCap({ ...report, medianMs: 10.5 }, 120, true), undefined)
  assert.equal(offer(120, 1000 / 60), undefined)
  assert.equal(offer(144, 1000 / 61), undefined)
  assert.equal(offer(240, 1000 / 143), undefined)
  assert.equal(offer(120, 1000 / 75), undefined)
  assert.equal(offer(120, 1000 / 65), 30)
})
