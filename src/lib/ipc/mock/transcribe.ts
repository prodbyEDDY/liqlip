// Mock of `transcribe` (docs/transcribe.md): two files go through the queue with a made-up text.
//   ?mock-transcribe=done    there is a finished transcript already
//   ?mock-transcribe=errors  every way a file can fail
//   ?mock-transcribe=slow    stays in the middle of a file
import type { Transcript, TranscriptError, TranscriptSegment } from "../types";
import type { Args } from "./clips";
import { fail, flags, mockEmit } from "./bus";

const mode = typeof location !== "undefined" ? new URLSearchParams(location.search).get("mock-transcribe") : null;

const SAID = [
  "Всем привет, сегодня разбираем, как мы переехали на новую базу и что из этого вышло.",
  "Начнём с цифр. До переезда запрос за месяц шёл четыре секунды, сейчас меньше ста миллисекунд, и это без единой правки в приложении.",
  "Главная ошибка была в том, что мы начали с самой большой таблицы. Не делайте так.",
  "Правильный порядок такой: сначала справочники, потом история, и только потом всё, во что пишут прямо сейчас.",
  "Отдельно про откат. Мы держали обе базы две недели, и один раз это нас спасло.",
  "На вопросы отвечу в конце, а пока покажу график.",
];
const STEP = 14_000;
const said = (n: number): TranscriptSegment[] =>
  Array.from({ length: n }, (_, i) => ({ startMs: i * STEP + 400, endMs: (i + 1) * STEP - (i % 3 === 2 ? 2600 : 500), text: SAID[i % SAID.length] }));

const make = (id: number, name: string, patch: Partial<Transcript> = {}): Transcript => ({
  id,
  name,
  state: "queued",
  doneMs: 0,
  durationMs: 0,
  error: null,
  segments: [],
  fromAgent: false,
  ...patch,
});

const ERRORS: TranscriptError[] = ["unreadable", "unsupported", "no_audio", "no_speech", "no_model", "model_failed", "stopped"];
let list: Transcript[] =
  mode === "done"
    ? [make(1, "Созвон с командой 24 декабря.mp4", { state: "done", doneMs: STEP * 6, durationMs: STEP * 6, segments: said(6) })]
    : mode === "slow"
      ? [
          make(1, "Созвон с командой 24 декабря.mp4", { state: "running", doneMs: STEP * 3, durationMs: STEP * 9, segments: said(3) }),
          make(2, "Голосовое от Ани.ogg", { fromAgent: true }),
        ]
      : mode === "errors"
        ? [
            ...ERRORS.map((error, i) => make(i + 1, `Запись ${i + 1}.mov`, { state: "error", error })),
            make(9, "Оборвалась.mkv", { state: "done", error: "damaged", doneMs: STEP * 2, durationMs: STEP * 9, segments: said(2) }),
          ]
        : [];
let last = 9;
let timer: ReturnType<typeof setTimeout> | undefined;

function set(id: number, patch: Partial<Transcript>): void {
  list = list.map((t) => (t.id === id ? { ...t, ...patch } : t));
  const t = list.find((x) => x.id === id);
  if (t) mockEmit<Transcript>("transcribe:changed", t);
}

function tick(): void {
  timer = undefined;
  const t = list.find((x) => x.state === "running") ?? list.find((x) => x.state === "queued");
  if (!t) return;
  const durationMs = STEP * 6;
  const n = t.segments.length + (t.state === "running" ? 1 : 0);
  set(t.id, { state: n >= 6 ? "done" : "running", durationMs, doneMs: n * STEP, segments: said(n) });
  start();
}

function start(): void {
  timer ??= setTimeout(tick, flags.latency ? 900 : 1);
}

/** What a drop on the page does. */
export function mockAdd(names: string[]): void {
  for (const name of names) {
    const t = make(++last, name);
    list = [...list, t];
    mockEmit<Transcript>("transcribe:changed", t);
  }
  start();
}

export const transcribeHandlers: Record<string, (args: Args) => unknown> = {
  transcribe_pick: () => mockAdd(["Созвон с командой 24 декабря.mp4", "Голосовое от Ани.ogg"]),
  transcribe_drop: () => {},
  transcribe_list: () => {
    if (flags.error) throw fail("failed", "mock-error");
    return list;
  },
  transcribe_retry: ({ id }) => {
    if (!list.some((t) => t.id === id)) throw fail("not_found", "no such file");
    set(id as number, { state: "queued", error: null, doneMs: 0, segments: [] });
    start();
  },
  transcribe_remove: ({ id }) => {
    list = list.filter((t) => t.id !== id);
  },
};
