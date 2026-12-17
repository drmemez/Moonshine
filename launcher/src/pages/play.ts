import { layout } from '../appearance'
import { backendText } from '../backend-text'
import { defaultUpscalerMode, icons, renderDimensions, segmentedTitleControls } from '../controls'
import { setNotice } from '../feedback'
import { updateFrameMetrics, updateHighRate } from '../frameMetrics'
import { graphicsPresets, matchesPicturePreset, presetOverrides } from '../graphics-presets'
import { getLanguage, t } from '../i18n'
import {
  displayChoice,
  displayResolution,
  el,
  formatChoiceLabel,
  formatDuration,
  frameGenerationOptions,
  getFieldDimState,
  isNvidiaGpu,
  renderResolutionSelectHtml,
  renderSegmentedHtml,
  renderUpscalerModeSelectHtml,
  replaceContent,
  runtimeNote,
  selectedRuntimes,
  settingValue,
  tx,
} from '../render'
import { renderOptimizerRow } from '../optimizer'
import { playWhenDone, shadersReady } from '../preparation'
import { renderSessionCard } from '../session-report'
import { ShaderStats } from '../shaderStats'
import { state } from '../state'
import { type LogLine, type ProcessKind } from '../types'
import { esc } from '../ui'
import { type Page, views } from '../views'
import { renderFitHint } from '../vram-fit'
import { playSummary, renderSessionSummary } from './play-hero'
import { firstRunSubtitle, renderFirstRunSetup, showFirstRun, updateFirstRunActions } from './first-run'
import { renderModeCards } from './modes'
import { refreshSetupTuning, renderTuningRow } from './tuning'
import { renderProfilePicker } from './save-profiles'

function resetLiveMetrics(kind: ProcessKind): void {
  state.telemetry = { startedAt: Date.now(), fps: null, frameMs: null }
  if (kind === 'play') state.shaderResult = undefined
  if (kind === 'shaders') {
    state.shaderStats = new ShaderStats()
    state.shaderResult = undefined
  }
}

function ingestLogMetrics(line: LogLine): void {
  const text = line.text
  if (state.process?.active && state.process.kind === 'play') {
    updateFrameMetrics(state.telemetry, text)
    if (updateHighRate(state.telemetry, text)) {
      views.updateTopbarLiveChip()
      if (state.telemetry.highRate === 'held') {
        setNotice(t('The game ran fast above 60 FPS, so the cap was held at 60 for this session.'))
      }
    }
  }
  if (state.process?.active && state.process.kind === 'shaders' && state.shaderStats.ingest(text)) updateShaderDrawer()
}

