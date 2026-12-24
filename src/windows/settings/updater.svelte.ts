// Updates (Settings → About): lives as long as the window, so a download goes on while another
// section is open. When the installer starts, the app closes by itself.
import { updateCheck, updateInstall } from "$lib/ipc/commands";
import { errorCode } from "$lib/ipc/errors";
import { onUpdateProgress } from "$lib/ipc/events";
import type { TranslationKey } from "$lib/i18n/index.svelte";
import type { UpdateInfo, UpdateProgress } from "$lib/ipc/types";

export function updateErrorKey(e: unknown): TranslationKey {
  const s = String(e ?? "");
  if (s.startsWith("busy: editor")) return "settings.update.error.editor";
  if (s.startsWith("busy: import")) return "settings.update.error.import";
  if (s.startsWith("failed: signature")) return "settings.update.error.signature";
  return errorCode(e) === "not_found" ? "settings.update.error.none" : "settings.update.error.network";
}

class Updater {
  phase = $state<"idle" | "checking" | "latest" | "found" | "downloading" | "installing">("idle");
  info = $state.raw<UpdateInfo | null>(null);
  progress = $state.raw<UpdateProgress | null>(null);
  error = $state<TranslationKey | null>(null);
  private listening = false;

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

  async install(): Promise<void> {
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
  }
}

export const updater = new Updater();
