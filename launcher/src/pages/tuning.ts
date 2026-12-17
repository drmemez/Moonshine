import { currentTuning, pcTunings, pickedTuning, recommendedGoal } from '../graphics-presets'
import { t } from '../i18n'
import { optimizerActive } from '../optimizer'
import { compactGpuName, el, tx } from '../render'
import { state } from '../state'
import { esc } from '../ui'
import { gpuTier } from '../pc-tier'
import { renderModeCards } from './modes'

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

const archNames: Record<string, string> = {
  turing: 'RTX 20 series', ampere: 'RTX 30 series', ada: 'RTX 40 series', blackwell: 'RTX 50 series',
  rdna2: 'RDNA 2', rdna3: 'RDNA 3', rdna4: 'RDNA 4', arc: 'Intel Arc',
}

const tierNames = ['Entry level', 'Mid-range', 'High-end', 'Enthusiast']

/** What the scan found and what that means for the modes below; on setup and the Play page. */
export function renderHardwarePanel(): string {
  const hw = state.hardware
  if (state.hardwarePending) return `<p class="mode-pending" role="status">${tx('Reading your hardware…')}</p>`
  const vram = hw?.vramBytes ? Math.round(hw.vramBytes / 2 ** 30) : 0
  const rows: [string, string][] = [
    [t('Graphics'), [compactGpuName(hw?.gpu), hw?.arch && archNames[hw.arch] ? archNames[hw.arch] : ''].filter(Boolean).join(' · ') || t('Not reported')],
    [t('Video memory'), vram ? t('{0} GB', String(vram)) : t('Not reported')],
    [t('CPU'), hw?.logicalCores ? t('{0} threads', String(hw.logicalCores)) : t('Not reported')],
    [t('Display'), hw?.display ? [`${hw.display[0]} × ${hw.display[1]}`, hw.refreshHz ? t('{0} Hz', String(hw.refreshHz)) : ''].filter(Boolean).join(' · ') : t('Not reported')],
  ]
  if (hw?.battery) rows.push([t('Power'), t('Laptop or handheld with a battery')])
  const tier = gpuTier(hw)
  const verdict = [
    t('Your graphics card is below the console the game was made for. Max FPS or Balanced keeps it smooth.'),
    t('Your graphics card is about a console\'s match. Balanced is a good start; Max FPS if you want more frames.'),
    t('Your graphics card is well above a console. Max FPS holds high frame rates; Max graphics shows every detail at 60.'),
    t('Your graphics card is among the fastest. Every mode runs well; pick by what you care about most.'),
  ][tier]
  return `<div class="setup-hw" aria-labelledby="setup-hw-heading">
    <div class="setup-hw-head">
      <strong id="setup-hw-heading">${tx('Detected hardware')}</strong>
      <span class="setup-hw-tier">${tx(tierNames[tier])}</span>
    </div>
    <dl class="setup-hw-facts">${rows.map(([k, v]) => `<div><dt>${esc(k)}</dt><dd><bdi>${esc(v)}</bdi></dd></div>`).join('')}</dl>
    <p class="setup-hw-verdict">${esc(verdict)}${vram && vram < 10 ? ' ' + esc(t('With {0} GB of video memory the Series S data set is used, which needs less memory.', String(vram))) : ''}</p>
  </div>`
}

// Offered in setup once the data folder is usable: picking writes title settings.
export function renderSetupTuning(): string {
  if (!state.ready) return ''
  void renderTuningRow
  return `<div class="setup-tuning" id="setup-tuning" role="group" aria-labelledby="setup-tuning-heading">
    <div class="step-copy">
      <strong id="setup-tuning-heading">${tx('Tune the game for this PC')}</strong>
      <small>${tx('Moonshine read your hardware. Pick what matters most to you; the best fit is marked. You can change this any time on the Play page.')}</small>
    </div>
    ${renderHardwarePanel()}
    ${renderModeCards({ setup: true })}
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
