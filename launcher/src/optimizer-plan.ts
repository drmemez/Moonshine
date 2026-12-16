import type { SessionReport } from './types'

// Heaviest first. A step down trades a little picture for frame time, so
// the upscaler mode moves before the preset does.
export const ladder = [
  { profile: 'ultra', mode: 'native' },
  { profile: 'ultra', mode: 'quality' },
  { profile: 'high', mode: 'quality' },
  { profile: 'high', mode: 'balanced' },
  { profile: 'medium', mode: 'quality' },
  { profile: 'medium', mode: 'balanced' },
  { profile: 'medium', mode: 'performance' },
  { profile: 'low', mode: 'performance' },
  { profile: 'low', mode: 'ultra performance' },
] as const

export const optimizerTargets = [60, 90, 120, 144] as const

// Where each card class starts at 60 FPS; each higher target starts a step
// lighter. Only a first guess: the sessions that follow move it.
const startAt60 = [6, 4, 2, 1]

// Caps a session that cannot hold its own may fall back to, highest first.
const evenCaps = [144, 120, 90, 60, 40, 30]

export interface Plan {
  target: number
  step: number
  /** The heaviest step still allowed: one that fell short is not tried again. */
  ceiling: number
  /** The FPS cap, below the target when the PC could not hold it. */
  cap: number
}

export type Reason = 'cpu' | 'pipelines' | 'lightest' | 'lighter' | 'held-lower' | 'richer' | 'held'

export interface Verdict extends Plan {
  reason: Reason
  /** Frames a second at the session's median frame. */
  typical: number
}

export function startPlan(gpuTier: number, target: number): Plan {
  const extra = Math.max(0, optimizerTargets.indexOf(target as (typeof optimizerTargets)[number]))
  const tier = Math.max(0, Math.min(3, gpuTier))
  return { target, step: Math.min(ladder.length - 1, startAt60[tier] + extra), ceiling: 0, cap: target }
}

function evenCap(typical: number): number {
  return evenCaps.find(choice => choice <= typical * 0.95) ?? 30
}

/** What one session says about the plan: at most one move. Late frames
 *  from the processor or from pipeline builds say nothing about the
 *  picture, so those keep the look and only the cap may move. Sessions
 *  under three minutes of play, or that cannot tell menus from play, say
 *  nothing at all. */
export function judgeSession(plan: Plan, report: SessionReport): Verdict | undefined {
  if (!report.playKnown || report.seconds < 180 || !(report.medianMs > 0)) return undefined
  const typical = 1000 / report.medianMs
  const { causes } = report
  const cpu = causes.translation + causes.game
  const same = { ...plan, typical }
  if (typical < plan.cap * 0.9) {
    if (cpu > causes.gpu && cpu > causes.pipelines) return { ...same, cap: evenCap(typical), reason: 'cpu' }
    if (causes.pipelines > causes.gpu) return { ...same, reason: 'pipelines' }
    if (plan.step >= ladder.length - 1) return { ...same, cap: evenCap(typical), reason: 'lightest' }
    const step = Math.min(ladder.length - 1, plan.step + (typical < plan.cap * 0.75 ? 2 : 1))
    return { ...same, step, ceiling: Math.max(plan.ceiling, plan.step + 1), reason: 'lighter' }
  }
  if (plan.cap < plan.target) return { ...same, reason: 'held-lower' }
  if (plan.step > plan.ceiling && report.lowFps >= plan.target * 0.8) {
    return { ...same, step: plan.step - 1, reason: 'richer' }
  }
  return { ...same, reason: 'held' }
}
