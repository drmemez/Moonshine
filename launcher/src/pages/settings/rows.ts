import { renderPins } from '../../runner-settings'
import {
  advancedEngineFields, advancedGroup, advancedGroups, advancedOverrideFields, performanceGroups,
  appTabLaunchFields, gameTabLaunchFields, gameTabPathKeys, icons,
} from '../../controls'
import { LAUNCHER_LANGUAGES, t } from '../../i18n'
import {
  PALETTE_PRESETS, detectActivePreset, getPreset, hasCustomTokenOverrides, resolveEffectiveTokens,
} from '../../palette'
import { isNvidiaGpu, renderFieldByKey, renderPathSettingRow, tx } from '../../render'
import { renderLayoutRows } from '../../appearance'
import { renderControllers } from '../../controllers'
import { renderMotionControl } from '../../motion'
import { renderPadNavControl } from '../../padnav'
import { renderUiScaleControl } from '../../scale'
import { state } from '../../state'
import { esc, renderSwitch } from '../../ui'
import { renderKeybindsTab } from '../keybinds'
import { renderLauncherRows } from '../settings-launcher-rows'
import { renderDlssRuntimeCallouts, renderLabPreset, renderUpscalingPreset } from './presets'
import type { Section } from './sections'

function renderAppearanceSection(): string {
  const active = detectActivePreset(state.config.theme)
  const custom = hasCustomTokenOverrides(state.config.theme)
  const preset = getPreset(active)
  const resolved = resolveEffectiveTokens(state.config.theme)
  const chips = PALETTE_PRESETS.map(p => {
    const pressed = p.id === active && !custom
    return `<button type="button" class="theme-chip" data-preset="${p.id}" aria-pressed="${pressed}" title="${tx(p.tagline)}">
      <span class="theme-chip-dots" aria-hidden="true">
        <span style="background:${p.tokens.bg}"></span>
        <span style="background:${p.tokens.surface}"></span>
        <span style="background:${p.tokens.accent}"></span>
      </span>
      <span>${tx(p.name)}</span>
    </button>`
  }).join('')

  return `
    <div class="adv-section">
      <div class="flat-rows">
        ${renderLayoutRows()}
        <div class="setting-row" data-row-key="theme">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">${esc(t('Color Theme'))}</span>
            </div>
            <p class="setting-desc">${esc(t('Changes colors in Moonshine and the game overlays.'))}</p>
          </div>
          <div class="setting-control-cell">
            <div class="theme-presets-inline" role="group" aria-label="${tx('Color Theme')}">${chips}</div>
          </div>
        </div>
        <div class="setting-row" data-row-key="palette">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">${esc(t('Palette Studio'))}</span>
            </div>
            <p class="setting-desc">${esc(t('Choose your own color for any part of the theme.'))}</p>
          </div>
          <div class="setting-control-cell">
            <button type="button" class="palette-trigger" id="palette-trigger"
              data-action="open-palette" aria-haspopup="dialog" aria-expanded="${state.paletteOpen}" aria-controls="palette-drawer">
              <span class="swatch-trio" id="palette-trigger-swatches" aria-hidden="true">
                ${[resolved.bg, resolved.surface, resolved.accent].map(c => `<span class="swatch-dot" style="background:${c}"></span>`).join('')}
              </span>
              <span id="palette-trigger-name">${esc(custom ? t('{0} (Custom)', t(preset.name)) : t(preset.name))}</span>
            </button>
          </div>
        </div>
        <div class="setting-row" data-row-key="uiScale">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">${esc(t('Interface size'))}</span>
            </div>
            <p class="setting-desc">${esc(t('Makes everything in Moonshine larger or smaller.'))}</p>
          </div>
          <div class="setting-control-cell">${renderUiScaleControl()}</div>
        </div>
        <div class="setting-row" data-row-key="motion">
          <div class="setting-info">
            <div class="setting-label-row">
              <span class="setting-label">${esc(t('Animations'))}</span>
            </div>
            <p class="setting-desc">${esc(t('System follows the Animation effects switch in Windows settings.'))}</p>
          </div>
          <div class="setting-control-cell">${renderMotionControl()}</div>
        </div>
      </div>
    </div>`
}

