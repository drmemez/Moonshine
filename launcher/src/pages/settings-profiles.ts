import { confirmAction } from '../confirm'
import { setNotice } from '../feedback'
import { applyPreset, presetOverrides } from '../graphics-presets'
import { t } from '../i18n'
import { saveConfig } from '../persistence'
import { formatChoiceLabel, settingValue, tx } from '../render'
import { state } from '../state'
import type { LaunchOptions, SettingsProfile, Values } from '../types'
import { esc } from '../ui'
import { views } from '../views'
import { askProfileName } from './save-profiles'

// Kept in step with PROFILE_LAUNCH_KEYS in config.rs.
const launchKeys = [
  'console', 'resolution', 'dlssPreset', 'dlssInt8', 'rt', 'mipBias', 'anisotropy', 'menuFps',
  'backgroundFps', 'frameQueue', 'antiLag2', 'allowTearing', 'vsync', 'asyncCompute',
  'streamBudget', 'cardBudget', 'keptMipsMb', 'ultrawide',
] as const satisfies readonly (keyof LaunchOptions)[]

function profiles(): SettingsProfile[] {
  return state.config.settingsProfiles ?? []
}

function capture(name: string): SettingsProfile {
  const launch: Partial<LaunchOptions> = {}
  for (const key of launchKeys) (launch as Record<string, unknown>)[key] = state.config.launch[key]
  const settings: Values = {}
  const pinned = new Set(presetOverrides().map(([key]) => key))
  for (const key of state.definitions.keys()) {
    const value = settingValue(key)
    if (value !== 'default' && !pinned.has(key)) settings[key] = value
  }
  return { name, launch, settings }
}

function sameAsNow(profile: SettingsProfile): boolean {
  const now = capture(profile.name)
  return launchKeys.every(key => JSON.stringify(now.launch[key]) === JSON.stringify(profile.launch[key])) &&
    [...state.definitions.keys()].every(key => (now.settings[key] ?? 'default') === (profile.settings[key] ?? 'default'))
}

function summary(profile: SettingsProfile): string {
  const value = (key: string) => profile.settings[key]
  const parts = [
    profile.launch.console === 'series-x' ? 'Series X' : profile.launch.console === 'series-s' ? 'Series S' : undefined,
    profile.launch.resolution && profile.launch.resolution !== 'default' ? formatChoiceLabel(profile.launch.resolution) : undefined,
    value('upscaler') ? t('{0} {1}', formatChoiceLabel(value('upscaler')), formatChoiceLabel(value('upscaler_mode') ?? 'default')) : undefined,
    value('frame_rate') ? t('{0} FPS cap', value('frame_rate')) : undefined,
    value('texture_detail') ? t('Textures {0}', formatChoiceLabel(value('texture_detail'))) : undefined,
  ].filter(Boolean)
  return parts.join(' · ') || t('Game defaults')
}

function freeName(base: string): string {
  const taken = new Set(profiles().map(p => p.name.toLowerCase()))
  if (!taken.has(base.toLowerCase())) return base
  for (let n = 2; ; n++) if (!taken.has(`${base} ${n}`.toLowerCase())) return `${base} ${n}`
}

async function store(list: SettingsProfile[], done: string): Promise<void> {
  const before = state.config.settingsProfiles
  state.config.settingsProfiles = list
  try {
    await saveConfig()
    setNotice(done)
  } catch (error) {
    state.config.settingsProfiles = before
    setNotice(error, true)
  }
  views.refreshSettingsViewPreservingFocus()
}

function apply(profile: SettingsProfile): void {
  const settings: Values = {}
  const pinned = new Set(presetOverrides().map(([key]) => key))
  for (const key of state.definitions.keys()) {
    if (!pinned.has(key)) settings[key] = profile.settings[key] ?? 'default'
  }
  applyPreset({ launch: { ...profile.launch }, settings }, profile.name)
  try { localStorage.removeItem('moonshine.pcTuning') } catch { /* session only */ }
  views.refreshSettingsViewPreservingFocus()
}

