import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'

const hooks = registerHooks({
  resolve(specifier, context, next) {
    const local = specifier.startsWith('.') && context.parentURL?.includes('/launcher/src/')
    return next(local && !specifier.endsWith('.ts') ? specifier + '.ts' : specifier, context)
  },
})
const { state } = await import('../src/state.ts')
const { frameRateCheck, syncFrameRateCheck } = await import('../src/frame-rate-check.ts')
hooks.deregister()

const GiB = 2 ** 30
const pc = (gpu, vram, threads) => ({ gpu, vramBytes: vram * GiB, logicalCores: threads, arch: 'unknown', vendorId: null, os: 'windows' })

test('left on the game\'s own cap, the check names the cap this PC holds and offers it', () => {
  Object.assign(state, { hardwarePending: false, hardware: pc('NVIDIA GeForce RTX 5080', 16, 32), values: {}, pendingSettingWrites: {} })
  state.config = { ...state.config, linux: undefined }
  const check = frameRateCheck()
  assert.equal(check.status, 'warn')
  assert.equal(check.fix, 'Use the recommended cap')
  assert.match(check.detail, /30 FPS.*120 FPS/)

  state.values = { frame_rate: '60' }
  assert.deepEqual([frameRateCheck().status, frameRateCheck().detail, frameRateCheck().fix], ['ok', '60 FPS', null])

  state.hardwarePending = true
  assert.equal(frameRateCheck(), undefined)
})

test('the check joins the System list only beside the PC checks and follows the cap', () => {
  Object.assign(state, { hardwarePending: false, hardware: pc('AMD Radeon RX 7600', 8, 12), values: {}, pendingSettingWrites: {}, setupChecks: [] })
  syncFrameRateCheck()
  assert.deepEqual(state.setupChecks, [])

  state.setupChecks = [{ id: 'power', title: 'Power plan', status: 'ok', detail: '', admin: false, reboot: false }]
  syncFrameRateCheck()
  assert.deepEqual(state.setupChecks.map(c => [c.id, c.status]), [['power', 'ok'], ['frame-rate', 'warn']])
  assert.match(state.setupChecks[1].detail, /60 FPS/)

  state.values = { frame_rate: '60' }
  syncFrameRateCheck()
  assert.deepEqual(state.setupChecks.map(c => [c.id, c.status]), [['power', 'ok'], ['frame-rate', 'ok']])

  state.config = { ...state.config, linux: { pins: { frame_rate: '30' } } }
  syncFrameRateCheck()
  assert.deepEqual(state.setupChecks.map(c => c.id), ['power'])
  state.config = { ...state.config, linux: undefined }
})
