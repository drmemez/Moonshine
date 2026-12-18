export type Values = Record<string, string>
export type Language =
  | 'auto'
  | 'ar'
  | 'en'
  | 'zh-CN'
  | 'zh-TW'
  | 'es'
  | 'pt-BR'
  | 'fr'
  | 'de'
  | 'ru'
  | 'it'
  | 'pl'
  | 'tr'
  | 'ja'
  | 'ko'
export type Tab = 'Play' | 'Settings' | 'Saves' | 'Mods' | 'System' | 'Logs'
export type ProcessKind = 'play' | 'shaders' | 'profile'
export type SettingsTab = 'graphics' | 'performance' | 'upscaling' | 'quality' | 'effects' | 'keybinds' | 'controller' | 'game' | 'appearance' | 'app' | 'folders' | 'advanced' | 'experimental'
export type SprintMode = 'click' | 'hold' | 'tap' | 'holda'
export type PromptStyle = 'auto' | 'keys' | 'xbox' | 'playstation'
export type AutoCenterMode = 'auto' | 'off' | 'on'
export type LogFilter = 'all' | 'game' | 'shaders' | 'launcher' | 'problems'
export type PresetId = 'moonlight' | 'moonshine' | 'ember' | 'obsidian' | 'vice' | 'ocean' | 'crimson' | 'aurora' | 'sunset' | 'paper' | 'zinc' | 'chalk' | 'ink'
export type BackendPresetId = 'moonlight' | 'moonshine' | 'ember' | 'obsidian' | 'vice' | 'ocean' | 'crimson' | 'aurora' | 'sunset' | 'paper' | 'zinc' | 'chalk'

export interface Paths {
  gameDir: string
  larpExe: string
  dataDir: string
  cacheDir: string
  bindings: string
  shaderReplace: string
  modsDir: string
}

export interface LaunchOptions {
  console: string
  resolution: string
  skipIntro: boolean
  streamBudget: number | null
  cardBudget: number | null
  keptMipsMb: number | null
  ultimateEdition: boolean
  viceCityPack: boolean
  dlssPreset: string
  dlssInt8: string
  rt: string
  mipBias: number | null
  anisotropy: number
  subrenderWorkers: number
  lazyPipelines: boolean
  prepareMode: 'full' | 'balanced' | 'fast'
  perfOverlay: boolean
  perfOverlayDetail: string
  hidePipelineBanner: boolean
  menuFps: number
  backgroundFps: number
  frameQueue: number
  inputWake: boolean
  antiLag2: boolean
  oneDie: boolean
  amdGlass: 'auto' | 'on' | 'off'
  keepPipelines: 'off' | 'base' | 'all'
  sessionReport: boolean
  autoMinimize: boolean
  gameLanguage: string
  ultrawide: boolean
  disableNativeMods: boolean
  allowTearing: boolean
  vsync: boolean
  asyncCompute: boolean
  weatherFix: boolean
  rainFix: boolean
  gpuCrashDiagnostics: boolean
  dsInput: 'auto' | 'native' | 'sdl'
  dsTriggers: boolean
  dsTriggerStrength: string
  dsLightbar: string
  dsHaptics: boolean
  dstorageCacheGb: number | null
  useMfgUnlocker: boolean
  mfgUnlocker: string
}

export interface Theme {
  preset: string
  colors: Values
}

export type Layout = 'top' | 'sidebar' | 'focus' | 'panel'

export interface Appearance {
  layout: Layout
  density: 'comfortable' | 'compact'
  bannerArt: boolean
  openOn: 'play' | 'last'
}

export interface LinuxOptions {
  runner: 'proton' | 'wine'
  proton: string
  wine: string
  protonPrefix: string
  winePrefix: string
  fsr: string
  gameFile: string
  automatic?: Partial<Record<'gameDir' | 'dataDir' | 'cacheDir', string>>
  pins: Partial<Record<'frame_rate' | 'display_mode' | 'upscaler' | 'upscaler_mode' | 'frame_generation', string>>
}

export interface PlatformFacts {
  updateMode: 'automatic' | 'manual'
  archive: string
  profile: boolean
  agility: boolean
  shortcut: boolean
  requiredChecks: string[]
  actions: string[]
  runtimeDir: string | null
  core: string
  shaderDir: string | null
  dataDir: string
  cacheDir: string
  logs: string
  runnerChoices: LinuxOptions['runner'][]
  defaultPins: LinuxOptions['pins']
  pickers: [string, 'directory' | 'fileOrDirectory' | 'file' | 'exe'][]
  prefixes: [string, string] | null
  importPath: string | null
  keyHints: [string, string][]
  messages: [string, string][]
}