function updateShaderDrawer(): void {
  const result = el('shader-result')
  const summary = el('shader-result-text')
  if (result && summary) {
    result.hidden = !state.shaderResult || !!state.process?.active || (state.firstRunPending && state.shaderResult.interrupted)
    if (state.shaderResult) summary.textContent = state.shaderStats.summary(state.shaderResult.interrupted, t, getLanguage())
  }
  const drawer = el('shader-drawer')
  const show = !!state.process?.active && state.process.kind === 'shaders'
  if (drawer) drawer.hidden = !show
  const limitEl = el('shader-compile-limit')
  if (limitEl) {
    const limit = show ? state.shaderStats.compileLimit : null
    const notice = !limit ? '' : limit.reason === 'commit'
      ? state.boot?.platform?.requiredChecks.includes('setup')
        ? t('Memory is low. Worker limit reduced to {0}.', limit.workers)
        : t('Windows is near its commit limit. Worker limit reduced to {0}.', limit.workers)
      : t('Available RAM is low. Worker limit reduced to {0}.', limit.workers)
    limitEl.hidden = !notice
    if (limitEl.textContent !== notice) limitEl.textContent = notice
  }
  if (!show || !state.process) return

  const msgEl = el('shader-msg')
  const pctEl = el('shader-pct')
  const track = el('shader-track')
  const fill = el('shader-fill')
  const cTrans = el('shader-c-translated')
  const cCached = el('shader-c-cached')
  const cPipes = el('shader-c-pipelines')
  const cElapsed = el('shader-c-elapsed')

  const label = el('shader-counter-label')
  if (label) label.textContent = t(state.shaderStats.label)
  const done = state.process.done ?? state.shaderStats.done
  const total = state.process.total ?? state.shaderStats.total
  const hasDeterminate = done != null && total != null && total > 0
  const pct = hasDeterminate ? Math.min(100, Math.round((Math.min(done, total) / total) * 100)) : null

  if (msgEl) {
    if (hasDeterminate) {
      msgEl.textContent = state.shaderStats.compatibility ? t('Translating shaders in compatibility mode')
        : done >= total ? t('Finishing…') : t('Translating shaders')
    } else if (!state.process.message || /^preparing shaders$/i.test(state.process.message.trim()) || /^starting/i.test(state.process.message.trim())) {
      msgEl.textContent = state.firstRunPending ? t('Scanning game shader archives…') : t('Scanning game shader archives (~1–2 min on first pass)…')
    } else {
      msgEl.textContent = backendText(state.process.message)
    }
  }

  if (pctEl) pctEl.textContent = pct != null ? `${pct}%` : '…'
  const eta = el('shader-eta')
  if (eta) {
    const elapsed = state.telemetry.startedAt ? Date.now() - state.telemetry.startedAt : 0
    eta.textContent = hasDeterminate && done > 0 && done < total && elapsed > 0
      ? t('About {0} left', formatDuration(Math.ceil(elapsed * (total - done) / done / 1000) * 1000))
      : hasDeterminate && done >= total ? t('Finishing…') : t('Estimating…')
  }
  if (track && fill) {
    if (pct == null) track.removeAttribute('aria-valuenow')
    else track.setAttribute('aria-valuenow', String(pct))
    track.classList.toggle('indeterminate', !hasDeterminate)
    fill.style.width = pct != null ? `${pct}%` : '34%'
  }

  if (cTrans) {
    cTrans.textContent =
      done != null && total != null ? t('{0} / {1}', done.toLocaleString(getLanguage()), total.toLocaleString(getLanguage())) : done != null ? done.toLocaleString(getLanguage()) : '—'
  }
  if (cCached) cCached.textContent = state.shaderStats.cached != null ? state.shaderStats.cached.toLocaleString(getLanguage()) : '—'
  if (cPipes) cPipes.textContent = state.shaderStats.pipelines != null ? state.shaderStats.pipelines.toLocaleString(getLanguage()) : '—'
  if (cElapsed) {
    cElapsed.textContent = state.telemetry.startedAt ? formatDuration(Date.now() - state.telemetry.startedAt) : '00:00'
  }
}

function isPlaying(): boolean {
  return !!state.process?.active && state.process.kind === 'play'
}

function playHeading(): [string, string] {
  if (isPlaying()) return [t('Playing'), t('Changes here apply the next time you start the game. Press F10 in game to change settings now.')]
  if (showFirstRun()) return [t('Set up Moonshine'), firstRunSubtitle()]
  if (state.process?.active && state.process.kind === 'shaders') {
    return [t('Preparing shaders'), playWhenDone()
      ? t('The game starts when preparation finishes.')
      : t('You can change settings while shaders are prepared.')]
  }
  if (state.process?.crash) {
    return [t('The game closed unexpectedly'), '']
  }
  return [t('Ready to launch'), playSummary()]
}

