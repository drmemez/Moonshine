import type { Hardware } from './types'

export type Goal = 'performance' | 'balanced' | 'quality' | 'quiet' | 'competitive' | 'cinematic' | 'battery'
export type Profile = 'low' | 'medium' | 'high' | 'ultra'
export interface Tuning { profile: Profile; fps: string }

// Battery is offered only where the scan found one.
export const goals: readonly Goal[] = ['performance', 'balanced', 'quality', 'quiet', 'competitive', 'cinematic', 'battery']

// Rough raster classes, newest first within each. Anything not listed falls
// back to its video memory. 3 enthusiast, 2 high end, 1 mainstream, 0 entry.
const nvidiaTiers: [RegExp, number][] = [
  [/rtx\s*50(90|80)|rtx\s*5070\s*ti|rtx\s*40(90|80)/, 3],
  [/rtx\s*5070|rtx\s*4070|rtx\s*30(90|80)/, 2],
  [/rtx\s*50(60|50)|rtx\s*40(60|50)|rtx\s*30(70|60)|rtx\s*20(80|70)/, 1],
  // Pascal and the GTX Turing cards sit below a console's GPU whatever their memory.
  [/gtx\s*1[0-6]\d0/, 0],
]
const amdTiers: [RegExp, number][] = [
  [/rx\s*9070\s*xt|rx\s*7900\s*xt/, 3],
  [/rx\s*9070|rx\s*7900|rx\s*7800|rx\s*69[05]0|rx\s*6800/, 2],
  [/rx\s*9060|rx\s*7700|rx\s*7600|rx\s*67[05]0|rx\s*66[05]0/, 1],
]
const intelTiers: [RegExp, number][] = [
  [/arc.*\bb[57]\d0|arc.*\ba7[57]0/, 1],
]

function byName(gpu: string): number | undefined {
  const name = gpu.toLowerCase().replace(/\0+$/, '')
  for (const [pattern, tier] of [...nvidiaTiers, ...amdTiers, ...intelTiers]) {
    if (pattern.test(name)) return tier
  }
}

export function gib(hw: Hardware | undefined): number {
  return (hw?.vramBytes ?? 0) / 2 ** 30
}

export function gpuTier(hw: Hardware | undefined): number {
  const memory = gib(hw)
  const named = hw?.gpu ? byName(hw.gpu) : undefined
  let tier = named ?? (memory >= 16 ? 2 : memory >= 10 ? 1 : 0)
  // Laptop parts of the same name run well below the desktop ones.
  if (named !== undefined && /laptop|mobile|max-q/i.test(hw?.gpu ?? '')) tier -= 1
  // Too little memory for the Series X data set, whatever the chip.
  if (memory > 0 && memory < 7.5) tier = Math.min(tier, 0)
  else if (memory > 0 && memory < 9.5) tier = Math.min(tier, 1)
  return Math.max(0, Math.min(3, tier))
}

// The card's memory, apart from its speed. A 4 GB card holds the Series S
// data only with coarser streamed textures and fewer rendered pixels; a
// 6 GB card with one level off the textures; an 8 GB card fits the Series S
// data whole but not the Series X data with full textures.
export type MemoryClass = 'tiny' | 'small' | 'mid' | 'large'
export function memoryClass(hw: Hardware | undefined): MemoryClass {
  const memory = gib(hw)
  if (!memory) return 'large'
  return memory < 5.5 ? 'tiny' : memory < 7.5 ? 'small' : memory < 9.5 ? 'mid' : 'large'
}

// The city is bound by the threads translating the console's GPU work, so
// thread count sets how high a cap is worth asking for.
export function cpuTier(hw: Hardware | undefined): number {
  const threads = hw?.logicalCores ?? 0
  return threads >= 16 ? 2 : threads >= 12 ? 1 : 0
}

const goalProfiles: Record<Goal, Profile[]> = {
  performance: ['low', 'low', 'medium', 'high'],
  balanced: ['low', 'medium', 'high', 'high'],
  quality: ['medium', 'high', 'ultra', 'ultra'],
  // A step under Balanced at 60: the card idles part of every frame.
  quiet: ['low', 'low', 'medium', 'high'],
  competitive: ['low', 'low', 'low', 'medium'],
  cinematic: ['medium', 'high', 'ultra', 'ultra'],
  battery: ['low', 'low', 'low', 'low'],
}
const goalCaps: Record<Goal, number[]> = {
  performance: [60, 90, 120],
  balanced: [60, 60, 90],
  quality: [60, 60, 60],
  quiet: [60, 60, 60],
  competitive: [60, 90, 120],
  cinematic: [60, 60, 60],
  battery: [40, 40, 40],
}
// Upstream's README measured an RTX 3070 (class 1) at about 30 FPS in the
// city at 1080p on the Series S preset, so a class 1 card is not asked for
// more than 60.
const gpuCaps = [60, 60, 120, 120]
// Goals that keep their look on a weaker card by holding a lower cap. Only
// an entry card (class 0, below a console's GPU) is ever asked for 30.
const lowCaps: Partial<Record<Goal, number[]>> = {
  quiet: [40, 60, 60, 60],
  cinematic: [30, 60, 60, 60],
  battery: [30, 30, 40, 40],
}

// The caps the game offers. Frames past the screen's refresh rate are never
// shown, so a mode stops at the highest cap the screen can show. Windows
// reports 59.94 Hz as 59.
const capChoices = [20, 30, 40, 60, 90, 120, 144, 165, 240]
export function screenCap(fps: number, refreshHz: number | undefined): number {
  if (!refreshHz || refreshHz < 20) return fps
  return Math.max(...capChoices.filter(c => c <= fps && c <= refreshHz + 1))
}

export function tuningFor(hw: Hardware | undefined, goal: Goal): Tuning {
  const gpu = gpuTier(hw)
  const fps = Math.min(goalCaps[goal][cpuTier(hw)], gpuCaps[gpu], lowCaps[goal]?.[gpu] ?? Infinity)
  return { profile: goalProfiles[goal][gpu], fps: String(screenCap(fps, hw?.refreshHz)) }
}

