// The screenshot session of the demo. Takes the place of the app's mock (src/lib/ipc/mock/shots.ts):
// the same commands and events, but the frozen screen is the desktop drawn by tools/desk.html.
import { parseFrameBody } from "$lib/ipc/frame";
import { mockEmit, rng } from "$lib/ipc/mock/bus";
import { db, toClip } from "$lib/ipc/mock/clips";
import { makeClip } from "$lib/ipc/mock/seed";
import { shotsHandlers as app } from "$lib/ipc/mock/shots";
import type { Rect, RecordRequest, RecordState, ShotAdded, ShotCommit, ShotEnd, ShotSession } from "$lib/ipc/types";
import largeEn from "../media/desk-large-en.webp";
import largeRu from "../media/desk-large-ru.webp";
import smallEn from "../media/desk-small-en.webp";
import smallRu from "../media/desk-small-ru.webp";
import windows from "./desk.json";
import { setStill } from "./still";
import { lang, small } from "./act";

export const DESK = small ? { en: smallEn, ru: smallRu }[lang] : { en: largeEn, ru: largeRu }[lang];
/** The pictures are taken at twice the size. */
const SCALE = 2;
const [width, height] = small ? [1400, 2016] : [2560, 1600];

let session: ShotSession | null = null;
let count = 0;

/** PrtSc; with `live`, the desktop at this moment, Shift + PrtSc. */
export function capture(cursor: { x: number; y: number }, live?: string): void {
  session = {
    id: ++count,
    mode: live ? "record" : "region",
    monitor: { index: 0, id: "1", x: 0, y: 0, width, height, scale: SCALE, frameUrl: live ?? DESK },
    windows: windows[live ? "record" : "desk"][small ? "small" : "large"],
    cursor: { x: cursor.x * SCALE, y: cursor.y * SCALE },
    lastRegion: null,
    quick: false,
    magnifier: true,
    dimensions: true,
  };
  mockEmit<ShotSession>("shot:session", session);
}

function end(sessionId: number): void {
  session = null;
  mockEmit<ShotEnd>("shot:end", { sessionId });
}

async function picture(rect: Rect, rgba: Uint8Array | null, size: { width: number; height: number }): Promise<string> {
  const canvas = Object.assign(document.createElement("canvas"), rgba ? size : { width: rect.w, height: rect.h });
  const ctx = canvas.getContext("2d")!;
  if (rgba) ctx.putImageData(new ImageData(new Uint8ClampedArray(rgba), size.width, size.height), 0, 0);
  else {
    const desk = Object.assign(new Image(), { src: DESK });
    await desk.decode();
    ctx.drawImage(desk, -rect.x, -rect.y);
  }
  return URL.createObjectURL(await new Promise<Blob>((r) => canvas.toBlob((b) => r(b!))));
}

// ── The recording ───────────────────────────────────────────────────────────

/** A second of the countdown: shorter than a real one, the visitor has seen countdowns. */
const TICK = 650;
const IDLE: RecordState = { phase: "idle", countdown: 0, elapsedMs: 0, mic: false, sound: false };
let film = IDLE;
let since = 0;
let area: Rect | null = null;
const tell = (next: Partial<RecordState>) => mockEmit<RecordState>("record:state", (film = { ...film, ...next }));
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
/** Where the card of the recording was let go. */
let drop: (() => void) | null = null;
export const dropped = (): void => drop?.();

/** Stop: the file is written, then its card comes, with `still` for a picture. */
export async function stopped(still: string): Promise<void> {
  const durationMs = Math.round(performance.now() - since);
  tell({ phase: "saving" });
  await pause(500);
  film = IDLE;
  setStill(still);
  const id = ++count;
  mockEmit<ShotAdded>("shot:added", { clip: null, savedPath: "film.mp4", tempPath: "film.png", monitor: "1", error: null, video: { id, path: "film.mp4", durationMs, width: area!.w, height: area!.h } });
}

export const shotsHandlers: typeof app = {
  ...app,
  record_start: async ({ req }) => {
    const { sessionId, rect, mic, sound } = req as RecordRequest;
    area = rect;
    end(sessionId);
    film = { ...IDLE, phase: "countdown", countdown: 3, mic, sound };
    void (async () => {
      for (const countdown of [3, 2, 1]) {
        tell({ countdown });
        await pause(TICK);
      }
      since = performance.now();
      tell({ phase: "recording", countdown: 0 });
    })();
  },
  record_state: () => film,
  record_stop: () => {},
  record_file: ({ action }) => (action === "drag" ? new Promise((r) => (drop = () => r("dropped"))) : null),
  shot_session: () => session,
  shot_stage: () => {},
  shot_cancel: ({ sessionId }) => end(sessionId as number),
  shot_commit: async (body) => {
    const { head, rgba } = parseFrameBody<ShotCommit>(body as unknown as Uint8Array);
    const url = await picture(head.rect, rgba, head);
    const clip = makeClip(db().nextId++, "screenshot", rng(count), Date.now(), null);
    Object.assign(clip, { width: head.rect.w, height: head.rect.h, thumbUrl: url, imageUrl: url });
    db().clips.unshift(clip);
    end(head.sessionId);
    mockEmit<ShotAdded>("shot:added", { clip: toClip(clip), savedPath: null, tempPath: null, monitor: "1", error: null });
    return { clipId: clip.id, savedPath: null, text: null };
  },
};
