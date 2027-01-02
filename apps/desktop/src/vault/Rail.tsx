import { Dices, FolderTree, HardDrive, House, Layers, type LucideIcon, Settings, Star, Trash2 } from "lucide-react";

import { Mark } from "../Mark";
import { Panel } from "../ui";

export type Stop = "home" | "all" | "favourites" | "places" | "trash" | "generator" | "backups" | "settings";

const STOPS: Record<Stop, { name: string; icon: LucideIcon; keys?: string }> = {
  home: { name: "Home", icon: House },
  all: { name: "All items", icon: Layers },
  favourites: { name: "Favourites", icon: Star },
  places: { name: "Folders", icon: FolderTree },
  trash: { name: "Trash", icon: Trash2 },
  generator: { name: "Generate", icon: Dices, keys: "Ctrl+G" },
  backups: { name: "Backups", icon: HardDrive },
  settings: { name: "Settings", icon: Settings, keys: "Ctrl+," },
};

/** The narrow strip on the left that leads everywhere. */
export function Rail(
  { current, home, placesOpen, go, alarm }: {
    current: Stop | null;
    /** Only the hub has a first page of its own. */
    home: boolean;
    placesOpen: boolean;
    go: (stop: Stop) => void;
    /** A failed backup shows here too. */
    alarm: boolean;
  },
) {
  return (
    <Panel as="nav" className="rail" aria-label="Vault" data-tauri-drag-region="deep">
      <Mark size={46} />
      <ul>
        {(Object.keys(STOPS) as Stop[]).filter((stop) => home || stop !== "home").map((stop) => {
          const { name, icon: Icon, keys } = STOPS[stop];
          return (
            <li key={stop} className={stop === "generator" ? "apart" : undefined}>
              <button type="button" title={keys} aria-current={current === stop ? "page" : undefined}
                aria-expanded={stop === "places" ? placesOpen : undefined} onClick={() => go(stop)}>
                <Icon size={21} aria-hidden />
                <span>{name}</span>
                {stop === "backups" && alarm && <i className="alarm" role="img" aria-label="Failed" />}
              </button>
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}
