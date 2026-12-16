import type { Config } from './types'

// One start after a crash with what this build added, and native mods if
// any are on, switched off. The saved config is not touched. Mods are part
// of the pipeline store's identity, so they are left alone when none load.
export function safeStartConfig(config: Config, modsOn: boolean): Config {
  return {
    ...config,
    launch: {
      ...config.launch,
      disableNativeMods: config.launch.disableNativeMods || modsOn,
      useMfgUnlocker: false,
      anisotropy: 0,
      inputWake: false,
      antiLag2: false,
      oneDie: false,
      frameQueue: 0,
    },
  }
}