function renderFactsBarInner(): string {
  const { recommended, pending } = selectedRuntimes()
  const checked = state.runtimesChecked && !!recommended.length
  const problems = state.setupChecks.filter(check => check.status === 'bad' || check.status === 'warn').length
  const gameProblem = state.setupChecks.some(check => check.id === 'gamefiles' && check.status === 'bad')
  const preparing = state.process?.active && state.process.kind === 'shaders'
  const ready = shadersReady()
  const recommendations = problems === 1 ? t('1 recommendation for this PC') : t('{0} recommendations for this PC', problems)
  const fact = (id: string, dot: string, label: string, action: string): string => `
    <button type="button" class="fact-item clickable${dot === 'warn' ? ' warn' : ''}" id="fact-${id}" ${action}>
      <span class="dot ${dot}"></span><span>${esc(label)}</span>
    </button>`
  const installed = checked && !pending.length && !gameProblem
    ? [fact('runtimes', 'ok', t('Game folder and runtimes OK'), 'data-tab="Runtimes"')] : [
    fact('game', gameProblem ? 'warn' : 'ok', t('Game folder'), `data-jump-settings="folders" data-focus-path="gameDir" title="${esc(state.config.paths.gameDir)}"`),
    fact('runtimes', !checked ? 'hollow' : pending.length ? 'warn' : 'ok',
      !checked ? t('Runtimes') : pending.length ? t('Runtimes · {0} pending', pending.length) : t('Runtimes verified'),
      'data-tab="Runtimes"'),
  ]
  return [
    ...installed,
    fact('shaders', preparing ? 'live' : ready ? 'ok' : 'hollow',
      preparing ? t('Shaders · Preparing') : ready ? t('Shaders ready') : t('Shaders · Not checked'),
      preparing || ready ? 'data-tab="Logs"' : 'popovertarget="launch-menu"'),
    ...problems || !state.setupChecks.length ? [fact('pc', problems ? 'warn' : 'hollow',
      problems ? recommendations : t('Review PC recommendations'), 'data-tab="Setup"')] : [],
  ].join('')
}

const lastFacts = new WeakMap<HTMLElement, string>()

function updateFactsBar(): void {
  const bar = el('play-facts')
  if (!bar) return
  bar.hidden = state.tab !== 'Play' || showFirstRun() || isPlaying()
  if (bar.hidden) return
  const html = renderFactsBarInner()
  if (lastFacts.get(bar) !== html) {
    replaceContent(bar, html)
    lastFacts.set(bar, html)
  }
}

function renderPresetRow(): { hint: string; control: string } {
  const presets = graphicsPresets()
  const current = presets.find(matchesPicturePreset)
  const entry = current ?? presets[0]
  const buttons = presets.map(item => `
    <button type="button" class="seg-btn" role="radio" id="graphics-${item.id}" data-action="graphics-preset"
      data-profile="${item.id}" title="${esc(item.description)}" aria-checked="${item === current}"
      tabindex="${item === entry ? 0 : -1}"${state.hardwarePending ? ' disabled' : ''}>${tx(item.label)}</button>`).join('')
  return {
    hint: state.hardwarePending ? t('Detecting…') : current?.description ?? t('Custom mix'),
    control: `<div class="segmented" role="radiogroup" aria-label="${tx('Preset')}">${buttons}</div>`,
  }
}

function generatorSelect(disabled: boolean): string {
  const options = segmentedTitleControls.frame_generator.filter(option => option.value !== 'dlss' || isNvidiaGpu())
  const current = settingValue('frame_generator')
  return `<div class="select-wrap generator-select">
    <select class="select-native" id="quick-generator" aria-label="${tx('Frame generator')}" data-setting="frame_generator"${disabled ? ' disabled' : ''}>
      ${options.map(option => `<option value="${esc(option.value)}"${current === option.value ? ' selected' : ''}>${tx(option.label)}</option>`).join('')}
    </select><span class="select-chevron">${icons.chevron}</span>
  </div>`
}

// The long name of the game's own upscaler would push the mode list onto its own line here.
const shortUpscalers = segmentedTitleControls.upscaler.map(option =>
  option.value === 'off' ? { ...option, label: 'TAAU', title: option.label } : option)

