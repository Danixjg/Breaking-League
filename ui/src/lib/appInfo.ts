/** Mirrors `AppInfo` returned by the `app_info` Tauri command (crates/app). */
export interface AppInfo {
  version: string
  data_dragon: string
  champions: number
  rift_items: number
}

/** One-line status shown in the header. */
export function describe(info: AppInfo): string {
  return `Breaking League ${info.version} · Data Dragon ${info.data_dragon} · ${info.champions} champions · ${info.rift_items} items`
}

/** Riot's required legal notice; every screen shows it. */
export const RIOT_NOTICE =
  "Breaking League isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc."
