import { currentTuning, pcTunings } from '../graphics-presets'
import { t } from '../i18n'
import { compactGpuName, el, tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'

// The scan's three ways to run this PC. Picking one sets a preset and the
// FPS cap the hardware can hold with it; any later change makes it custom.
export function renderTuningRow(): { hint: string; control: string } {
  const tunings = pcTunings()
  const current = currentTuning()
  const entry = tunings.find(item => item.goal === current?.goal) ?? tunings[1]
  const hw = state.hardware
  const facts = [compactGpuName(hw?.gpu)]
  if (hw?.vramBytes) facts.push(t('{0} GB', String(Math.round(hw.vramBytes / 2 ** 30))))
  if (hw?.logicalCores) facts.push(t('{0} threads', String(hw.logicalCores)))
  const buttons = tunings.map(item => `
    <button type="button" class="seg-btn" role="radio" id="tuning-${item.goal}" data-action="pc-tuning"
      data-goal="${item.goal}" title="${esc(item.summary)}" aria-checked="${item.goal === current?.goal}"
      tabindex="${item === entry ? 0 : -1}"${state.hardwarePending ? ' disabled' : ''}>${tx(item.label)}</button>`).join('')
  return {
    hint: state.hardwarePending ? t('Detecting…') : facts.join(' · ') + ' · ' + (current ? current.summary : t('Custom')),
    control: `<div class="segmented" role="radiogroup" aria-label="${tx('Tuned for this PC')}">${buttons}</div>`,
  }
}

// Offered in setup once the data folder is usable: picking writes title settings.
export function renderSetupTuning(): string {
  if (!state.ready) return ''
  const row = renderTuningRow()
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