/** The player's saved sets of settings, under the performance modes. */
export function renderSettingsProfiles(): string {
  const list = profiles()
  const rows = list.map((profile, index) => {
    const current = sameAsNow(profile)
    return `<li class="setprof-row${current ? ' on' : ''}">
      <div class="setprof-copy">
        <strong>${esc(profile.name)}</strong>${current ? ` <span class="mode-badge on">${tx('In use')}</span>` : ''}
        <small>${esc(summary(profile))}</small>
      </div>
      <div class="setprof-actions">
        <button type="button" class="btn sm primary" data-action="setprof-apply" data-index="${index}"${current ? ' disabled' : ''}>${tx('Use these settings')}</button>
        <button type="button" class="btn sm" data-action="setprof-update" data-index="${index}"${current ? ' disabled' : ''}>${tx('Save current settings here')}</button>
        <button type="button" class="btn sm" data-action="setprof-rename" data-index="${index}">${tx('Rename')}</button>
        <button type="button" class="btn sm danger" data-action="setprof-remove" data-index="${index}">${tx('Delete')}</button>
      </div>
    </li>`
  }).join('')
  return `<section class="setprof" aria-labelledby="setprof-heading">
    <div class="setprof-head">
      <div>
        <h3 class="quick-more-title" id="setprof-heading">${tx('Settings profiles')}</h3>
        <p class="quick-hint">${tx('Save every setting as it is now under a name, then switch back to it in one click. For example one set for playing, one for recording, or one for a laptop.')}</p>
      </div>
      <button type="button" class="btn sm primary" data-action="setprof-save"${list.length >= 50 ? ' disabled' : ''}>${tx('Save current settings as a profile…')}</button>
    </div>
    ${list.length ? `<ul class="setprof-list">${rows}</ul>` : `<p class="setprof-empty">${tx('No settings profiles yet. Set things up the way you like, then save them here.')}</p>`}
  </section>`
}

export async function runSettingsProfileAction(name: string, trigger?: HTMLElement): Promise<void> {
  if (state.hardwarePending) return
  const list = profiles()
  const index = Number(trigger?.dataset.index)
  const profile = Number.isInteger(index) ? list[index] : undefined
  if (name === 'setprof-save') {
    const answer = await askProfileName(t('Save current settings'), freeName(t('My settings')), t('Save'), false, true)
    if (!answer) return
    if (list.some(p => p.name.toLowerCase() === answer.name.toLowerCase())) {
      setNotice(t('A settings profile is already named {0}.', answer.name), true)
      return
    }
    await store([...list, capture(answer.name)], t('Saved the current settings as {0}.', answer.name))
  } else if (name === 'setprof-apply' && profile) {
    apply(profile)
    setNotice(t('Now using {0}.', profile.name))
  } else if (name === 'setprof-update' && profile) {
    if (!await confirmAction(t('Replace {0}?', profile.name),
      `<p>${tx('The settings saved in this profile are replaced by the settings as they are now.')}</p>`, t('Replace'))) return
    await store(list.map((p, i) => i === index ? capture(p.name) : p), t('Updated {0}.', profile.name))
  } else if (name === 'setprof-rename' && profile) {
    const answer = await askProfileName(t('Rename settings profile'), profile.name, t('Rename'), false, true)
    if (!answer || answer.name === profile.name) return
    if (list.some((p, i) => i !== index && p.name.toLowerCase() === answer.name.toLowerCase())) {
      setNotice(t('A settings profile is already named {0}.', answer.name), true)
      return
    }
    await store(list.map((p, i) => i === index ? { ...p, name: answer.name } : p), t('Renamed to {0}.', answer.name))
  } else if (name === 'setprof-remove' && profile) {
    if (!await confirmAction(t('Delete the settings profile {0}?', profile.name),
      `<p>${tx('Only the saved profile goes. The settings you are using now stay as they are.')}</p>`, t('Delete'), t('Cancel'), true)) return
    await store(list.filter((_, i) => i !== index), t('Deleted {0}.', profile.name))
  }
}