function renderedAt(upscaler: string): string {
  const mode = displayChoice('upscaler_mode')
  const { console: profile, resolution } = state.config.launch
  const size = upscaler === 'off' ? '' : renderDimensions(profile, resolution, mode, upscaler, isNvidiaGpu())
  return size ? t('{0} · renders at {1}', formatChoiceLabel(mode === 'default' ? defaultUpscalerMode(profile) : mode), size.replace('×', ' × ')) : ''
}

// The size in use and this display's own size are one click; the rest are in the list.
function renderResolutionRow(): { hint: string; control: string } {
  const current = state.config.launch.resolution
  const display = displayResolution()
  const sizes = [...new Set([current, display, '1920x1080', '2560x1440'])].filter(size => size !== undefined).slice(0, 2)
  const choices = sizes.map(value => ({ value, label: value === 'default' ? 'Default' : value.replace('x', ' × ') }))
  return {
    hint: current === display ? t('Matches your display') : '',
    control: renderSegmentedHtml('option', 'resolution', current, choices) + renderResolutionSelectHtml('quick-resolution', true),
  }
}

function renderQuickGraphicsInner(): string {
  const up = settingValue('upscaler')
  const fg = settingValue('frame_generation')
  const gen = settingValue('frame_generator')
  const generatorDisabled = getFieldDimState('frame_generator').disabled
  const preset = renderPresetRow()
  const tuning = renderTuningRow()
  const optimizer = renderOptimizerRow()
  const resolution = renderResolutionRow()
  const pins = state.config.linux?.pins
  const pinned = t('Pinned in Settings → App')
  const overrides = presetOverrides().length
    ? `<button type="button" class="link-btn" data-jump-settings="app" data-show-overrides>${tx('Launch overrides')}</button>` : ''
  const wantsXessFg = !generatorDisabled && gen === 'xess'
  // Launcher writes are loaded on startup. Only the in-game F10 menu
  // queues changes in the running process, even for When::Now settings.
  const row = (id: string, label: string, hint: string, control: string, note = ''): string => `
    <div class="quick-item" id="row-${id}">
      <div class="quick-copy">
        <span class="quick-label">${esc(label)}</span>
        ${hint ? `<small class="quick-hint">${esc(hint)}</small>` : ''}
      </div>
      <div class="quick-pair">${control}</div>
      ${note}
    </div>`
  void tuning
  return `${renderFitHint()}${renderModeCards()}
  <details class="quick-more" id="quick-more"${fineTuneOpen() ? ' open' : ''}>
    <summary>${tx('Fine-tune: preset, resolution, upscaler, frame generation and FPS cap')}</summary>
    <div class="quick-grid">
    ${row('optimizer', t('Optimizer'), optimizer.hint, optimizer.control)}
    ${row('preset', t('Preset'), preset.hint, preset.control, overrides)}
    ${row('console', t('Console profile'), t('Series S uses less video memory. Series X shows more detail.'),
      renderSegmentedHtml('option', 'console', state.config.launch.console, [
        { value: 'series-s', label: 'Series S' }, { value: 'series-x', label: 'Series X' },
      ]))}
    ${row('resolution', t('Resolution'), resolution.hint, resolution.control)}
    ${row('upscaler', t('Upscaler'), pins?.upscaler || pins?.upscaler_mode ? pinned : displayChoice('upscaler_mode') !== settingValue('upscaler_mode') && up !== 'off'
      ? t('DLAA is unavailable with these settings. Using Quality.') : renderedAt(up),
      renderSegmentedHtml('setting', 'upscaler', up, shortUpscalers) +
        renderUpscalerModeSelectHtml('quick-upscaler-mode', up === 'off'),
      up === 'xess' && !wantsXessFg ? runtimeNote('xess') : '')}
    ${row('framegen', t('Frame generation'), pins?.frame_generation ? pinned : '',
      renderSegmentedHtml('setting', 'frame_generation', fg, frameGenerationOptions()) + generatorSelect(generatorDisabled),
      wantsXessFg ? runtimeNote('xess') : runtimeNote('dlss'))}
    ${row('fps', t('FPS cap'), pins?.frame_rate ? pinned : '', renderSegmentedHtml('setting', 'frame_rate', settingValue('frame_rate'), segmentedTitleControls.frame_rate))}
    </div>
  </details>`
}

