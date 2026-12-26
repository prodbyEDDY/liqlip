// What the live cards show besides the settings themselves: the size of the history, the person's
// own folders and snippets, the version. Asked anew each time a card is on screen; what fails
// keeps its last value, and the card falls back to its sample.
import { appInfo, foldersList, snippetsList, storageStats } from "$lib/ipc/commands";
import type { AppMeta, Snippet, StorageStats } from "$lib/ipc/types";

class Live {
  stats = $state.raw<StorageStats | null>(null);
  folders = $state.raw<string[]>([]);
  snippet = $state.raw<Snippet | null>(null);
  info = $state.raw<AppMeta | null>(null);
  infoFailed = $state(false);

  history = () => void storageStats().then((v) => (this.stats = v), () => {});
  names = () => void foldersList().then((v) => (this.folders = v.slice(0, 3).map((f) => f.name)), () => {});
  phrases = () => void snippetsList("").then((v) => (this.snippet = v.find((s) => s.keyword) ?? v[0] ?? null), () => {});
  version = () => {
    if (this.info) return;
    this.infoFailed = false;
    void appInfo().then((v) => (this.info = v), () => (this.infoFailed = true));
  };
}

export const live = new Live();
