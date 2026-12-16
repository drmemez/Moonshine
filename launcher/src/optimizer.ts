import { applyGraphicsPreset, graphicsPresets, graphicsSnapshot, upscalerName } from './graphics-presets'
import { t } from './i18n'
import { judgeSession, ladder, optimizerTargets, startPlan, type Plan, type Verdict } from './optimizer-plan'
import { gpuTier } from './pc-tier'
import { formatChoiceLabel, isNvidiaGpu } from './render'
import { state } from './state'
import type { Values } from './types'
import { esc } from './ui'
import { views } from './views'

interface Saved extends Plan {
  /** Graphics as applied; any other value means a change by hand. */
  snapshot: string
  /** Reports that ended before this were not played on these settings. */
  since: number
  note?: string
}

const optimizerKey = 'moonshine.optimizer'

function loadOptimizer(): Saved | null {
  try {
    const raw = localStorage.getItem(optimizerKey)
    return raw ? JSON.parse(raw) as Saved : null
  } catch {
    return null
  }
}

function storeOptimizer(saved: Saved | null): void {
  try {
    if (saved) localStorage.setItem(optimizerKey, JSON.stringify(saved))
    else localStorage.removeItem(optimizerKey)
  } catch { /* kept for this run only */ }
}

function optimizerStepLabel(step: number): string {
  const { profile, mode } = ladder[step]
  const preset = graphicsPresets().find(item => item.id === profile)
  const shown = mode === 'native' && !isNvidiaGpu() ? t('Native') : formatChoiceLabel(mode)
  return t('{0} · {1} {2}', t(preset?.label ?? profile), upscalerName(isNvidiaGpu()), shown)
}

function applyPlan(plan: Saved): void {
  const { profile, mode } = ladder[plan.step]
  const extra: Values = state.config.linux?.pins?.upscaler_mode ? {} : { upscaler_mode: mode }
  applyGraphicsPreset(profile, String(plan.cap), extra)
  storeOptimizer({ ...plan, snapshot: graphicsSnapshot(), since: Date.now() })
}

/** Whether the settings are still the ones the optimizer set. */
function optimizerHolding(saved: Saved | null): saved is Saved {
  return !!saved && state.settingsLoaded && !state.hardwarePending && graphicsSnapshot() === saved.snapshot
}

export function optimizerActive(): boolean {
  return optimizerHolding(loadOptimizer())
}

/** A preset or goal picked by hand takes over from the optimizer. */
export function stopOptimizer(): void {
  storeOptimizer(null)
}

export function startOptimizer(target: number): void {
  if (state.hardwarePending) return
  if (target) applyPlan({ ...startPlan(gpuTier(state.hardware), target), snapshot: '', since: 0 })
  else storeOptimizer(null)
  views.updateQuickGraphics()
}

function optimizerNote(verdict: Verdict): string {
  const typical = String(Math.round(verdict.typical))
  const cap = String(verdict.cap)
  switch (verdict.reason) {
    case 'cpu':
      return t('The processor set the pace at about {0} FPS, so a lighter look would not help. The cap is now {1} FPS so frames come evenly.', typical, cap)
    case 'pipelines':
      return t('Late frames came from building graphics pipelines. They fade as the game fills its pipeline store, so the look stays.')
    case 'lightest':
      return t('Last session ran at about {0} FPS on the lightest look. The cap is now {1} FPS so frames come evenly.', typical, cap)
    case 'lighter':
      return t('Last session ran at about {0} FPS, short of {1}. Moved to a lighter look: {2}.', typical, cap, optimizerStepLabel(verdict.step))
    case 'held-lower':
      return t('Last session held {0} FPS.', cap)
    case 'richer':
      return t('Last session held {0} FPS. Moved to a richer look: {1}.', cap, optimizerStepLabel(verdict.step))
    case 'held':
      return t('Last session held {0} FPS. The look stays.', cap)
  }
}

/** Reads the last session once settings, hardware and the report are all in. */
export function reviewLastSession(): void {
  const saved = loadOptimizer()
  const report = state.session
  if (!report || !optimizerHolding(saved) || report.endedMs <= saved.since) return
  const verdict = judgeSession(saved, report)
  if (!verdict) {
    storeOptimizer({ ...saved, since: report.endedMs })
    return
  }
  const { typical: _, reason: __, ...plan } = verdict
  const next = { ...saved, ...plan, note: optimizerNote(verdict) }
  if (plan.step !== saved.step || plan.cap !== saved.cap) applyPlan(next)
  else storeOptimizer({ ...next, since: report.endedMs })
  views.updateQuickGraphics()
}

export function renderOptimizerRow(): { hint: string; control: string } {
  const saved = loadOptimizer()
  const active = optimizerHolding(saved)
  const current = active ? saved.target : 0
  const disabled = state.hardwarePending ? ' disabled' : ''
  const buttons = [0, ...optimizerTargets].map(value => `
    <button type="button" class="seg-btn" role="radio" id="optimizer-${value}" data-action="optimizer" data-target="${value}"
      aria-checked="${value === current}" tabindex="${value === current ? 0 : -1}"${disabled}>${esc(value ? String(value) : t('Off'))}</button>`).join('')
  let hint: string
  if (state.hardwarePending) hint = t('Detecting…')
  else if (active) {
    hint = [
      t('Aiming for {0} FPS with {1}.', String(saved.target), optimizerStepLabel(saved.step)),
      saved.note ?? t('Play for 3 minutes or more and it fine-tunes from what it measured.'),
    ].join(' ')
  } else if (saved && state.settingsLoaded) {
    hint = t('Settings were changed by hand, so it stopped adjusting. Pick a frame rate to start again.')
  } else {
    hint = t('Pick a frame rate. Moonshine sets the best look this PC can hold at it, then fine-tunes it after each session.')
  }
  return { hint, control: `<div class="segmented" role="radiogroup" aria-label="${esc(t('Optimizer'))}">${buttons}</div>` }
}
