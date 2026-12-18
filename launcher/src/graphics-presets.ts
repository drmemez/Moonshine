import { advancedEngineFields, graphicsTabFields, performanceTabFields, postfxFields, upscalingTabFields, worldFields } from './controls'
import { t } from './i18n'
import { goals, memoryClass, tuningFor, type Goal } from './pc-tier'
import { flushSettingWrites, saveConfig } from './persistence'
import { displayResolution, formatChoiceLabel, hasDlss, isIntelGpu, isNvidiaGpu, settingValue } from './render'
import { state } from './state'
import { type LaunchOptions, type Values } from './types'
import { views } from './views'

type GraphicsPreset = {
  launch: Partial<LaunchOptions>
  settings: Values
}

// Every preset renders native frames: no frame generation. The FPS cap
// stays the player's own choice beside them.
const profiles = [
  { id: 'low', label: 'Low', console: 'series-s', mode: 'performance', texture: '1 level down', draw: '80%', density: '65%', blur: 'off' },
  { id: 'medium', label: 'Medium', console: 'series-s', mode: 'quality', texture: 'full', draw: '100%', density: '75%', blur: 'off' },
  { id: 'high', label: 'High', console: 'series-x', mode: 'quality', texture: 'full', draw: '100%', density: '100%', blur: 'default' },
  { id: 'ultra', label: 'Ultra', console: 'series-x', mode: 'native', texture: 'full', draw: '125%', density: '100%', blur: 'default' },
]

function presetOverrides(): [string, string][] {
  const pins = state.config.linux?.pins
  if (!pins) return []
  return (['upscaler', 'upscaler_mode', 'frame_generation'] as const)
    .flatMap(key => pins[key] ? [[key, pins[key]]] : [])
}

// Arc cards run XeSS on their own matrix units, ahead of FSR there. GTX
// cards are NVIDIA but have no DLSS, so they get FSR.
function presetUpscaler(nvidia: boolean): string {
  return nvidia && hasDlss() ? 'dlss' : isIntelGpu() ? 'xess' : 'fsr'
}

type Profile = typeof profiles[number]

// What the card's memory changes in a preset (pc-tier memoryClass): the
// console data, texture detail, rendered pixels and, on a 4 GB card, how
// much of the world is drawn and peopled.
function memoryFit(profile: Profile): { console: string; settings: Values } {
  const highMode = profile.mode === 'quality' || profile.mode === 'native'
  switch (memoryClass(state.hardware)) {
    case 'tiny':
      return { console: 'series-s', settings: {
        texture_detail: '2 levels down', upscaler_mode: 'performance', draw_scale: '70%', crowd_density: '50%', traffic_density: '50%',
      } }
    case 'small':
      return { console: 'series-s', settings: { texture_detail: '1 level down', ...(highMode ? { upscaler_mode: 'balanced' } : {}) } }
    case 'mid':
      return profile.console === 'series-x'
        ? { console: profile.console, settings: { texture_detail: '1 level down', ...(profile.mode === 'native' ? { upscaler_mode: 'quality' } : {}) } }
        : { console: profile.console, settings: {} }
    default:
      return { console: profile.console, settings: {} }
  }
}

// Native frames in every preset, the Settings shortcut included (D1):
// frame generation stays a setting the player turns on by hand.
function upscalingPreset(nvidia: boolean, mode: string): GraphicsPreset {
  const settings: Values = { upscaler: presetUpscaler(nvidia), upscaler_mode: mode, frame_generation: 'off' }
  // Compute the writable subset once. Matching, preview and apply must agree.
  for (const [key] of presetOverrides()) delete settings[key]
  // On, not Boost: Boost holds the GPU at full clocks under any cap. AMD
  // and Intel cards have no Reflex here; a two-frame queue is its match:
  // it holds the game back only when the card falls behind, and still
  // leaves the card a frame queued, so it costs no frame rate.
  if (nvidia) {
    settings.reflex = 'on'
    return { launch: {}, settings }
  }
  return { launch: { frameQueue: 2 }, settings }
}

