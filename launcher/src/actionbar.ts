import { icons, pathsReady } from './controls'
import { currentTuning } from './graphics-presets'
import { getLanguage, t } from './i18n'
import { optimizerActive } from './optimizer'
import { firstRunPlayHint, firstRunReady } from './pages/first-run'
import { updateShaderDrawer } from './pages/play'
import { playWhenDone, shadersReady } from './preparation'
import { el, formatDuration, isBusyProcess, replaceContent, settingValue, tx } from './render'
import { crashFreeSummary } from './stability'
import { state } from './state'
import { esc } from './ui'

function actionbar(): string {
  return `<footer class="actionbar">
    <button type="button" class="foot-status" id="foot-status" data-action="rail-status" title="${tx('Show details')}" hidden>
      <span class="dot" id="rail-status-dot"></span>
      <span class="rail-status-text" id="rail-status-text"></span>
    </button>
    <dl class="foot-stats" id="foot-stats" aria-label="${tx('At a glance')}" hidden></dl>
    <div class="shader-progress" id="shader-progress" hidden>
      <div><span id="shader-pct" class="shader-pct">…</span><span id="shader-eta"></span></div>
      <div class="progress-track indeterminate" id="shader-track" role="progressbar" aria-label="${tx('Shader preparation progress')}">
        <div class="progress-fill" id="shader-fill"></div>
      </div>
    </div>
    <label id="play-after-label" hidden>
      <input type="checkbox" id="play-after">${tx('Play when done')}
    </label>
    <div class="launch-group">
      <button type="button" class="btn primary btn-launch" id="topbar-launch" data-action="topbar-launch" disabled>
        ${icons.play}<span>${tx('Play')}</span>
      </button>
      <button type="button" class="btn primary" id="launch-more" popovertarget="launch-menu" aria-label="${tx('More launch options')}" title="${tx('More launch options')}">${icons.chevron}</button>
      <div class="action-menu" popover id="launch-menu" role="group" aria-label="${tx('More launch options')}">
        <button type="button" data-process="play">${icons.play}<span id="launch-now">${tx('Play now (may stutter)')}</span></button>
        <button type="button" data-action="prepare-play" id="prepare-play">${icons.shaders}${tx('Prepare & play')}</button>
        <button type="button" data-process="shaders">${icons.shaders}${tx('Prepare shaders only')}</button>
        <button type="button" data-jump-settings="game">${icons.settings}${tx('Launch options')}</button>
        <button type="button" data-tab="Mods">${icons.mods}${tx('Mods')}</button>
      </div>
    </div>
  </footer>`
}

function statusText(): string {
  if (state.stopping) return t('Stopping…')
  if (state.process?.active) {
    if (state.process.kind === 'profile') return t('NV Profile…')
    if (state.process.kind === 'shaders') return ''
    const start = state.telemetry.startedAt
    const running = t('Running · {0}', start ? formatDuration(Date.now() - start) : '00:00')
    const rate = state.telemetry.highRate
    return rate ? running + ' · ' + (rate === 'held' ? t('held at 60 FPS') : t('{0} FPS cap holding', settingValue('frame_rate'))) : running
  }
  if (state.starting) return t('Starting…')
  if (state.runtimeBusy) {
    const progress = state.runtimeProgress
    if (!progress) return t('Installing runtimes…')
    const pkg = state.packages.find(item => item.id === progress.id)
    const label = t('Installing · {0}', pkg ? t(pkg.title) : progress.id)
    return progress.total && progress.total > 0
      ? label + ' · ' + Math.min(100, Math.round(progress.bytes * 100 / progress.total)) + '%'
      : label
  }
  if (!firstRunReady()) return firstRunPlayHint()
  return ''
}