const fineTuneKey = 'moonshine.quickFineTune'
function fineTuneOpen(): boolean {
  try { return localStorage.getItem(fineTuneKey) === '1' } catch { return false }
}
document.addEventListener('toggle', event => {
  const target = event.target
  if (target instanceof HTMLDetailsElement && target.id === 'quick-more') {
    try { localStorage.setItem(fineTuneKey, target.open ? '1' : '0') } catch { /* session only */ }
  }
}, true)

function updateQuickGraphics(): void {
  const host = el('quick-graphics-body')
  if (host) replaceContent(host, renderQuickGraphicsInner())
  refreshSetupTuning()
  views.updateChrome()
}

function renderPlay(): string {
  const setup = showFirstRun()
  // Prepare can run before the data folder is ready for Play.
  return `
    <div class="play-layout">
    <div class="play-stack">
      <section id="crash-card" tabindex="-1" aria-labelledby="crash-title" hidden></section>
      ${setup ? renderFirstRunSetup() : ''}
      <div class="update-banner" id="update-banner" role="region" aria-label="${tx('Moonshine update')}" hidden></div>
      <div class="callout" id="shader-result" hidden>
        <p class="callout-text" id="shader-result-text" role="status"></p>
        <button type="button" class="btn sm ghost" data-action="dismiss-shader-result">${tx('Dismiss')}</button>
      </div>
      <div class="shader-drawer" id="shader-drawer" aria-label="${tx('Shader preparation')}" hidden>
        <div class="shader-drawer-top">
          <div class="shader-drawer-title">
            <span class="shader-drawer-msg" id="shader-msg">${tx('Starting…')}</span>
          </div>
        </div>
        <p class="callout-text" id="shader-compile-limit" role="status" hidden></p>
        <dl class="shader-counters">
          <div class="shader-counter"><dt id="shader-counter-label">${tx('Processed')}</dt><dd id="shader-c-translated">—</dd></div>
          <div class="shader-counter"><dt>${tx('Cached')}</dt><dd id="shader-c-cached">—</dd></div>
          <div class="shader-counter"><dt>${tx('Pipelines')}</dt><dd id="shader-c-pipelines">—</dd></div>
          <div class="shader-counter"><dt>${tx('Elapsed')}</dt><dd id="shader-c-elapsed">00:00</dd></div>
        </dl>
      </div>

      ${!setup ? renderProfilePicker() : ''}
      ${!setup ? `<section class="quick-card" aria-label="${tx('Quick graphics settings')}">
        <div class="section-head">
          <h2 class="section-title">${tx('Graphics')}</h2>
          <span id="settings-sync-pill" class="sync-pill" role="status" hidden></span>
          <button type="button" class="link-btn" data-jump-settings="graphics">
            <span>${tx('All settings')}</span>${icons.arrowRight}
          </button>
        </div>
        <div id="quick-graphics-body">${renderQuickGraphicsInner()}</div>
      </section>
      ${renderSessionCard()}` : ''}
    </div>
    ${!setup && layout() === 'top' ? `<aside class="play-side">
      ${renderSessionSummary()}
      <div class="facts-bar" id="play-facts" hidden></div>
    </aside>` : ''}
    </div>`
}

const playPage: Page = {
  render: renderPlay, restoreFocus: true,
  update() {
    if (showFirstRun()) updateFirstRunActions()
    updateFactsBar()
    const quick = el('quick-graphics-body')
    if (quick) quick.classList.toggle('playing', isPlaying())
    if (!state.process?.active || state.process.kind !== 'shaders') updateShaderDrawer()
  },
}

export {
  ingestLogMetrics,
  playPage,
  resetLiveMetrics,
  updateFactsBar,
  playHeading,
  updateQuickGraphics,
  updateShaderDrawer,
}
