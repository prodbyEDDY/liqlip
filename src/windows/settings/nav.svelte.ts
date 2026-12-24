// Where the settings window is: the open section, the unfolded "Advanced" parts, and the row to
// bring into view after a jump (search, an old section key, "assign another shortcut").
import type { DictTab } from "./dictation/logic";
import type { SectionKey, Target } from "./sections";

class Nav {
  section = $state<SectionKey>("general");
  /** Page of the Dictation section (kept while other sections are open). */
  tab = $state<DictTab>("main");
  /** Open `Fold`s by id; they stay open until the window is closed. */
  folds = $state<Record<string, boolean>>({});
  /** The last jump: SettingsWindow scrolls to it once the section is on the page. */
  spot = $state.raw<Target | null>(null);

  go(target: Target): void {
    this.section = target.section;
    if (target.tab) this.tab = target.tab;
    if (target.fold) this.folds[target.fold] = true;
    this.spot = target.label ? { ...target } : null;
  }
}

export const nav = new Nav();
