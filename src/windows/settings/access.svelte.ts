// What macOS allows Liqlip (`mac_permissions`, docs/macos.md §3). macOS sends no event when a
// switch is flipped in System Settings, so while a row is on the screen the answer is asked for
// every second. On Windows the first answer is `null`: nothing is shown and nobody asks again.
import { macPermissions } from "$lib/ipc/commands";
import type { MacPermission, MacPermissions } from "$lib/ipc/types";

const EVERY_MS = 1000;

class Access {
  value = $state<MacPermissions | null>(null);
  #watchers = 0;
  #timer: ReturnType<typeof setInterval> | undefined;

  async refresh(): Promise<void> {
    try {
      this.value = await macPermissions();
    } catch {
      /* the last answer stays */
    }
  }

  /** From an `$effect`; returns the disposer. */
  watch(): () => void {
    void this.refresh();
    if (this.#watchers++ === 0) this.#timer = setInterval(() => void (document.hidden || !this.value || this.refresh()), EVERY_MS);
    return () => {
      if (--this.#watchers === 0) clearInterval(this.#timer);
    };
  }

  allowed(p: MacPermission): boolean {
    const v = this.value;
    if (!v) return true;
    return p === "microphone" ? v.microphone === "granted" : v[p];
  }
}

export const access = new Access();