function gameRows(): string {
  return `<div class="flat-rows">
      ${gameTabLaunchFields.map(renderFieldByKey).join('')}
      <div class="setting-row" data-row-key="importSaves">
        <div class="setting-info">
          <span class="setting-label">${tx('Saves')}</span>
          <p class="setting-desc">${tx('Bring in saves from another install, or back up the ones you have.')}</p>
        </div>
        <div class="setting-control-cell">
          <button type="button" class="btn sm" data-tab="Saves">
            ${icons.folder}<span>${tx('Import saves')}</span>
          </button>
        </div>
      </div>
    </div>`
}

function appRows(): string {
  const currentLang = state.config.language
  const langSelectHtml = `
    <div class="select-wrap">
      <select id="launcher-language" class="select-native" data-launcher-language="1">
        ${LAUNCHER_LANGUAGES.map(([code, label]) => `<option value="${esc(code)}"${currentLang === code ? ' selected' : ''}>${esc(code === 'auto' ? t(label) : label)}</option>`).join('')}
      </select>
      <span class="select-chevron">${icons.chevron}</span>
    </div>`

  return `
    <div class="flat-rows">
      <div class="setting-row" data-row-key="language">
        <div class="setting-info">
          <div class="setting-label-row">
            <label class="setting-label" for="launcher-language">${esc(t('App Language'))}</label>
          </div>
          <p class="setting-desc">${esc(t('The language of Moonshine. The game has its own Game Language setting.'))}</p>
        </div>
        <div class="setting-control-cell wide">${langSelectHtml}</div>
      </div>
      <div class="setting-row" data-row-key="padNav">
        <div class="setting-info">
          <div class="setting-label-row">
            <span class="setting-label">${esc(t('Controller navigation'))}</span>
          </div>
          <p class="setting-desc">${esc(t('The d-pad or left stick moves, A selects, B goes back, LB and RB switch pages, LT and RT switch sections in Settings and the save editor. Left and right change sliders, lists and numbers. Menu starts the game, Y hides the button help.'))}</p>
        </div>
        <div class="setting-control-cell">${renderPadNavControl()}</div>
      </div>
      <div class="setting-row" data-row-key="version">
        <div class="setting-info">
          <span class="setting-label">${tx('Moonshine version')}</span>
          <p class="setting-desc">${tx('Installed v{0}', state.boot.appVersion)}</p>
        </div>
        <div class="setting-control-cell shortcut-actions">
          ${state.boot?.platform?.updateMode === 'manual'
            ? `<button type="button" class="btn sm" data-action="open-link" data-link="releases">${icons.download}${tx('Open releases')}</button>`
            : `<button type="button" class="btn sm" data-action="check-update">
            ${icons.refresh}<span>${tx('Check for updates')}</span>
          </button>
          <button type="button" class="btn sm ghost" data-action="previous-versions">
            ${icons.revert}<span>${tx('Other versions')}</span>
          </button>`}
        </div>
      </div>
      ${state.boot?.platform?.updateMode === 'manual' ? '' : `<div class="setting-row" data-row-key="autoUpdate">
        <div class="setting-info">
          <label class="setting-label" for="launcher-autoUpdate">${tx('Automatic updates')}</label>
          <p class="setting-desc">${tx('Checks GitHub when Moonshine opens and installs a newer version before you play. Your saves are backed up first. When off, nothing is checked until you ask.')}</p>
        </div>
        <div class="setting-control-cell">${renderSwitch('launcher', 'autoUpdate', 'Automatic updates', state.config.autoUpdate !== false)}</div>
      </div>`}
      ${renderLauncherRows()}
      ${appTabLaunchFields.map(renderFieldByKey).join('')}
      ${state.boot?.platform?.runnerChoices.length ? renderPins() : ''}
    </div>`
}

