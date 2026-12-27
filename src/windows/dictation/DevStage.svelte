<script lang="ts">
  // Browser only (never loaded in the app): sends the dictation events through the mock bus, so
  // the page under it runs exactly as with Rust. /dictation.html — the scenario buttons;
  // ?run=<scenario> plays one at once (screenshots, measurements), &theme=dark&pos=top.
  import { onMount } from "svelte";
  import { applyThemePref } from "$lib/theme.svelte";
  import { settingsGet, settingsSet } from "$lib/ipc/commands";
  import { EVENTS } from "$lib/ipc/events";
  import { mockEmit } from "$lib/ipc/mock/bus";
  import type { DictationCard, DictationErrorCode, DictationOverlayPosition, DictationPhase, DictationState } from "$lib/ipc/types";

  /** What is said in the reference video. */
  const VIDEO =
    "А, я бы хотел, чтобы, был доступен еще движок, TinyASR. Это движок, от разработчика одного из команды Telegram, и там есть таки маленькие, очень легкие модели. Там есть модель, которая одновременно русский, английский понимает, и они очень легковесные, но при этом работают хорошо и работают быстро.";
  const RTL = "שלום, אני רוצה להעביר את הפגישה שלנו ליום חמישי אחר הצהריים, כי ביום רביעי אני בדרכים כל היום ואוכל לענות רק בערב.";
  const CJK = "你好，我想把我们的会议改到星期四下午，因为星期三我整天都在路上，只有晚上才能好好回复你。请告诉我五点左右是否方便😀👍🏽谢谢。";
  const ERRORS: DictationErrorCode[] = ["no_model", "model_loading", "model_failed", "no_mic", "mic_denied", "mic_lost", "too_short", "no_speech", "insert_failed", "elevated", "failed", "no_selection", "too_long", "bad_key", "edit_failed", "edit_unclear"];
  const NOTICES = ["polish_failed", "polish_timeout", "copied"];

  const q = new URLSearchParams(location.search);
  let session = 0;
  let voice: ReturnType<typeof setInterval> | undefined;
  let timers: ReturnType<typeof setTimeout>[] = [];

  const after = (ms: number, run: () => void) => timers.push(setTimeout(run, ms));

  function send(phase: DictationPhase, extra: Partial<DictationState> = {}): void {
    if (phase !== "starting" && phase !== "listening") clearInterval(voice);
    mockEmit<DictationState>(EVENTS.dictationState, {
      phase,
      session,
      error: null,
      target: null,
      triggerMode: "auto",
      startedAt: phase === "listening" ? Date.now() : null,
      notice: null,
      done: false,
      card: null,
      ...extra,
    });
  }

  function hear(text: string, guess = 0): void {
    const at = Math.max(0, text.length - guess);
    mockEmit(EVENTS.dictationPartial, { session, committed: text.slice(0, at), tentative: text.slice(at) });
  }

  /** The microphone of someone talking: syllables, words, a breath now and then. */
  function talk(): void {
    clearInterval(voice);
    const from = performance.now();
    voice = setInterval(() => {
      const s = (performance.now() - from) / 1000;
      const phrase = s % 4 > 3.2 || s < 0.5 ? 0 : 1;
      const level = 0.004 + phrase * 0.16 * Math.abs(Math.sin(s * 9.3)) * (0.55 + 0.45 * Math.sin(s * 2.7));
      mockEmit(EVENTS.dictationLevel, { session, level });
    }, 33);
  }

  function open(): void {
    timers.forEach(clearTimeout);
    timers = [];
    session += 1;
    send("starting");
    after(120, () => {
      send("listening");
      talk();
    });
  }

  /** Words like a streaming model sends them: a partial ten times a second, the last ones a guess
   *  that is revised; a word comes every `pace` ms. Returns when it ends. */
  function say(text: string, start: number, pace: number): number {
    const words = text.match(/\S+\s*/g) ?? [];
    const parts = words.length > 1 ? words : [...text];
    parts.forEach((_, i) => {
      const said = parts.slice(0, i + 1).join("");
      const last = parts[i].trimEnd();
      // Half of a long word first, as it is being said.
      if (last.length > 6) after(start + i * pace - 100, () => hear(said.trimEnd().slice(0, -Math.floor(last.length / 2)), 12));
      after(start + i * pace, () => hear(said.trimEnd(), 12));
    });
    return start + parts.length * pace;
  }

  function finish(at: number, recognise: number, polish: number, extra: Partial<DictationState> = { done: true }): void {
    after(at, () => send("transcribing"));
    if (polish > 0) after(at + recognise, () => send("polishing"));
    after(at + recognise + polish, () => send("inserting"));
    after(at + recognise + polish + 120, () => send("idle", extra));
  }

  /** The text had nowhere to go. `at` = the end of the speech. */
  function show(at: number, recognise: number, polish: number, card: DictationCard): void {
    after(at, () => send("transcribing"));
    if (polish > 0) after(at + recognise, () => send("polishing"));
    after(at + recognise + polish, () => send("inserting"));
    after(at + recognise + polish + 120, () => send("card", { card }));
  }

  const NOTE = "Встречу перенесли на четверг, 15:00. Новую ссылку пришлю утром, повестка прежняя.";
  const ANSWER =
    "Обновление откатили: две части программы работали одновременно и мешали друг другу. Результат зависел от того, какая успеет первой. Данные не пострадали, исправление выйдет завтра.";

  const SCENARIOS: Record<string, () => void> = {
    whole: () => (open(), finish(say(VIDEO, 2000, 260) + 500, 2700, 0)),
    claude: () => (open(), finish(say(VIDEO.slice(0, 160), 900, 240) + 400, 700, 3200)),
    short: () => (open(), finish(say("Да, хорошо.", 700, 200) + 100, 50, 0)),
    "no live text": () => (open(), finish(2600, 1800, 0)),
    "no live, claude": () => (open(), finish(1600, 500, 3000)),
    "no live, 50 ms": () => (open(), finish(900, 50, 0)),
    revised: () => {
      open();
      const steps = [
        "мы",
        "мы встретимся",
        "мы встретимся в сре",
        "мы встретимся в среду",
        "Мы встретимся в среду, в пять",
        "Мы встретимся в четверг, в пять",
        "Мы встретимся в четверг, в пять часов вечера у входа",
        "Мы встретимся в четверг, в пять часов вечера у входа в мет",
        "Мы встретимся в четверг, в пять часов вечера у входа в метро",
        "Мы встретимся в четверг, в шесть часов вечера у выхода из метро",
        "Встреча будет в пятницу",
        "Встреча будет в пятницу, а потом поедем",
      ];
      steps.forEach((s, i) => after(700 + i * 600, () => hear(s, 20)));
      finish(700 + steps.length * 600, 900, 0);
    },
    "ten a second": () => {
      open();
      for (let i = 0; i < 80; i++) after(500 + i * 100, () => hear(VIDEO.slice(0, 20 + i * 3) + (i % 2 ? "" : " и"), 14));
      finish(9000, 1200, 0);
    },
    "10 minutes": () => {
      open();
      const long = Array.from({ length: 40 }, () => VIDEO).join(" ");
      for (let i = 0; i < 30; i++) after(500 + i * 100, () => hear(long.slice(0, 9000 + i * 12), 12));
      finish(4000, 2000, 0);
    },
    rtl: () => (open(), finish(say(RTL, 700, 240) + 300, 1500, 0)),
    cjk: () => (open(), finish(say(CJK, 700, 90) + 300, 1500, 0)),
    "line breaks": () => (open(), finish(say("Список:\n— молоко 🥛\n— хлеб\n\nИ ещё не забудь позвонить маме 👨‍👩‍👧 вечером.", 700, 260) + 300, 900, 0)),
    cancel: () => {
      open();
      say(VIDEO, 600, 200);
      after(3000, () => {
        timers.forEach(clearTimeout);
        send("idle");
      });
    },
    nowhere: () => (open(), show(say(NOTE, 700, 230) + 300, 700, 0, { kind: "nowhere", text: NOTE, canReplace: false })),
    answer: () => (open(), show(say("Что это значит простыми словами?", 700, 260) + 300, 500, 1900, { kind: "answer", text: ANSWER, canReplace: false })),
    edit: () => (open(), show(say("Короче и вежливее", 700, 300) + 300, 500, 1600, { kind: "edit", text: "Пришлите, пожалуйста, отчёт до пятницы, чтобы я успел его посмотреть.", canReplace: true })),
    "nowhere, no live": () => (open(), show(1600, 700, 0, { kind: "nowhere", text: "Да, хорошо.", canReplace: false })),
    "nowhere, long": () => (open(), show(900, 300, 0, { kind: "nowhere", text: Array.from({ length: 5 }, () => VIDEO).join("\n\n"), canReplace: false })),
    "card, then on": () => {
      open();
      show(900, 300, 0, { kind: "nowhere", text: NOTE, canReplace: false });
      after(3600, () => (open(), finish(say("Следующая диктовка", 500, 300) + 300, 500, 0)));
    },
    // The next dictation starts while the check mark is on screen; then while the capsule closes.
    takeover: () => {
      open();
      finish(say(VIDEO.slice(0, 60), 600, 160), 500, 0);
      const again = (text: string) => {
        open();
        const end = say(text, 500, 160);
        return end;
      };
      after(3560, () => {
        const end = again("И ещё одно сообщение следом.");
        finish(end, 400, 0);
        after(end + 900, () => finish(again("И третье, уже поверх галочки."), 600, 0));
      });
    },
    // The previous text is still being recognised when the next recording starts.
    queue: () => {
      open();
      say(VIDEO.slice(0, 50), 500, 160);
      after(2200, () => send("transcribing"));
      after(3000, () => {
        open();
        finish(say("Вторая диктовка", 500, 300) + 400, 900, 0);
      });
    },
    "error in text": () => (open(), after(say(VIDEO.slice(0, 70), 500, 160) + 200, () => send("error", { error: "mic_lost" })), after(6000, () => send("idle"))),
    "notice, then on": () => {
      open();
      finish(say(VIDEO.slice(0, 40), 500, 160), 600, 1500, { phase: "inserting", notice: "polish_timeout" });
      after(6200, () => send("idle"));
    },
  };

  async function place(overlay: DictationOverlayPosition): Promise<void> {
    const s = await settingsGet();
    await settingsSet({ ...s, dictation: { ...s.dictation, overlay } });
  }

  onMount(() => {
    const theme = q.get("theme");
    if (q.get("pos") === "top") void place("top");
    if (theme === "dark" || theme === "light") setTimeout(() => applyThemePref(theme), 150);
    const run = q.get("run");
    if (run) setTimeout(() => SCENARIOS[run]?.(), 500);
    return () => {
      clearInterval(voice);
      timers.forEach(clearTimeout);
    };
  });
</script>

<div class="backdrop"></div>
{#if !q.has("run")}
  <div class="panel">
    {#each Object.entries(SCENARIOS) as [name, run] (name)}<button class="main" onclick={run}>{name}</button>{/each}
    {#each ERRORS as error (error)}<button onclick={() => ((session += 1), send("error", { error }))}>{error}</button>{/each}
    {#each NOTICES as notice (notice)}<button onclick={() => ((session += 1), send("idle", { notice }))}>{notice}</button>{/each}
    <button onclick={() => send("idle")}>idle</button>
    <button onclick={() => applyThemePref("light")}>light</button>
    <button onclick={() => applyThemePref("dark")}>dark</button>
    <button onclick={() => place("bottom")}>bottom</button>
    <button onclick={() => place("top")}>top</button>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: var(--color-page);
  }
  .panel {
    position: fixed;
    inset: 30% 24px auto;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }
  button {
    height: var(--h-md);
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--color-track);
    color: var(--color-ink);
    font: inherit;
  }
  button:hover {
    background: var(--color-hover);
  }
  .main {
    background: var(--color-ink);
    color: var(--color-paper);
  }
  .main:hover {
    background: var(--color-ink-hover);
  }
</style>
