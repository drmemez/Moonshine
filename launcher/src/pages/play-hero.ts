import { layout } from '../appearance'
import { defaultUpscalerMode, icons, outputSize } from '../controls'
import { currentTuning } from '../graphics-presets'
import { getLanguage, t } from '../i18n'
import { optimizerActive } from '../optimizer'
import { displayChoice, el, formatChoiceLabel, formatDuration, isNvidiaGpu, replaceContent, settingValue, tx } from '../render'
import { crashFreeSummary } from '../stability'
import { state } from '../state'
import { esc } from '../ui'

function upscalerText(): string {
  const picked = settingValue('upscaler')
  if (picked === 'off') return 'TAAU'
  const name = picked === 'default' || (picked === 'dlss' && !isNvidiaGpu()) ? (isNvidiaGpu() ? 'dlss' : 'fsr') : picked
  const mode = displayChoice('upscaler_mode')
  const label = ({ dlss: 'DLSS', fsr: 'FSR', xess: 'XeSS' } as Record<string, string>)[name] ?? name
  return label + ' ' + formatChoiceLabel(mode === 'default' ? defaultUpscalerMode(state.config.launch.console) : mode)
}

function profileText(): string {
  const tuning = currentTuning()
  return tuning ? t(tuning.label) : optimizerActive() ? t('Optimizer') : t('Custom')
}

function targetText(): string {
  const cap = settingValue('frame_rate')
  return t('{0} FPS target', cap === 'default' ? '30' : cap)
}

function frameGenerationText(): string {
  const value = settingValue('frame_generation')
  return value === 'default' || value === 'off' ? '' : t('Frame generation') + ' ' + value.replace('x', '×')
}

/** How the game will run, in one line under its title. */
export function playSummary(): string {
  if (state.hardwarePending) return ''
  return [t('{0} profile', profileText()), targetText(), upscalerText(), frameGenerationText()].filter(Boolean).join(' · ')
}

// Focus has no room for the rows beside the art, so each chip leads to its row below.
function chipsInner(): string {
  const { console: profile, resolution } = state.config.launch
  const chips: [string, string][] = [
    ['tuning', profileText()],
    ['fps', targetText()],
    ['upscaler', upscalerText()],
    ['framegen', frameGenerationText() || t('Frame generation') + ' · ' + t('Off')],
    ['resolution', outputSize(profile, resolution).replace('x', ' × ')],
    ['console', profile === 'series-s' ? 'Series S' : 'Series X'],
  ]
  return chips.map(([row, label]) =>
    `<button type="button" class="hero-chip" id="chip-${row}" data-action="show-row" data-row="${row}">${esc(label)}</button>`).join('')
}

function summaryInner(): string {
  const report = state.config.launch.sessionReport ? state.session : null
  const place = layout()
  const locale = getLanguage()
  if (!report) {
    return place === 'top' && state.config.launch.sessionReport
      ? `<h2 class="side-label">${tx('Last session')}</h2><p class="side-note">${tx('No sessions yet')}</p>` : ''
  }
  const whole = (value: number) => Math.round(value).toLocaleString(locale)
  const fps = (value: number) => t('{0} FPS', whole(value))
  const played = formatDuration(report.seconds * 1000)
  const ended = new Date(report.endedMs).toLocaleString(locale, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })
  const item = (label: string, value: string) => `<div><dt>${esc(t(label))}</dt><dd>${esc(value)}</dd></div>`
  const big = `<p class="side-big"><b>${whole(report.avgFps)}</b> <span>${tx('FPS average')}</span></p>`
  if (place === 'sidebar') {
    return `<h2 class="side-label">${tx('Last session')}</h2>${big}<p class="side-note">${esc(t('1% low') + ' ' + whole(report.lowFps) + ' · ' + played)}</p>`
  }
  if (place === 'focus') {
    return `<dl class="side-grid">${item('Average', fps(report.avgFps))}${item('1% low', fps(report.lowFps))}${item('Last session', played)}</dl>`
  }
  const crashFree = crashFreeSummary()
  const extra = crashFree ? item('Crash-free', crashFree) : ''
  if (place === 'panel') {
    return `<dl class="side-grid">${item('Average', fps(report.avgFps))}${item('1% low', fps(report.lowFps))}${item('Last session', ended)}${item('Played', played)}${extra}</dl>`
  }
  return `<h2 class="side-label">${tx('Last session')}</h2>${big}
    <dl class="side-grid">${item('1% low', fps(report.lowFps))}${item('Played', played)}${extra}</dl>
    <p class="side-note">${esc(ended)}</p>`
}

const drawn = new WeakMap<HTMLElement, string>()

function draw(id: string, html: string): void {
  const host = el(id)
  if (!host) return
  host.hidden = !html
  if (drawn.get(host) === html) return
  drawn.set(host, html)
  replaceContent(host, html)
}

/** `ready`: the Play page is showing the game, not setup. */
export function updatePlayHero(ready: boolean): void {
  const inSidebar = layout() === 'sidebar'
  draw('session-summary', ready || inSidebar ? summaryInner() : '')
  draw('hero-chips', ready && layout() === 'focus' && !state.hardwarePending ? chipsInner() : '')
}

export function showRow(name: string): void {
  const target = el('row-' + name)
  if (!target) return
  target.scrollIntoView({ block: 'center', behavior: document.documentElement.dataset.motion === 'off' ? 'auto' : 'smooth' })
  target.querySelector<HTMLElement>('[role="radio"][tabindex="0"], select')?.focus({ preventScroll: true })
}

export function renderSessionSummary(): string {
  return `<section class="session-summary" id="session-summary" aria-label="${tx('Last session')}" hidden></section>`
}

export const optionsButton = (): string => `
  <button type="button" class="btn" id="launch-more" popovertarget="launch-menu" title="${tx('More launch options')}">${icons.settings}<span>${tx('Launch options')}</span></button>`
