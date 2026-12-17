import { icons } from './controls'
import { t } from './i18n'
import { esc, renderSwitch } from './ui'

type ModFile = { name: string; enabled: boolean; conflict: boolean }
type NativeMod = ModFile & { path: string; folder: string; shadowed: boolean; viaViceHook: boolean }
type Vise = {
  enabled: boolean; canToggle: boolean; pluginsDir: string; scriptsDir: string
  watch: boolean; plugins: ModFile[]; scripts: ModFile[]
}
export interface ModList {
  folders: { path: string; exists: boolean; default: boolean; fromEnv: boolean }[]
  mods: NativeMod[]
  noMods: boolean
  warnings: string[]
  vise: Vise | null
}

// Each row is bound to the exact file shown. A rescan or reordering never
// retargets a click to another file at the same position.
export type ModChange =
  | { kind: 'native' | 'vise' }
  | { kind: 'file'; path: string }
  | { kind: 'plugin' | 'script'; name: string }

export function renderMods(list: ModList | undefined, extra: string, nativeOff: boolean, busy: boolean) {
  const refresh = `<button class="btn sm" id="mods-refresh" data-action="mods-refresh">${icons.refresh}${esc(t('Refresh'))}</button>`
  if (!list) return `<div class="mod-head">${refresh}</div>`
  const add = list.folders.some(dir => dir.default)
    ? `<button class="btn sm primary" id="mods-add" data-action="mods-add" ${busy ? 'disabled' : ''}>${esc(t('Add mod'))}</button>`
    : ''
  function folder(kind: string, path: string, title: string) {
    return `<div class="mod-folder">
      <div><strong>${esc(title)}</strong><bdi class="mod-path" dir="ltr">${esc(path)}</bdi></div>
      <button class="btn sm" data-action="mods-open" data-folder="${kind}" id="mods-open-${kind}">${icons.folder}${esc(t('Open folder'))}</button>
    </div>`
  }
  function row(label: string, change: ModChange, checked: boolean, note = '', locked = false) {
    const key = encodeURIComponent(JSON.stringify(change))
    return `<label class="mod-row"><span><bdi>${esc(label)}</bdi>${note ? `<small>${esc(note)}</small>` : ''}</span>
      ${renderSwitch('mod', key, label, checked, busy || locked)}</label>`
  }
  const disabled = nativeOff || list.noMods
  const paused = t('Inactive')
  const conflict = t('File conflict')
  const native = list.folders.map(dir => {
    const kind = dir.default ? 'default' : 'extra'
    const title = dir.fromEnv ? 'LARP_MODS_DIR' : dir.default ? t('Mods folder') : t('Extra mods folder')
    const files = list.mods.filter(file => file.folder === dir.path)
    return folder(kind, dir.path, title) + files.map(file => {
      const note = file.conflict ? conflict : file.shadowed ? t('Duplicate name') : disabled ? paused : file.viaViceHook ? 'ViceHook' : ''
      return row(file.name, { kind: 'file', path: file.path }, file.enabled, note, file.conflict)
    }).join('')
  }).join('')
  const vise = list.vise
  function group(kind: 'plugin' | 'script', path: string, files: ModFile[]) {
    const title = kind === 'plugin' ? t('Plugins') : t('Scripts')
    const inactive = !vise?.enabled || (kind === 'script' &&
      !vise.plugins.some(file => file.enabled && file.name.toLowerCase() === 'vise-luau.asi'))
    return folder(kind + 's', path, title) + files.map(file =>
      row(file.name, { kind, name: file.name }, file.enabled, file.conflict ? conflict : inactive ? paused : '', file.conflict),
    ).join('')
  }
  const heading = (title: string, detail: string, count?: number) => `<div class="mod-section-head">
      <h2 class="mod-section-title">${esc(title)}${count ? ` <span class="runtime-tag">${count}</span>` : ''}</h2>
      <p class="setting-desc">${esc(detail)}</p>
    </div>`
  const visePanel = vise ? `
    <section class="card">
      ${heading(t('VISE'), t('The script loader and its plugins and scripts.'))}
      ${row('VISE', { kind: 'vise' }, vise.enabled, vise.canToggle ? '' : t('Check the VISE installation.'), !vise.canToggle)}
      ${group('plugin', vise.pluginsDir, vise.plugins)}
      ${group('script', vise.scriptsDir, vise.scripts)}
      ${vise.scripts.length ? `<p class="setting-desc">${esc(t('Scripts require vise-luau.asi.'))} ${vise.watch ? '' : esc(t('Live reload is off.'))}</p>` : ''}
    </section>` : ''
  const guide = `<details class="mod-guide"${list.mods.length || vise ? '' : ' open'}>
      <summary>${esc(t('How to install a mod'))}</summary>
      <ol>
        <li>${esc(t('Download the mod. PortWatch\u2019s mod list shows which ports each mod is tested on.'))}</li>
        <li>${esc(t('Click Add mod and pick its .zip, .dll or .asi. Moonshine copies it into the mods folder with its own folders, and leaves installers and readme files out.'))}</li>
        <li>${esc(t('Start the game. Logs shows each mod that loaded, and why one did not.'))}</li>
      </ol>
      <p class="setting-desc">${esc(t('A mod with its own installer, such as VISE or a multiplayer client: run that installer and point it at Moonshine\u2019s folder, the one that holds the mods folder.'))}
        ${esc(t('Switch a mod off here to keep its file without loading it.'))}</p>
      <button type="button" class="btn sm" data-action="open-link" data-link="mods-list">${esc(t('Open the PortWatch mod list'))}</button>
    </details>`
  return `<div class="mods-page">
    <div class="mod-head mod-toolbar"><p class="setting-desc">${esc(t('Only add mods you trust. Add mod takes a .dll, .asi or .zip; you can also copy files into the mods folder.'))}</p>
      <div class="mod-buttons">${add}${refresh}<button class="btn sm" data-tab="Logs">${esc(t('Logs'))}</button></div></div>
    ${busy ? `<p class="callout" role="status">${esc(t('Stop the current operation before changing mods.'))}</p>` : ''}
    ${list.warnings.length ? `<details class="mod-warning"><summary>${esc(t('Check your mod folders.'))}</summary>
      ${list.warnings.map(warning => `<bdi class="mod-path">${esc(warning)}</bdi>`).join('')}</details>` : ''}
    <section class="card">
      ${heading(t('Installed mods'), t('Switch a mod off to keep its file without loading it. Changes apply the next time the game starts.'), list.mods.length)}
      ${row(t('Native mods'), { kind: 'native' }, !disabled, list.noMods ? 'LARP_NO_MODS=1' : '', list.noMods)}
      ${native || `<p class="setting-desc">${esc(t('Check the game folder and Moonshine core in Settings → Folders.'))}</p>`}
      ${list.mods.length === 0 ? `<p class="setting-desc">${esc(t('No native mods found.'))}</p>` : ''}
    </section>
    ${visePanel}
    <section class="card">
      ${heading(t('Folders'), t('Where Moonshine looks for mods.'))}
      <div class="mod-head">
        <div><strong>${esc(t('Extra mods folder'))}</strong>
          <p class="setting-desc">${esc(t('Optional. Mods here load first.'))}</p>
          ${extra && !list.folders.some(f => f.path === extra) ? `<bdi class="mod-path" dir="ltr">${esc(extra)}</bdi>` : ''}
        </div>
        <div class="mod-buttons">
          ${extra ? `<button id="mods-clear" class="btn sm" data-action="mods-clear" ${busy ? 'disabled' : ''}>${esc(t('Clear'))}</button>` : ''}
          <button id="mods-browse" class="btn sm" data-action="mods-browse" ${busy ? 'disabled' : ''}>${esc(t('Browse'))}</button>
        </div>
      </div>
    </section>
    ${guide}
    <p class="setting-desc">${esc(t('Check Logs for mods that failed to load.'))}</p>
  </div>`
}