function graphicsPresets() {
  const nvidia = isNvidiaGpu()
  return profiles.map(base => {
    const fit = memoryFit(base)
    const profile = {
      ...base, console: fit.console,
      mode: fit.settings.upscaler_mode ?? base.mode, texture: fit.settings.texture_detail ?? base.texture,
      draw: fit.settings.draw_scale ?? base.draw, density: fit.settings.crowd_density ?? base.density,
    }
    const { launch, settings } = upscalingPreset(nvidia, profile.mode)
    launch.console = profile.console
    Object.assign(settings, {
      texture_detail: profile.texture, draw_scale: profile.draw, crowd_density: profile.density,
      traffic_density: profile.density, motion_blur: profile.blur, depth_of_field: profile.blur,
    })
    for (const [key] of presetOverrides()) delete settings[key]
    const mode = profile.mode === 'native' && !hasDlss() ? t('Native') : formatChoiceLabel(profile.mode)
    const description = [
      profile.console === 'series-s' ? 'Series S' : 'Series X',
      ...(presetOverrides().length
        ? [upscalingPresetLabel(nvidia, profile.mode)]
        : [t('{0} {1} · native frames', upscalerName(nvidia), mode)]),
      t('Textures {0}', formatChoiceLabel(profile.texture)),
      t('Draw distance {0}', profile.draw), t('Crowds and traffic {0}', profile.density),
      t('Motion blur and depth of field {0}', formatChoiceLabel(profile.blur)),
    ].join(' · ')
    return { id: profile.id, label: profile.label, description, launch, settings }
  })
}

// Preserve the player's output size, FPS cap and other independent choices.
// Track them alongside the preset so changing any graphics row also clears it.
function graphicsSnapshot(): string {
  return JSON.stringify([...graphicsTabFields, ...performanceTabFields, ...postfxFields, ...upscalingTabFields, ...worldFields, ...advancedEngineFields]
    .map(key => key in state.config.launch ? state.config.launch[key as keyof LaunchOptions] : settingValue(key)))
}

const snapshotKey = 'moonshine.graphicsPreset'
let snapshot: string | null = null
function matchesPreset({ launch, settings }: GraphicsPreset): boolean {
  if (state.hardwarePending) return false
  if (!snapshot) {
    try { snapshot = localStorage.getItem(snapshotKey) } catch { /* session only */ }
  }
  return (!snapshot || snapshot === graphicsSnapshot()) &&
    Object.entries(launch).every(([key, value]) => state.config.launch[key as keyof LaunchOptions] === value) &&
    Object.entries(settings).every(([key, value]) => settingValue(key) === value)
}

// The Preset row is about the picture: Competitive's Reflex Boost, or its
// one-frame queue on other cards, leaves its preset showing.
function matchesPicturePreset({ launch, settings }: GraphicsPreset): boolean {
  const { reflex: _, ...picture } = settings
  const { frameQueue: __, ...view } = launch
  return matchesPreset({ launch: view, settings: picture })
}

function applyPreset({ launch, settings }: GraphicsPreset, label?: string): void {
  // A goal's menu cap replaces one F10 set in game.
  if ('menuFps' in launch && Object.hasOwn(state.values, 'menu_fps')) settings = { ...settings, menu_fps: 'default' }
  if (Object.keys(launch).length) {
    Object.assign(state.config.launch, launch)
    void saveConfig().catch(() => undefined) // saveConfig reports the error.
  }
  for (const [key, value] of Object.entries(settings)) {
    state.pendingSettingWrites[key] = value
    if (value === 'default') delete state.values[key]
    else state.values[key] = value
  }
  void flushSettingWrites(label)
}

function applyGraphicsPreset(id: string, fps?: string, extra: Values = {}, launchExtra: Partial<LaunchOptions> = {}): void {
  const preset = graphicsPresets().find(item => item.id === id)
  if (!preset || state.hardwarePending) return
  const label = presetOverrides().length ? preset.description : t(preset.label)
  const settings = { ...preset.settings, ...extra }
  const launch = { ...preset.launch, ...launchExtra }
  if (fps && !state.config.linux?.pins?.frame_rate) {
    applyPreset({ launch, settings: { ...settings, frame_rate: fps } }, t('{0} · {1} FPS cap', label, fps))
  } else applyPreset({ launch, settings }, label)
  snapshot = graphicsSnapshot()
  try { localStorage.setItem(snapshotKey, snapshot) } catch { /* session only */ }
  views.refreshSettingsViewPreservingFocus()
}

