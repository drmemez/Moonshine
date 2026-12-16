import { currentTuning, pcTunings, pickedTuning, recommendedGoal } from '../graphics-presets'
import { t } from '../i18n'
import { optimizerActive } from '../optimizer'
import { compactGpuName, el, tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'

// The scan's ways to run this PC. Picking one sets a preset and the FPS cap
// the hardware can hold with it; any later change makes it custom. Setup also
// offers Custom, which keeps the settings as they are.
export function renderTuningRow(custom = false): { hint: string; control: string } {
  const tunings = pcTunings()
  const keep = custom && pickedTuning() === 'custom'
  const current = keep ? undefined : currentTuning()
  const recommended = state.hardwarePending ? undefined : recommendedGoal()
  const entry = keep ? undefined : tunings.find(item => item.goal === (current?.goal ?? recommended)) ?? tunings[1]
  const hw = state.hardware
  const facts = [compactGpuName(hw?.gpu)]
  if (hw?.vramBytes) facts.push(t('{0} GB', String(Math.round(hw.vramBytes / 2 ** 30))))
  if (hw?.logicalCores) facts.push(t('{0} threads', String(hw.logicalCores)))
  const disabled = state.hardwarePending ? ' disabled' : ''
  const buttons = tunings.map(item => {
    const pick = item.goal === recommended
    const title = pick ? [item.summary, t('Recommended')].join(' · ') : item.summary
    return `
    <button type="button" class="seg-btn" role="radio" id="tuning-${item.goal}" data-action="pc-tuning"
      data-goal="${item.goal}" title="${esc(title)}" aria-checked="${item.goal === current?.goal}"${pick ? ' data-recommended' : ''}
      tabindex="${item === entry ? 0 : -1}"${disabled}>${tx(item.label)}</button>`
  }).join('')
  const own = custom ? `
    <button type="button" class="seg-btn" role="radio" id="tuning-custom" data-action="pc-tuning" data-goal="custom"
      aria-checked="${keep}" tabindex="${keep ? 0 : -1}"${disabled}>${tx('Custom')}</button>` : ''
  const pickedLabel = tunings.find(item => item.goal === recommended)?.label
  const status = current ? current.summary
    : custom && !keep && pickedLabel ? t('{0}: {1}', t('Recommended'), t(pickedLabel))
    : optimizerActive() ? t('Optimizer')
    : t('Custom')
  return {
    hint: state.hardwarePending ? t('Detecting…') : [...facts, ...custom ? [status] : []].join(' · '),
    control: `<div class="segmented" role="radiogroup" aria-label="${tx('Tuned for this PC')}">${buttons}${own}</div>`,
  }
}

// Offered in setup once the data folder is usable: picking writes title settings.
export function renderSetupTuning(): string {
  if (!state.ready) return ''
  const row = renderTuningRow(true)
  return `<div class="setup-tuning" id="setup-tuning" role="group" aria-label="${tx('Tuned for this PC')}">
    <div class="step-copy"><strong>${tx('How should it run?')}</strong><small>${esc(row.hint)}</small></div>
    ${row.control}
  </div>`
}

// Setup has no quick graphics card to refresh after a scan or a pick.
export function refreshSetupTuning(): void {
  const host = el('setup-tuning')
  if (!host) return
  const focused = host.contains(document.activeElement) ? document.activeElement?.id : undefined
  host.outerHTML = renderSetupTuning()
  if (focused) el(focused)?.focus()
}
