// Updates (Settings → About, the update window): lives as long as the window, so a download goes on
// while another section is open. When the installer starts, the app closes by itself.
import { updateCheck, updateFound, updateInstall } from "$lib/ipc/commands";
import { errorCode } from "$lib/ipc/errors";
import { onUpdateProgress } from "$lib/ipc/events";
import type { TranslationKey } from "$lib/i18n/index.svelte";
import type { UpdateInfo, UpdateProgress } from "$lib/ipc/types";
import { isMac } from "$lib/platform";

export function updateErrorKey(e: unknown): TranslationKey {
  const s = String(e ?? "");
  if (s.startsWith("busy: editor")) return "settings.update.error.editor";
  if (s.startsWith("busy: import")) return "settings.update.error.import";
  if (s.startsWith("busy: transcribe")) return "settings.update.error.transcribe";
  if (s.startsWith("failed: signature")) return "settings.update.error.signature";
  return errorCode(e) === "not_found" ? "settings.update.error.none" : "settings.update.error.network";
}

class Updater {
  phase = $state<"idle" | "checking" | "latest" | "found" | "downloading" | "installing">("idle");
  info = $state.raw<UpdateInfo | null>(null);
  progress = $state.raw<UpdateProgress | null>(null);
  error = $state<TranslationKey | null>(null);
  private listening = false;

  readonly working = $derived(this.phase === "downloading" || this.phase === "installing");
  readonly percent = $derived(this.progress && this.progress.total > 0 ? Math.min(100, Math.round((this.progress.received / this.progress.total) * 100)) : 0);

  /** What the daily check has found already. */
  async load(): Promise<void> {
    if (this.phase !== "idle" && this.phase !== "latest") return;
    const info = await updateFound().catch(() => null);
    if (!info || (this.phase !== "idle" && this.phase !== "latest")) return;
    this.info = info;
    this.phase = "found";
    this.error = null;
  }

  async check(): Promise<void> {
    this.phase = "checking";
    this.error = null;
    try {
      this.info = await updateCheck();
      this.phase = this.info ? "found" : "latest";
    } catch (e) {
      this.phase = "idle";
      this.error = updateErrorKey(e);
    }
  }

  /** `true` — nothing more to do here: a Mac went to the download page. Elsewhere success ends the app. */
  async install(): Promise<boolean> {
    if (isMac) {
      this.error = null;
      try {
        await updateInstall();
        return true;
      } catch (e) {
        this.error = updateErrorKey(e);
        return false;
      }
    }
    if (!this.listening) {
      this.listening = true;
      await onUpdateProgress((p) => {
        this.progress = p;
        if (p.total > 0 && p.received >= p.total) this.phase = "installing";
      });
    }
    this.phase = "downloading";
    this.progress = null;
    this.error = null;
    try {
      await updateInstall();
    } catch (e) {
      this.phase = "found";
      this.error = updateErrorKey(e);
    }
    return false;
  }
}

export const updater = new Updater();
