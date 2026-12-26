// Where the settings window is: the open page, the unfolded parts, the row to bring into view
// after a jump (search, an old section key), and the way back from a link between pages.
import type { Snippet } from "svelte";
import { sectionTitleKey, type SectionKey, type Target } from "./sections";

class Nav {
  section = $state<SectionKey>("home");
  /** What is typed into the search: the sidebar lists the places, "All settings" keeps their cards. */
  query = $state("");
  /** The pressed card (viewport): the head of the page grows out of it (`home/Hero`). */
  grow: DOMRect | null = null;
  /** Open `Fold`s by id; they stay open until the window is closed. */
  folds = $state<Record<string, boolean>>({});
  /** The last jump: SettingsWindow scrolls to it once the page is there. */
  spot = $state.raw<Target | null>(null);
  /** The page a link was followed from ("‹" beside the title, Alt+←). */
  from = $state.raw<{ section: SectionKey; scroll: number } | null>(null);
  /** Scroll position to restore after `back()`. */
  restore = 0;
  /** What the open page puts at the right end of the title line. */
  tools = $state.raw<Snippet | null>(null);

  go(target: Target): void {
    if (target.section !== this.section) this.from = null;
    this.open(target);
  }

  /** From a card of "All settings". */
  enter(section: SectionKey, card: DOMRect): void {
    this.go({ section, label: sectionTitleKey(section) });
    this.grow = card;
  }

  /** A link inside a page: like `go`, and it can be undone with `back()`. The pressed link is gone
   *  with its page, so without a `label` the title of the new page takes the focus. */
  follow(target: Target): void {
    const from = { section: this.section, scroll: document.querySelector("main")?.scrollTop ?? 0 };
    this.open({ label: sectionTitleKey(target.section), ...target });
    this.from = from;
  }

  back(): void {
    const from = this.from;
    if (!from) return;
    this.from = null;
    this.restore = from.scroll;
    this.open({ section: from.section });
  }

  private open(target: Target): void {
    if (target.section !== this.section) this.grow = null;
    this.section = target.section;
    if (target.fold) this.folds[target.fold] = true;
    this.spot = target.label ? { ...target } : null;
  }
}

export const nav = new Nav();
