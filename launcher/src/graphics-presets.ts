import { advancedEngineFields, graphicsTabFields, postfxFields, upscalingTabFields, worldFields } from './controls'
import { t } from './i18n'
import { goals, tuningFor, type Goal } from './pc-tier'
import { flushSettingWrites, saveConfig } from './persistence'
import { formatChoiceLabel, isIntelGpu, isNvidiaGpu, settingValue } from './render'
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

// Arc cards run XeSS on their own matrix units, ahead of FSR there.
function presetUpscaler(nvidia: boolean, generated: boolean): string {
  return nvidia ? 'dlss' : !generated && isIntelGpu() ? 'xess' : 'fsr'
}

function upscalingPreset(nvidia: boolean, mode: string, generated = true): GraphicsPreset {
  const provider = presetUpscaler(nvidia, generated)
  const settings: Values = generated
    ? { upscaler: provider, upscaler_mode: mode, frame_generator: provider, frame_generation: '2x' }
    : { upscaler: provider, upscaler_mode: mode, frame_generation: 'off' }
  // Compute the writable subset once. Matching, preview and apply must agree.
  for (const [key] of presetOverrides()) delete settings[key]
  // On, not Boost: Boost holds the GPU at full clocks under any cap.
  if (nvidia) settings.reflex = 'on'
  return { launch: nvidia && generated ? { useMfgUnlocker: true } : {}, settings }
}

function graphicsPresets() {
  const nvidia = isNvidiaGpu()
  return profiles.map(profile => {
    const { launch, settings } = upscalingPreset(nvidia, profile.mode, false)
    launch.console = profile.console
    Object.assign(settings, {
      texture_detail: profile.texture, draw_scale: profile.draw, crowd_density: profile.density,
      traffic_density: profile.density, motion_blur: profile.blur, depth_of_field: profile.blur,
    })
    const mode = profile.mode === 'native' && !nvidia ? t('Native') : formatChoiceLabel(profile.mode)
    const description = [
      profile.console === 'series-s' ? 'Series S' : 'Series X',
      ...(presetOverrides().length
        ? [upscalingPresetLabel(nvidia, profile.mode, false)]
        : [t('{0} {1} · native frames', { dlss: 'DLSS', fsr: 'FSR', xess: 'XeSS' }[presetUpscaler(nvidia, false)]!, mode)]),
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
  return JSON.stringify([...graphicsTabFields, ...postfxFields, ...upscalingTabFields, ...worldFields, ...advancedEngineFields]
    .map(key => key in state.config.launch ? state.config.launch[key as keyof LaunchOptions] : settingValue(key)))
}

const snapshotKey = 'vodka.graphicsPreset'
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

// The Preset row is about the picture: Competitive's Reflex Boost leaves
// its preset showing.
function matchesPicturePreset({ launch, settings }: GraphicsPreset): boolean {
  const { reflex: _, ...picture } = settings
  return matchesPreset({ launch, settings: picture })
}

function applyPreset({ launch, settings }: GraphicsPreset, label?: string): void {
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

function applyGraphicsPreset(id: string, fps?: string, extra: Values = {}): void {
  const preset = graphicsPresets().find(item => item.id === id)
  if (!preset || state.hardwarePending) return
  const label = presetOverrides().length ? preset.description : t(preset.label)
  const settings = { ...preset.settings, ...extra }
  if (fps && !state.config.linux?.pins?.frame_rate) {
    applyPreset({ launch: preset.launch, settings: { ...settings, frame_rate: fps } }, t('{0} · {1} FPS cap', label, fps))
  } else applyPreset({ launch: preset.launch, settings }, label)
  snapshot = graphicsSnapshot()
  try { localStorage.setItem(snapshotKey, snapshot) } catch { /* session only */ }
  views.refreshSettingsViewPreservingFocus()
}

function upscalingPresetLabel(nvidia: boolean, mode = 'quality', generated = true): string {
  const overrides = presetOverrides()
  if (overrides.length) {
    const { settings } = upscalingPreset(nvidia, mode, generated)
    const applied = ['upscaler', 'upscaler_mode', 'frame_generator', 'frame_generation']
      .filter(key => key in settings)
      .map(key => t('{0}: {1}', t(state.definitions.get(key)?.label ?? key), formatChoiceLabel(settings[key])))
    if (nvidia) applied.push(t(generated ? 'Reflex and MFG-Unlocker on' : 'Reflex on'))
    const excluded = overrides.map(([key, value]) =>
      t('{0}: {1}', t(state.definitions.get(key)?.label ?? key), formatChoiceLabel(value)))
    return [...applied, t('Unchanged by preset · {0}', excluded.join(', '))].join(' · ')
  }
  return nvidia ? t('DLSS Quality + DLSS FG 2× + Reflex + MFG-Unlocker') : t('FSR Quality + FSR FG 2×')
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

// A goal is a preset plus the FPS cap the scanned hardware can hold with it.
function pcTunings() {
  const presets = graphicsPresets()
  const nvidia = isNvidiaGpu()
  return goals.filter(goal => goal !== 'battery' || state.hardware?.battery).map(goal => {
    const tuning = tuningFor(state.hardware, goal)
    const base = presets.find(item => item.id === tuning.profile)!
    const extra = goalSettings(goal, nvidia)
    const preset = { ...base, settings: { ...base.settings, ...extra } }
    return { goal, label: goalLabels[goal], ...tuning, preset, extra, summary: t('{0} · {1} FPS cap', t(base.label), tuning.fps) }
  })
}

// On a modest PC two goals can come to the same settings: the one picked
// is the one shown.
const tuningKey = 'vodka.pcTuning'

function currentTuning() {
  if (state.hardwarePending) return undefined
  const pinned = !!state.config.linux?.pins?.frame_rate
  const matching = pcTunings().filter(item => matchesPreset(item.preset) && (pinned || settingValue('frame_rate') === item.fps))
  let picked: string | null = null
  try { picked = localStorage.getItem(tuningKey) } catch { /* session only */ }
  return matching.find(item => item.goal === picked) ?? matching[0]
}

function applyTuning(goal: string): void {
  const tuning = pcTunings().find(item => item.goal === goal)
  if (!tuning || state.hardwarePending) return
  applyGraphicsPreset(tuning.profile, tuning.fps, tuning.extra)
  try { localStorage.setItem(tuningKey, goal) } catch { /* session only */ }
}

// The Settings shortcut changes only upscaling and frame generation.
function applyBestPreset(): void {
  if (state.hardwarePending) return
  const nvidia = isNvidiaGpu()
  applyPreset(upscalingPreset(nvidia, 'quality'), upscalingPresetLabel(nvidia))
  views.refreshSettingsViewPreservingFocus()
}

export {
  applyBestPreset, applyGraphicsPreset, applyPreset, applyTuning, currentTuning, graphicsPresets, matchesPicturePreset, matchesPreset, pcTunings,
  presetOverrides, upscalingPresetLabel,
}
