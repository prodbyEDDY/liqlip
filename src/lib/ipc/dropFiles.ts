// Files dropped on a page. HTML gives their contents, not their paths; WebView2 hands the `File`
// objects to the native side, which sees the paths (`src-tauri/src/transcribe/drop.rs`).
// WKWebView has no such way: there the native side looks at what was dragged (`mac/media.rs`).
// https://learn.microsoft.com/microsoft-edge/webview2/reference/javascript/webview
import { isMac } from "$lib/platform";
import { transcribeDrop } from "./commands";
import { isTauri } from "./runtime";

interface HostWebView {
  postMessageWithAdditionalObjects?(message: unknown, objects: ArrayLike<unknown>): void;
}

const host = (): HostWebView | undefined => (window as { chrome?: { webview?: HostWebView } }).chrome?.webview;

/** This webview can pass files on. */
export function canDropFiles(): boolean {
  return !isTauri() || isMac || typeof host()?.postMessageWithAdditionalObjects === "function";
}

/** Adds the files to the queue of `transcribe`. */
export async function transcribeDropped(files: FileList): Promise<void> {
  if (isTauri() && isMac) await transcribeDrop();
  else if (isTauri()) host()?.postMessageWithAdditionalObjects?.({ liqlip: "transcribe" }, files);
  else if (!__TAURI_BUILD__) (await import("./mock/transcribe")).mockAdd(Array.from(files, (f) => f.name));
}
