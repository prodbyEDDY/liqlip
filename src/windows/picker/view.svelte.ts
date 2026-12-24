// Viewport of the card grid: the scroller's size and offset (written by `Grid.svelte`), the
// geometry derived from the feed, and the scroll helpers keyboard navigation uses.
import { feed } from "./feed.svelte";
import { geometry, onScreen, scrollFor, type Geometry } from "./layout";

/** Horizontal padding of the vertical scroller (`.list-wrap`): the panel padding on the left;
 *  on the right the 12 px scrollbar gutter (`scrollbar-gutter: stable`, outside clientWidth)
 *  plays the same role, so cards sit 12 px from both panel edges. */
const PAD_X = 12;
/** Vertical padding of the scroller (4 px top for the hover lift + 8 px bottom for shadows). */
const PAD_Y = 12;
/** The scroller's edge fades (`--fade` in Grid.svelte): a card under the cursor stays out of them. */
const FADE_X = 28;
const FADE_Y = 16;

class GridView {
  el = $state<HTMLElement | null>(null);
  width = $state(0);
  height = $state(0);
  offset = $state(0);
  horizontal = $state(false);
  /** Leading inset of the strip (= the panel's side padding): the first card lines up with
   *  the pills, then scrolls away so cards meet the panel edge flush (Liquid Tools
   *  `.list--row`). */
  stripLead = $state(14);
  /** When the keyboard last scrolled (`reveal`): the landmark then follows the card, not the top. */
  revealedAt = 0;

  /** Geometry of the records on screen. */
  geometry: Geometry = $derived(geometry(feed.count, this.width, this.height, this.horizontal));
  /** Viewport length along the scroll axis. */
  extent = $derived(this.horizontal ? this.width : this.height);
  /** Content inset before the first tile along the scroll axis. */
  lead = $derived(this.horizontal ? this.stripLead : 0);

  measure(): void {
    const el = this.el;
    if (!el) return;
    this.width = Math.max(80, el.clientWidth - (this.horizontal ? 0 : PAD_X));
    this.height = Math.max(0, el.clientHeight - PAD_Y);
    this.offset = this.horizontal ? el.scrollLeft : el.scrollTop;
  }

  /** Update only the scroll offset on scroll events (avoids reading clientWidth/clientHeight
   *  and forcing synchronous layout reflow on every scroll tick; ResizeObserver keeps size fresh). */
  syncScroll(): void {
    const el = this.el;
    if (!el) return;
    this.offset = this.horizontal ? el.scrollLeft : el.scrollTop;
  }

  /** Bring card `index` fully into view (instant — keyboard navigation must feel immediate). */
  reveal(index: number): void {
    const el = this.el;
    if (!el || index < 0) return;
    const inset = this.horizontal ? FADE_X : FADE_Y;
    const next = scrollFor(this.geometry, index, this.offset - this.lead, this.extent, inset) + (this.horizontal ? this.lead : 0);
    if (Math.abs(next - this.offset) < 1) return;
    this.revealedAt = performance.now();
    if (this.horizontal) el.scrollLeft = next;
    else el.scrollTop = next;
    // As far as the content goes: the last card has nothing after it to make room for.
    this.offset = this.horizontal ? el.scrollLeft : el.scrollTop;
  }

  scrollToStart(): void {
    const el = this.el;
    if (!el) return;
    el.scrollTo({ top: 0, left: 0 });
    this.offset = 0;
  }

  /** The first nine cards on screen, in order (Ctrl+1…9). */
  onScreen(): number[] {
    return onScreen(this.geometry, this.offset - this.lead, this.extent, 9);
  }

  /** Scrolled away from the newest records (live updates then wait behind a plaque). */
  get scrolled(): boolean {
    return this.offset > 80;
  }
}

export const view = new GridView();
