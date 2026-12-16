import assert from 'node:assert/strict'
import test from 'node:test'
import { judgeSession, ladder, startPlan } from '../src/optimizer-plan.ts'

const quiet = { pipelines: 0, gpu: 0, translation: 0, game: 0 }
const session = (fps, more = {}) => ({
  seconds: 1200, medianMs: 1000 / fps, lowFps: fps * 0.85, playKnown: true, causes: quiet, ...more,
})

test('the start follows the card class and the target', () => {
  assert.deepEqual(startPlan(3, 60), { target: 60, step: 1, ceiling: 0, cap: 60 })
  assert.equal(startPlan(3, 120).step, 3)
  assert.equal(startPlan(0, 60).step, 6)
  assert.equal(startPlan(0, 144).step, ladder.length - 1)
  assert.equal(startPlan(9, 90).step, 2)
})

test('a short, menu-blind or empty session moves nothing', () => {
  const plan = startPlan(2, 120)
  assert.equal(judgeSession(plan, session(60, { seconds: 120 })), undefined)
  assert.equal(judgeSession(plan, session(60, { playKnown: false })), undefined)
  assert.equal(judgeSession(plan, session(60, { medianMs: 0 })), undefined)
})

test('a card that falls short moves lighter and never climbs back past that step', () => {
  const plan = startPlan(2, 120)
  const small = judgeSession(plan, session(100, { causes: { ...quiet, gpu: 40 } }))
  assert.equal(small.reason, 'lighter')
  assert.equal(small.step, plan.step + 1)
  assert.equal(small.ceiling, plan.step + 1)
  const big = judgeSession(plan, session(70, { causes: { ...quiet, gpu: 40 } }))
  assert.equal(big.step, plan.step + 2)
  const held = judgeSession(small, session(120))
  assert.equal(held.reason, 'held')
  assert.equal(held.step, small.step)
})

test('a held target with steady lows tries one step richer', () => {
  const plan = startPlan(2, 90)
  const next = judgeSession(plan, session(90))
  assert.equal(next.reason, 'richer')
  assert.equal(next.step, plan.step - 1)
  assert.equal(judgeSession(plan, session(90, { lowFps: 60 })).reason, 'held')
  assert.equal(judgeSession({ ...plan, step: 0 }, session(90)).reason, 'held')
})

test('processor and pipeline stalls keep the look', () => {
  const plan = startPlan(3, 120)
  const cpu = judgeSession(plan, session(80, { causes: { ...quiet, translation: 30, game: 20, gpu: 10 } }))
  assert.equal(cpu.reason, 'cpu')
  assert.equal(cpu.step, plan.step)
  assert.equal(cpu.cap, 60)
  const built = judgeSession(plan, session(80, { causes: { ...quiet, pipelines: 50, gpu: 5 } }))
  assert.equal(built.reason, 'pipelines')
  assert.equal(built.step, plan.step)
  assert.equal(built.cap, 120)
})

test('the lightest look that still falls short lowers the cap', () => {
  const plan = { target: 144, step: ladder.length - 1, ceiling: 0, cap: 144 }
  const next = judgeSession(plan, session(100, { causes: { ...quiet, gpu: 40 } }))
  assert.equal(next.reason, 'lightest')
  assert.equal(next.cap, 90)
})
