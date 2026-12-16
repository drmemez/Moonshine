import { invoke } from '@tauri-apps/api/core'
import { getLanguage, t } from './i18n'
import { el, formatDuration, replaceContent, settingValue, tx } from './render'
import { state } from './state'
import { steadyCap } from './steady-cap'
import type { SessionCauses, SessionReport } from './types'
import { esc } from './ui'
import { views } from './views'

// In order of the advice's priority when two causes hold as many frames.
const causes: readonly { key: keyof SessionCauses; label: string; description: string }[] = [
  {
    key: 'pipelines',
    label: 'Pipeline builds',
    description: 'Most late frames waited for graphics pipelines to be built. They get rarer as the game fills its pipeline store, and Advanced > Keep built pipelines in memory can remove more.',
  },
  {
    key: 'gpu',
    label: 'Graphics card',
    description: 'Most late frames waited on the graphics card. A lighter preset or upscaler mode gives it room.',
  },
  {
    key: 'translation',
    label: 'Graphics translation (CPU)',
    description: 'Most late frames went to translating the game’s graphics work on the CPU. A lower FPS cap leaves the CPU more room.',
  },
  {
    key: 'game',
    label: 'Game’s own work (CPU)',
    description: 'Most late frames were outside the waits the runtime measures, in the game’s own work on the CPU. A lower FPS cap leaves it more room.',
  },
]

function sessionStrip(minutes: readonly number[]): string {
  const most = Math.max(1, ...minutes)
  const bars = minutes.map((count, at) => count
    ? `<rect x="${at}" y="${10 - (count / most) * 10}" width="0.8" height="${(count / most) * 10}"></rect>`
    : '').join('')
  return `<svg class="session-strip" viewBox="0 0 ${Math.max(1, minutes.length)} 10" preserveAspectRatio="none" role="img" aria-label="${tx('Late frames in each minute of play')}">${bars}</svg>`
}

function renderSessionInner(report: SessionReport): string {
  const locale = getLanguage()
  const ended = new Date(report.endedMs).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' })
  const fps = (value: number) => t('{0} FPS', Math.round(value).toLocaleString(locale))
  const found = causes.filter(cause => report.causes[cause.key] > 0)
  const top = found.reduce<(typeof causes)[number] | undefined>(
    (best, cause) => !best || report.causes[cause.key] > report.causes[best.key] ? cause : best, undefined)
  const lines = [
    t('A late frame took over twice the median frame time of {0} ms.', report.medianMs.toFixed(1)),
    t('The cap set the pace in {0}% of frames.', Math.round(report.capped * 100)),
    ...report.playKnown ? [] : [t('This build cannot tell menus from play, so every frame counts.')],
  ]
  const gpu = report.gpu
  const whole = (value: number) => Math.round(value).toLocaleString(locale)
  const cap = settingValue('frame_rate')
  const launch = state.config.launch
  const steady = state.config.linux?.pins?.frame_rate ? undefined
    : steadyCap(report, Number(cap), launch.vsync || !launch.allowTearing)
  const readings = [
    ...gpu?.avgWatts != null && gpu.maxWatts != null
      ? [t('The graphics card drew {0} W on average and {1} W at most.', whole(gpu.avgWatts), whole(gpu.maxWatts))] : [],
    ...gpu?.avgCelsius != null && gpu.maxCelsius != null
      ? [t('It ran at {0} °C on average and {1} °C at most.', whole(gpu.avgCelsius), whole(gpu.maxCelsius))] : [],
  ]
  return `
    <div class="section-head">
      <h2 class="section-title" id="session-title">${tx('Last session')}</h2>
      <span class="session-ended">${esc(ended)}</span>
    </div>
    <dl class="shader-counters session-figures">
      <div class="shader-counter"><dt>${tx('Played')}</dt><dd>${esc(formatDuration(report.seconds * 1000))}</dd></div>
      <div class="shader-counter"><dt>${tx('Average')}</dt><dd>${esc(fps(report.avgFps))}</dd></div>
      <div class="shader-counter"><dt>${tx('1% low')}</dt><dd>${esc(fps(report.lowFps))}</dd></div>
      <div class="shader-counter"><dt>${tx('Late frames')}</dt><dd>${esc(report.late.toLocaleString(locale))}</dd></div>
    </dl>
    ${report.late ? sessionStrip(report.minutes) : ''}
    <p class="session-note">${lines.map(esc).join(' ')}</p>
    ${readings.length ? `<p class="session-note session-gpu">${readings.map(esc).join(' ')}</p>` : ''}
    ${found.length ? `<p class="session-causes">${found.map(cause =>
      `<span>${tx(cause.label)} <b>${esc(report.causes[cause.key].toLocaleString(locale))}</b></span>`).join('')}</p>` : ''}
    ${top ? `<p class="session-advice">${tx(top.description)}</p>` : ''}
    ${steady ? `<p class="session-advice session-cap">${esc(t(
      "A typical frame came at about {0} FPS, under the {1} FPS cap. A {2} FPS cap is within this PC's reach, so frames come evenly and it runs cooler.",
      whole(steady.typical), cap, String(steady.cap)))}</p>
      <button type="button" class="btn sm session-cap-btn" data-action="session-cap" data-fps="${steady.cap}">${esc(t('Set the cap to {0} FPS', String(steady.cap)))}</button>` : ''}`
}

function renderSessionCard(): string {
  const report = state.config.launch.sessionReport ? state.session : null
  return `<section class="quick-card session-card" id="session-card" aria-labelledby="session-title"${report ? '' : ' hidden'}>${report ? renderSessionInner(report) : ''}</section>`
}

function drawSessionCard(): void {
  const host = el('session-card')
  if (!host) return
  const report = state.config.launch.sessionReport ? state.session : null
  host.hidden = !report
  replaceContent(host, report ? renderSessionInner(report) : '')
}

async function refreshSession(): Promise<void> {
  try {
    state.session = state.config.launch.sessionReport
      ? await invoke<SessionReport | null>('last_session', { config: state.config })
      : null
  } catch {
    state.session = null
  }
  drawSessionCard()
  views.updateTopbarLiveChip()
}

export { drawSessionCard, refreshSession, renderSessionCard, renderSessionInner }