function folderRows(): string {
  return `<div class="flat-rows">
      ${gameTabPathKeys.map(renderPathSettingRow).join('')}
      ${state.boot?.platform?.profile !== false && isNvidiaGpu() ? `<div class="setting-row" data-row-key="driverProfile">
        <div class="setting-info">
          <div class="setting-label-row">
            <span class="setting-label">${tx('NVIDIA Driver Shader Profile')}</span>
          </div>
          <p class="setting-desc">${tx('Changes NVIDIA driver settings. May ask for administrator approval.')}</p>
        </div>
        <div class="setting-control-cell">
          <button type="button" class="btn sm" data-process="profile">${icons.spark}<span>${tx('Apply NV Profile')}</span></button>
        </div>
      </div>` : ''}
    </div>`
}

function fields(keys: string[]): string {
  return `<div class="flat-rows">${keys.map(renderFieldByKey).join('')}</div>`
}

// Splits a tab into titled groups; keys left out of every group still show, last.
function groups(keys: string[], parts: [string, string[]][]): string {
  const placed = new Set(parts.flatMap(([, list]) => list))
  const rest = keys.filter(key => !placed.has(key))
  return parts.map(([label, list]) => {
    const shown = list.filter(key => keys.includes(key))
    return shown.length ? group(label, fields(shown)) : ''
  }).join('') + (rest.length ? group('More', fields(rest)) : '')
}

function group(label: string, contents: string): string {
  return `<div class="adv-section"><h3 class="adv-section-title">${tx(label)}</h3>${contents}</div>`
}

export function renderSection(section: Section, filtering: boolean): string {
  switch (section.id) {
    case 'performance':
      return performanceGroups.map(({ label, keys }) => group(label, fields(keys))).join('')
    case 'graphics':
      return groups(section.keys, [
        ['Screen', ['console', 'display_mode', 'resolution', 'ultrawide', 'gamma']],
        ['HDR', ['hdr', 'hdr_peak_brightness', 'hdr_black_level', 'hdr_brightness', 'hdr_paper_white']],
      ])
    case 'upscaling':
      return (filtering ? '' : renderDlssRuntimeCallouts() + group('One-click setups',
        `<p class="setting-desc group-desc">${tx('Each button sets several rows below at once. Nothing else changes, and you can adjust any row afterwards.')}</p>` +
        renderUpscalingPreset() + renderLabPreset())) +
        groups(section.keys, [
          ['Upscaling', ['upscaler', 'upscaler_mode', 'upscaler_sharpening']],
          ['NVIDIA extras', ['ray_reconstruction', 'neural_rendering', 'neural_rendering_scale']],
          ['Frame generation', ['frame_generation', 'frame_generator', 'useMfgUnlocker']],
          ['Frame warp', ['frame_warp', 'frame_warp_reach']],
        ])
    case 'quality':
      return groups(section.keys, [
        ['Detail', ['texture_detail', 'anisotropy', 'draw_scale']],
        ['City population', ['crowd_density', 'traffic_density']],
      ])
    case 'effects':
      return groups(section.keys, [
        ['Screen effects', ['motion_blur', 'depth_of_field', 'vignette', 'aim_vignette', 'dark_edges', 'heat_haze']],
        ['Camera', ['first_person', 'first_person_fov']],
      ])
    case 'controller':
      return (filtering ? '' : renderControllers()) + fields(section.keys)
    case 'keybinds':
      return renderKeybindsTab()
    case 'game':
      return gameRows()
    case 'appearance':
      return renderAppearanceSection()
    case 'app':
      return appRows()
    case 'folders':
      return folderRows()
    case 'advanced':
      return `${filtering ? '' : `<button type="button" class="btn sm ghost reload-ini" data-action="reload-settings"
          title="${tx('Reload settings.ini from disk')}">${icons.refresh}<span>${tx('Reload INI')}</span></button>`}
        ${group('DLSS and performance', fields(advancedEngineFields))}
        ${group('Overrides & Entitlements', fields(advancedOverrideFields) + renderPathSettingRow('shaderReplace'))}`
    case 'experimental':
      return `<div class="experimental-warning" role="note">
          <strong>${tx('Untested engine settings')}</strong>
          ${tx('Untested on PC. May cause rendering errors.')}
        </div>` + advancedGroups.map(label => {
          const keys = section.keys.filter(key => advancedGroup(state.definitions.get(key)!) === label)
          return keys.length ? group(label, fields(keys)) : ''
        }).join('')
    default:
      return fields(section.keys)
  }
}
