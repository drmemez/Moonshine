import {
  advancedEngineFields, advancedOverrideFields, appTabLaunchFields, dualsenseFields, gameTabLaunchFields, stickFields,
  gameTabPathKeys, graphicsTabFields, keybindGroups, performanceTabFields, postfxFields, settingsTabs, upscalingTabFields, worldFields,
} from '../../controls'
import type { Definition, SettingsTab } from '../../types'
import { bindingDefaults } from './bindings'

export type Section = { id: SettingsTab; label: string; keys: string[] }

export function settingsSections(definitions: Iterable<Definition>, overrides: readonly string[] = []): Section[] {
  const sections: Record<SettingsTab, string[]> = {
    graphics: graphicsTabFields,
    performance: performanceTabFields,
    upscaling: upscalingTabFields,
    quality: worldFields,
    effects: postfxFields,
    keybinds: [...Object.keys(bindingDefaults), ...keybindGroups.flatMap(group => group.actions.map(action => action.key))],
    controller: [...stickFields, ...dualsenseFields],
    game: [...gameTabLaunchFields, 'importSaves'],
    appearance: ['layout', 'density', 'bannerArt', 'openOn', 'theme', 'palette', 'uiScale', 'motion'],
    app: ['language', 'padNav', 'version', 'autoUpdate', 'rememberWindowState', 'desktopShortcut', ...appTabLaunchFields, 'settingsFile', 'savedProfiles', ...overrides.map(id => 'runner-' + id)],
    folders: [...gameTabPathKeys, 'driverProfile'],
    advanced: [...advancedEngineFields, ...advancedOverrideFields, 'shaderReplace'],
    experimental: [...definitions].filter(def => def.advanced).map(def => def.key),
  }
  return settingsTabs.map(tab => ({ ...tab, keys: sections[tab.id] }))
}

// Only When::Start settings must wait for another launch. When::Reset
// settings can also take effect when the game recreates its renderer.
export const startOnly = new Set([
  'resolution', 'hdr', 'depth_of_field', 'vignette', 'aim_vignette', 'dark_edges',
  'heat_haze', 'reflection_quality', 'prompts',
])