function upscalerName(nvidia: boolean): string {
  return ({ dlss: 'DLSS', fsr: 'FSR', xess: 'XeSS' } as Record<string, string>)[presetUpscaler(nvidia)]
}

function upscalingPresetLabel(nvidia: boolean, mode = 'quality'): string {
  const overrides = presetOverrides()
  const reflex = nvidia ? [t('Reflex on')] : [t('{0}: {1}', t('Frame queue limit'), t('2 frames'))]
  if (overrides.length) {
    const { settings } = upscalingPreset(nvidia, mode)
    const applied = ['upscaler', 'upscaler_mode', 'frame_generation']
      .filter(key => key in settings)
      .map(key => t('{0}: {1}', t(state.definitions.get(key)?.label ?? key), formatChoiceLabel(settings[key])))
    const excluded = overrides.map(([key, value]) =>
      t('{0}: {1}', t(state.definitions.get(key)?.label ?? key), formatChoiceLabel(value)))
    return [...applied, ...reflex, t('Unchanged by preset · {0}', excluded.join(', '))].join(' · ')
  }
  return [t('{0} {1} · native frames', upscalerName(nvidia), formatChoiceLabel(mode)), ...reflex].join(' · ')
}

const goalLabels: Record<Goal, string> = {
  performance: 'Performance', balanced: 'Balanced', quality: 'Quality', quiet: 'Quiet',
  competitive: 'Competitive', cinematic: 'Cinematic', battery: 'Battery',
}

// What a goal sets beyond its preset.
function goalSettings(goal: Goal, nvidia: boolean): Values {
  // Reflex at its strongest: Boost also holds the card's clocks up, which is
  // why only this goal asks for it.
  if (goal === 'competitive') return nvidia ? { reflex: 'boost' } : {}
  if (goal === 'cinematic') return { motion_blur: 'on', depth_of_field: 'on' }
  return {}
}

// Menus run at the game's own cap unless the goal is to keep the PC quiet.
// Competitive's match for Reflex Boost on AMD and Intel cards is a
// one-frame queue: the least input lag, at a little frame rate when the
// card is the limit.
function goalLaunch(goal: Goal, nvidia: boolean): Partial<LaunchOptions> {
  const menu = { menuFps: goal === 'quiet' || goal === 'battery' ? 60 : 0 }
  return goal === 'competitive' && !nvidia ? { ...menu, frameQueue: 1 } : menu
}

// A goal is a preset plus the FPS cap the scanned hardware can hold with it.
function pcTunings() {
  const presets = graphicsPresets()
  const nvidia = isNvidiaGpu()
  return goals.filter(goal => goal !== 'battery' || state.hardware?.battery).map(goal => {
    const tuning = tuningFor(state.hardware, goal)
    const base = presets.find(item => item.id === tuning.profile)!
    const extra = goalSettings(goal, nvidia)
    const launch = goalLaunch(goal, nvidia)
    const preset = { ...base, launch: { ...base.launch, ...launch }, settings: { ...base.settings, ...extra } }
    return { goal, label: goalLabels[goal], ...tuning, preset, extra, launch, summary: t('{0} · {1} FPS cap', t(base.label), tuning.fps) }
  })
}

// On a modest PC two goals can come to the same settings: the one picked
// is the one shown.
const tuningKey = 'moonshine.pcTuning'

function pickedTuning(): string | null {
  try { return localStorage.getItem(tuningKey) } catch { return null } // session only
}

function currentTuning() {
  if (state.hardwarePending) return undefined
  const pinned = !!state.config.linux?.pins?.frame_rate
  const matching = pcTunings().filter(item => matchesPreset(item.preset) && (pinned || settingValue('frame_rate') === item.fps))
  const picked = pickedTuning()
  return matching.find(item => item.goal === picked) ?? matching[0]
}

