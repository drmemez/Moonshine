import { layout } from './appearance'
import { icons, pathsReady } from './controls'
import { t } from './i18n'
import { firstRunPlayHint, firstRunReady, showFirstRun } from './pages/first-run'
import { updateShaderDrawer } from './pages/play'
import { optionsButton, playSummary } from './pages/play-hero'
import { profileChosen } from './pages/save-profiles'
import { playWhenDone, shadersReady } from './preparation'
import { el, formatDuration, isBusyProcess, settingValue, tx } from './render'
import { state } from './state'
import { esc } from './ui'

function actionbar(): string {
  return `<footer class="actionbar" id="actionbar">
    <button type="button" class="foot-status" id="foot-status" data-action="rail-status" title="${tx('Show details')}" hidden>
      <span class="dot" id="rail-status-dot"></span>
      <span class="rail-status-text" id="rail-status-text"></span>
    </button>
    <span class="foot-summary" id="foot-summary" hidden></span>
    <div class="shader-progress" id="shader-progress" hidden>
      <div><span id="shader-pct" class="shader-pct">…</span><span id="shader-eta"></span></div>
      <div class="progress-track indeterminate" id="shader-track" role="progressbar" aria-label="${tx('Shader preparation progress')}">
        <div class="progress-fill" id="shader-fill"></div>
      </div>
    </div>
    <label id="play-after-label" hidden>
      <input type="checkbox" id="play-after">${tx('Play when done')}
    </label>
    <div class="launch-group" id="launch-group">
      <button type="button" class="btn primary btn-launch" id="topbar-launch" data-action="topbar-launch" disabled>
        ${icons.play}<span>${tx('Play')}</span>
      </button>
      ${optionsButton()}
      <div class="action-menu" popover id="launch-menu" role="group" aria-label="${tx('More launch options')}">
        <button type="button" data-process="play">${icons.play}<span id="launch-now">${tx('Play now (may stutter)')}</span></button>
        <button type="button" data-action="prepare-play" id="prepare-play">${icons.shaders}${tx('Prepare & play')}</button>
        <button type="button" data-process="shaders">${icons.shaders}${tx('Prepare shaders only')}</button>
        <button type="button" data-jump-settings="game">${icons.settings}${tx('Settings')}</button>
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

function updateTopbarLiveChip(): void {
  const status = el('foot-status')
  if (!status) return
  const text = statusText()
  status.hidden = !text
  el('rail-status-text')!.textContent = text
  el('rail-status-dot')!.className = state.stopping || (!state.ready && !isBusyProcess()) ? 'dot warn' : 'dot live'
  const summary = el('foot-summary')
  if (!summary) return
  summary.hidden = !!text || !!state.process?.active || state.hardwarePending
  if (!summary.hidden) summary.textContent = playSummary()
}

let focusAfterStart = false

function requestPlayAfterFocus(): void {
  focusAfterStart = true
}

// Play sits with the game's title where a layout shows one, and in the bottom
// bar everywhere else. Moving the one group keeps its menu, focus and ids.
function placeLaunchGroup(preparing: boolean): void {
  const group = el('launch-group')
  const bar = el('actionbar')
  const hero = el('hero-launch')
  if (!group || !bar || !hero) return
  const sidebar = layout() === 'sidebar'
  const onHero = !sidebar && state.tab === 'Play' && !showFirstRun()
  const host = onHero ? hero : bar
  if (group.parentElement !== host) {
    const focused = group.contains(document.activeElement) ? document.activeElement as HTMLElement : null
    host.append(group)
    focused?.focus({ preventScroll: true })
  }
  bar.hidden = !sidebar && !preparing && !statusText() && (onHero || !(state.process?.active || state.starting || state.tab === 'Play'))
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
    : state.starting ? t('Starting…') : profileChosen() ? t('Play') : t('Pick a save profile')
  main.innerHTML = `${active ? icons.stop : icons.play}<span>${esc(label)}</span>`
  main.classList.toggle('is-running', active)
  main.disabled = state.stopping || state.starting || (!active && (blocked || !firstRunReady() || !profileChosen()))
  main.title = !active && !firstRunReady() ? firstRunPlayHint() : !active && !profileChosen() ? t('Pick a save profile on the Play page first.') : ''

  const more = el<HTMLButtonElement>('launch-more')!
  more.hidden = active
  more.disabled = blocked
  if (active) el('launch-menu')?.hidePopover()
  const playNow = el<HTMLButtonElement>('launch-menu')?.querySelector<HTMLButtonElement>('[data-process="play"]')
  if (playNow) playNow.disabled = !profileChosen()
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
  placeLaunchGroup(preparing)
  updateTopbarLiveChip()
  if (preparing) updateShaderDrawer()
}

export { actionbar, requestPlayAfterFocus, updateActionbar, updateTopbarLiveChip }