// While nothing runs, the bar's free side shows how the game is set up and
// how the last sessions went.
function footStatsInner(): string {
  const locale = getLanguage()
  const cap = settingValue('frame_rate')
  const capText = !cap || cap === 'default' ? t('Game') : t('{0} FPS', cap)
  const tuning = currentTuning()
  const profile = tuning ? t(tuning.label) : optimizerActive() ? t('Optimizer') : t('Custom')
  const whole = (value: number) => Math.round(value).toLocaleString(locale)
  const stats: [string, string][] = [[t('Profile'), profile + ' · ' + capText]]
  if (state.config.launch.sessionReport) {
    const report = state.session
    if (report) {
      const ended = new Date(report.endedMs).toLocaleString(locale, { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })
      stats.push(
        [t('Last session'), ended + ' · ' + formatDuration(report.seconds * 1000)],
        [t('Average'), t('{0} FPS · 1% low {1}', whole(report.avgFps), whole(report.lowFps))],
      )
    } else {
      stats.push([t('Last session'), t('No sessions yet')])
    }
  }
  const crashFree = crashFreeSummary()
  if (crashFree) stats.push([t('Crash-free'), crashFree])
  return stats.map(([label, value]) => `<div class="foot-stat"><dt>${esc(label)}</dt><dd>${esc(value)}</dd></div>`).join('')
}

const footStatsDrawn = new WeakMap<HTMLElement, string>()

function updateTopbarLiveChip(): void {
  const status = el('foot-status')
  if (!status) return
  const text = statusText()
  status.hidden = !text
  el('rail-status-text')!.textContent = text
  el('rail-status-dot')!.className = state.stopping || (!state.ready && !isBusyProcess()) ? 'dot warn' : 'dot live'
  const stats = el('foot-stats')
  if (!stats) return
  stats.hidden = !!text || !!state.process?.active || state.hardwarePending
  if (stats.hidden) return
  const inner = footStatsInner()
  if (inner !== footStatsDrawn.get(stats)) {
    footStatsDrawn.set(stats, inner)
    replaceContent(stats, inner)
  }
}

let focusAfterStart = false

function requestPlayAfterFocus(): void {
  focusAfterStart = true
}

function updateActionbar(): void {
  const main = el<HTMLButtonElement>('topbar-launch')
  if (!main) return
  const active = !!state.process?.active
  const playing = active && state.process?.kind === 'play'
  const preparing = active && state.process?.kind === 'shaders'
  const blocked = state.stopping || state.starting || state.runtimeBusy || state.updateInstalling || !!state.setupBusy
  const label = active
    ? state.stopping ? (playing ? t('Stopping…') : t('Canceling…')) : playing ? t('Stop game') : t('Cancel')
    : state.starting ? t('Starting…') : t('Play')
  main.innerHTML = `${active ? icons.stop : icons.play}<span>${esc(label)}</span>`
  main.classList.toggle('is-running', active)
  main.disabled = state.stopping || state.starting || (!active && (blocked || !firstRunReady()))
  main.title = !active && !firstRunReady() ? firstRunPlayHint() : ''

  const more = el<HTMLButtonElement>('launch-more')!
  more.hidden = active
  more.disabled = blocked
  more.classList.toggle('primary', !main.disabled)
  if (active) el('launch-menu')?.hidePopover()
  const now = el('launch-now')
  if (now) now.textContent = shadersReady() ? t('Play') : t('Play now (may stutter)')
  el<HTMLButtonElement>('prepare-play')!.disabled = blocked || active || !firstRunReady() || !pathsReady('shaders', state.pathStates)
  el('shader-progress')!.hidden = !preparing
  el('play-after-label')!.hidden = !preparing
  const after = el<HTMLInputElement>('play-after')!
  after.checked = playWhenDone()
  after.disabled = !firstRunReady() || state.stopping
  // The launcher can receive the first process event before or after start returns.
  if (focusAfterStart && preparing && !after.disabled) {
    focusAfterStart = false
    if (document.activeElement === document.body || document.activeElement === more) after.focus()
  } else if (!state.starting && !playWhenDone()) {
    focusAfterStart = false
  }
  updateTopbarLiveChip()
  if (preparing) updateShaderDrawer()
}

export { actionbar, requestPlayAfterFocus, updateActionbar, updateTopbarLiveChip }
