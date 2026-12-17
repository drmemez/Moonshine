import assert from 'node:assert/strict'
import test from 'node:test'
import { cpuTier, goals, gpuTier, screenCap, tuningFor } from '../src/pc-tier.ts'

const GiB = 2 ** 30
const pc = (gpu, vram, threads) => ({ gpu, vramBytes: vram * GiB, logicalCores: threads, arch: 'unknown', vendorId: null, os: 'windows' })

test('GPUs land in the class their name says, capped by their memory', () => {
  for (const [gpu, vram, tier] of [
    ['NVIDIA GeForce RTX 5090', 32, 3], ['NVIDIA GeForce RTX 5080', 16, 3], ['NVIDIA GeForce RTX 5070 Ti', 16, 3],
    ['NVIDIA GeForce RTX 4080 SUPER', 16, 3], ['NVIDIA GeForce RTX 5070', 12, 2], ['NVIDIA GeForce RTX 4070 Ti SUPER', 16, 2],
    ['NVIDIA GeForce RTX 3080', 10, 2], ['NVIDIA GeForce RTX 3070', 8, 1], ['NVIDIA GeForce RTX 4060', 8, 1],
    ['NVIDIA GeForce RTX 2070 SUPER', 8, 1], ['NVIDIA GeForce RTX 2060', 6, 0], ['NVIDIA GeForce GTX 1660 SUPER', 6, 0],
    ['NVIDIA GeForce RTX 3050', 8, 0], ['NVIDIA GeForce RTX 3060', 12, 1], ['NVIDIA GeForce RTX 4090 Laptop GPU', 16, 2],
    ['AMD Radeon RX 9070 XT', 16, 3], ['AMD Radeon RX 7900 XTX', 24, 3], ['AMD Radeon RX 7900 GRE', 16, 2],
    ['AMD Radeon RX 6800 XT', 16, 2], ['AMD Radeon RX 7600', 8, 1], ['AMD Radeon RX 6700 XT', 12, 1],
    ['AMD Radeon RX 6500 XT', 4, 0], ['AMD Radeon(TM) Graphics', 0.5, 0],
    ['Intel(R) Arc(TM) B580 Graphics', 12, 1], ['Intel(R) Arc(TM) A380 Graphics', 6, 0],
    ['NVIDIA RTX A6000', 48, 2], ['NVIDIA GeForce GTX 1080 Ti', 11, 0], ['NVIDIA GeForce GTX 1050 Ti', 4, 0],
    ['NVIDIA GeForce GTX 1650', 4, 0], [null, 0, 0],
  ]) assert.equal(gpuTier(pc(gpu, vram, 16)), tier, gpu)
})

test('thread count sets the CPU class', () => {
  assert.deepEqual([6, 8, 12, 16, 32].map(threads => cpuTier(pc('', 8, threads))), [0, 0, 1, 2, 2])
  assert.equal(cpuTier(undefined), 0)
})

test('each goal picks a preset and a cap the PC can hold', () => {
  const tune = hw => goals.map(goal => Object.values(tuningFor(hw, goal)).join('@'))
  // performance, balanced, quality, quiet, competitive, cinematic, battery
  assert.deepEqual(tune(pc('NVIDIA GeForce RTX 5080', 16, 32)),
    ['high@120', 'high@90', 'ultra@60', 'high@60', 'medium@120', 'ultra@60', 'low@40'])
  assert.deepEqual(tune(pc('NVIDIA GeForce RTX 4070', 12, 12)),
    ['medium@90', 'high@60', 'ultra@60', 'medium@60', 'low@90', 'ultra@60', 'low@40'])
  assert.deepEqual(tune(pc('AMD Radeon RX 7600', 8, 12)),
    ['low@60', 'medium@60', 'high@60', 'low@60', 'low@60', 'high@60', 'low@30'])
  assert.deepEqual(tune(pc('NVIDIA GeForce GTX 1660', 6, 8)),
    ['low@60', 'low@60', 'medium@60', 'low@40', 'low@60', 'medium@30', 'low@30'])
  assert.deepEqual(tune(undefined), ['low@60', 'low@60', 'medium@60', 'low@40', 'low@60', 'medium@30', 'low@30'])
})

test('a mode never caps above what the screen shows', () => {
  assert.deepEqual([[120, 60], [120, 59], [120, 75], [120, 100], [120, 144], [90, 143], [60, 50], [120, undefined], [60, 0]]
    .map(([fps, hz]) => screenCap(fps, hz)), [60, 60, 60, 90, 120, 90, 40, 120, 60])
  const fast = { ...pc('NVIDIA GeForce RTX 5080', 16, 32), refreshHz: 60 }
  for (const goal of goals) assert.ok(Number(tuningFor(fast, goal).fps) <= 60, goal)
  assert.equal(tuningFor({ ...fast, refreshHz: 240 }, 'performance').fps, '120')
})

test('a cap above 60 only comes with a CPU and GPU that can feed it', () => {
  for (const threads of [4, 8, 12, 16, 24, 32]) {
    for (const [gpu, vram] of [['RTX 5090', 32], ['RTX 4070', 12], ['RX 7600', 8], ['GTX 1650', 4]]) {
      const hw = pc(gpu, vram, threads)
      for (const goal of goals) {
        const fps = Number(tuningFor(hw, goal).fps)
        assert.ok([30, 40, 60, 90, 120].includes(fps))
        // Only goals meant to stay cool or last longer go under 60, and 30
        // only on an entry card or for the battery.
        if (fps < 60) assert.ok(['quiet', 'cinematic', 'battery'].includes(goal), `${gpu} ${threads} ${goal}`)
        if (fps === 30) assert.ok(gpuTier(hw) === 0 || goal === 'battery', `${gpu} ${threads} ${goal}`)
        if (fps > 60) assert.ok(cpuTier(hw) >= 1 && gpuTier(hw) >= 2, `${gpu} ${threads} ${goal}`)
      }
    }
  }
})