// The scan's pick for a new install: Performance where the card holds 90 or
// more with it, Balanced below that.
function recommendedGoal(): Goal {
  return Number(tuningFor(state.hardware, 'performance').fps) >= 90 ? 'performance' : 'balanced'
}

const tunedKeys = ['upscaler', 'upscaler_mode', 'texture_detail', 'draw_scale', 'crowd_density', 'frame_rate']

// Finishing setup: the display's size while the output is still the console
// default, and the recommended goal unless one was picked or the picture was
// already set by hand.
function applyAutoSetup(): void {
  if (state.hardwarePending || !state.hardware) return
  const size = displayResolution()
  if (size && state.config.launch.resolution === 'default' && !state.boot?.platform?.runnerChoices.length) {
    state.config.launch.resolution = size
    void saveConfig().catch(() => undefined) // saveConfig reports the error.
  }
  if (pickedTuning() || currentTuning() || tunedKeys.some(key => key in state.values)) return
  applyTuning(recommendedGoal())
}

// Custom in setup: keep the settings as they are, now and when setup finishes.
function applyTuning(goal: string): void {
  if (goal === 'custom') {
    if (!state.hardwarePending) try { localStorage.setItem(tuningKey, goal) } catch { /* session only */ }
    return
  }
  const tuning = pcTunings().find(item => item.goal === goal)
  if (!tuning || state.hardwarePending) return
  applyGraphicsPreset(tuning.profile, tuning.fps, tuning.extra, tuning.launch)
  try { localStorage.setItem(tuningKey, goal) } catch { /* session only */ }
}

// PortWatch Lab scores every build at one setup: 1440p upscaled to a 4K
// output with DLSS or FSR on Quality, the Series X look with ray tracing (on
// in every launch here) and no frame generation. High's picture with that
// output and upscaler; the cap is high enough not to hide a fast PC.
function labPreset(nvidia: boolean): GraphicsPreset {
  const high = graphicsPresets().find(item => item.id === 'high')!
  const settings: Values = {
    ...high.settings, upscaler: nvidia && hasDlss() ? 'dlss' : 'fsr', upscaler_mode: 'quality', frame_generation: 'off', frame_rate: '120',
  }
  for (const [key] of presetOverrides()) delete settings[key]
  if (state.config.linux?.pins?.frame_rate) delete settings.frame_rate
  return { launch: { ...high.launch, resolution: '3840x2160' }, settings }
}

function labPresetLabel(nvidia: boolean): string {
  return t('The settings PortWatch Lab scores builds at: 1440p upscaled to 4K with {0} Quality, the Series X data with ray tracing, no frame generation and a 120 FPS cap. Record the run with bench.ps1 to report it.', nvidia && hasDlss() ? 'DLSS' : 'FSR')
}

function applyLabPreset(): void {
  if (state.hardwarePending) return
  applyPreset(labPreset(isNvidiaGpu()), t('PortWatch Lab test'))
  snapshot = graphicsSnapshot()
  try { localStorage.setItem(snapshotKey, snapshot) } catch { /* session only */ }
  views.refreshSettingsViewPreservingFocus()
}

// The Settings shortcut changes only upscaling, frame generation and Reflex
// (the frame queue on AMD and Intel).
function applyBestPreset(): void {
  if (state.hardwarePending) return
  const nvidia = isNvidiaGpu()
  applyPreset(upscalingPreset(nvidia, 'quality'), upscalingPresetLabel(nvidia))
  views.refreshSettingsViewPreservingFocus()
}

export {
  applyAutoSetup, applyBestPreset, applyGraphicsPreset, applyLabPreset, applyPreset, applyTuning, currentTuning, graphicsPresets,
  graphicsSnapshot, labPreset, labPresetLabel, matchesPicturePreset, matchesPreset, pcTunings, pickedTuning, presetOverrides,
  recommendedGoal, upscalerName, upscalingPresetLabel,
}