export interface Config {
  linux?: LinuxOptions
  rememberWindowState: boolean
  autoUpdate?: boolean
  themeMigrated?: boolean
  paths: Paths
  launch: LaunchOptions
  theme: Theme
  appearance: Appearance
  language: Language
  settingsProfiles?: SettingsProfile[]
}

export interface SettingsProfile {
  name: string
  launch: Partial<LaunchOptions>
  settings: Values
}

export interface Definition {
  key: string
  label: string
  description: string
  choices: string[]
  defaultDetail: string | null
  advanced: boolean
  launchOnly: boolean
}

export interface Bootstrap {
  platform: PlatformFacts
  startupStatus: import('./api/diagnostics').DiagnosticStatus | null
  firstRun: boolean
  appVersion: string
  systemLanguage: string | null
  config: Config
  configPath: string
  defaultLaunch: LaunchOptions
  singleKeyActions: string[]
  definitions: Definition[]
  notice: string | null
}

export interface UpdateInfo {
  currentVersion: string
  latestVersion: string
  updateAvailable: boolean
  releaseName: string
  releaseUrl: string
  notes: string
  assetUrl: string | null
  assetSize: number | null
  checksumsUrl: string | null
  source?: string
}

export interface UpdateProgress {
  stage: string
  message: string
  bytes: number
  total: number | null
}

export type Controller = { name: string; family: 'playstation' | 'xbox' | 'other'; bluetooth: boolean }

export interface Hardware {
  arch: 'turing' | 'ampere' | 'ada' | 'blackwell' | 'rdna2' | 'rdna3' | 'rdna4' | 'arc' | 'unknown'
  gpu: string | null
  vendorId: number | null
  vramBytes: number | null
  logicalCores: number
  os: string
  /** The system reports a battery (a laptop or handheld). */
  battery?: boolean
  /** The main display's current width and height. */
  display?: [number, number]
  /** The main display's current refresh rate, where Windows reports one. */
  refreshHz?: number
}

export interface ProcessStatus {
  kind: ProcessKind
  active: boolean
  message: string
  done: number | null
  total: number | null
  failed: boolean
  cancelled: boolean
  startupError: 'agility' | 'gameBuild' | 'enhancedBarriers' | { d3d12: number } | null
}

export interface LogLine {
  source: string
  text: string
}

export interface Package {
  id: string
  title: string
  detail: string
  folder: string
  status: 'Verified' | 'Installed' | 'Missing'
  missing: string[]
  mismatched: string[]
}

export interface RuntimeProgress {
  id: string
  message: string
  bytes: number
  total: number | null
}

export interface PathCheckState {
  version?: string
  state: 'ok' | 'missing' | 'optional' | 'error'
  detail: string
}

export interface LiveTelemetry {
  startedAt: number | null
  fps: number | null
  frameMs: number | null
  hasIntervalTotal?: boolean
  highRate?: 'kept' | 'held'
}

export interface Bindings {
  /** bindings.ini `Enabled`; false when the user turned Moonshine's mouse & keyboard off (e.g. for TrueKeys). Not editable in the UI, only round-tripped. */
  enabled: boolean
  sensitivity: number
  nativeAim: boolean
  aimSensitivity: number
  invertY: boolean
  menuMouse: boolean
  prompts: PromptStyle
  keyboardDriving: boolean
  vehicleAutoCenter: AutoCenterMode
  nativeActions: boolean
  autoPadLayout: boolean
  menuTabKeys: boolean
  wheelWeaponSwitch: boolean
  /** Hold the left mouse button in a vehicle to steer or fly with the mouse. */
  mouseSteering: boolean
  /** bindings.ini `LayoutVersion`; files of an older layout move to GTA V's keys once. Round-tripped only. */
  layoutVersion: number
  sprintMode: SprintMode
  keys: Record<string, string[]>
}

export interface BindingsPayload {
  source: { path: string; digest: string | null }
  bindings: Bindings | null
  error: string | null
}

export interface SetupCheck {
  id: string
  title: string
  status: 'ok' | 'warn' | 'bad' | 'info'
  detail: string
  fix?: string | null
  admin: boolean
  reboot: boolean
  /** The fix downloads this version again and reinstalls it. */
  reinstall?: boolean
}

export interface SaveSource {
  dataDir: string
  label: string
  slots: number
  newest: number
}

/** Late frames by the measured wait that covered their extra time (`session.rs`). */
export interface SessionCauses {
  pipelines: number
  gpu: number
  translation: number
  game: number
}

/** The last Play session, read back from its frame log. */
export interface SessionReport {
  endedMs: number
  seconds: number
  frames: number
  avgFps: number
  lowFps: number
  medianMs: number
  capped: number
  late: number
  causes: SessionCauses
  minutes: number[]
  playKnown: boolean
  gpu?: GpuReadings
}

export interface GpuReadings {
  avgWatts: number | null
  maxWatts: number | null
  avgCelsius: number | null
  maxCelsius: number | null
}
