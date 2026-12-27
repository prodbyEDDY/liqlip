// The site's only script: the wallpaper that moves, the dictation in the hero, the live windows of the
// app and the direct download. Every page reads and works without it. The capsule is the app's own
// overlay code (`src/lib/overlay/stage.ts`), so the site always shows the animation the app has.
import type { DictationPhase, DictationState } from "$lib/ipc/types";
import { Stage, type Parts } from "$lib/overlay/stage";
import { painter, SCENES } from "./folds";

const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
const pause = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/** Calls back when `el` comes into view and leaves it. */
const watch = (el: Element, seen: (yes: boolean) => void, rootMargin = "0px") => new IntersectionObserver(([e]) => seen(e.isIntersecting), { rootMargin }).observe(el);

// ── Wallpaper ───────────────────────────────────────────────────────────────
// The still picture is in the CSS; the canvas over it continues from the same frame.

/** How far the folds have come by themselves, per second. */
const DRIFT = 0.035;
/** The voice of the dictation, 0…1: the folds in the hero lean with it. */
let voice = 0;

for (const canvas of still ? [] : document.querySelectorAll<HTMLCanvasElement>("[data-folds]")) {
  const scene = SCENES[canvas.dataset.folds as "say" | "end"];
  const paint = painter(canvas, scene);
  if (!paint) continue;
  let [frame, last, shape, lean] = [0, 0, scene.shape, 0];
  const draw = (now: number) => {
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now;
    shape += DRIFT * dt;
    lean += (voice - lean) * (1 - Math.exp(-dt * 2.2));
    // The picture is soft: more pixels than this are not seen.
    const scale = Math.min(devicePixelRatio, 1.5);
    const [w, h] = [Math.round(canvas.clientWidth * scale), Math.round(canvas.clientHeight * scale)];
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    paint(shape, canvas.dataset.folds === "say" ? lean * 0.22 : 0);
    frame = requestAnimationFrame(draw);
  };
  watch(canvas, (seen) => {
    cancelAnimationFrame(frame);
    if (!seen) return;
    last = performance.now();
    frame = requestAnimationFrame(draw);
  });
}

// ── Keys in the texts ───────────────────────────────────────────────────────

const press = (demo: string, down: boolean) => document.querySelector(`[data-keys="${demo}"]`)?.classList.toggle("pressed", down);

// ── Around the page ─────────────────────────────────────────────────────────

/** The section in the middle of the screen has the capsule in the header under its name. */
const tabs = document.querySelector<HTMLElement>("[data-tabs]")!;
const mark = tabs.querySelector<HTMLElement>(".mark")!;
const places = [...tabs.querySelectorAll("a")].flatMap((a) => {
  const section = document.getElementById(a.hash.slice(1));
  return section && a.pathname === location.pathname ? [{ a, section }] : [];
});
let at: HTMLAnchorElement | undefined;
const follow = () => {
  const line = innerHeight * 0.45;
  const now = places.find(({ section }) => {
    const { top, bottom } = section.getBoundingClientRect();
    return top < line && bottom > line;
  })?.a;
  if (now === at) return;
  at?.classList.remove("at");
  at?.removeAttribute("aria-current");
  if (now) {
    now.classList.add("at");
    now.setAttribute("aria-current", "true");
    mark.classList.toggle("back", !!at && now.offsetLeft < at.offsetLeft);
    mark.style.setProperty("--from", `${now.offsetLeft}px`);
    mark.style.setProperty("--to", `${tabs.clientWidth - now.offsetLeft - now.offsetWidth}px`);
  }
  mark.classList.toggle("on", !!now);
  at = now;
};
if (places.length) {
  addEventListener("scroll", follow, { passive: true });
  addEventListener("resize", follow);
  follow();
}

/** A click grows a card into its section, as in the app's settings. The keyboard gets there at once. */
for (const card of still || !document.startViewTransition ? [] : document.querySelectorAll<HTMLAnchorElement>("[data-grow]")) {
  card.addEventListener("click", (e) => {
    if (!e.detail || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const section = document.getElementById(card.hash.slice(1))!;
    e.preventDefault();
    card.style.viewTransitionName = "grown";
    const move = document.startViewTransition(() => {
      card.style.viewTransitionName = "";
      section.style.viewTransitionName = "grown";
      history.pushState(null, "", card.hash);
      section.scrollIntoView({ behavior: "instant" });
      section.focus({ preventScroll: true });
    });
    void move.finished.finally(() => (section.style.viewTransitionName = ""));
  });
}

const theme = document.documentElement.dataset;
const themes = document.querySelectorAll<HTMLElement>("[data-theme-set]");
const chosen = () => themes.forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.themeSet === theme.theme)));
chosen();
for (const button of themes) {
  button.addEventListener("click", () => {
    theme.theme = button.dataset.themeSet;
    try {
      localStorage.theme = theme.theme;
    } catch {
      // Private mode: until the page is left.
    }
    chosen();
  });
}

/** The eyes of the channel look at the cursor. */
const face = document.querySelector<HTMLElement>("[data-face]");
if (face && !still)
  addEventListener("pointermove", (e) => {
    const r = face.getBoundingClientRect();
    const [x, y] = [e.clientX - r.x - r.width / 2, e.clientY - r.y - r.height / 2];
    const far = Math.hypot(x, y) || 1;
    const reach = (5 * Math.min(1, far / 160)) / far;
    face.style.setProperty("--x", `${x * reach}px`);
    face.style.setProperty("--y", `${y * reach}px`);
  });

// ── Dictation ───────────────────────────────────────────────────────────────

/** The capsule inside `root` and what it does. Nothing goes on while `root` is out of sight. */
function speaker(root: HTMLElement, keys: string) {
  const parts = Object.fromEntries([...root.querySelectorAll<HTMLElement>("[data-part]")].map((el) => [el.dataset.part, el])) as unknown as Parts;
  const stage = new Stage(parts, false);
  let session = 0;
  let seen = true;
  let resume: (() => void) | undefined;
  watch(root, (yes) => {
    seen = yes;
    if (yes) resume?.();
  });
  const wait = async (ms: number) => {
    await pause(ms);
    if (!seen) await new Promise<void>((r) => (resume = r));
  };

  const send = (phase: DictationPhase, done = false) =>
    stage.setState({ phase, session, error: null, target: null, triggerMode: "auto", startedAt: null, notice: null, done, card: null } satisfies DictationState, () => 0);
  send("idle");

  /** One phrase, from the press of the key until `insert` puts the text in; `polishing` ms for the AI service. */
  const dictate = async (phrase: string, insert: () => void, polishing = 0) => {
    session += 1;
    press(keys, true);
    send("starting");
    await wait(120);
    send("listening");
    const from = performance.now();
    // The loudness of someone talking.
    const talk = setInterval(() => {
      const s = (performance.now() - from) / 1000;
      voice = s < 0.4 ? 0 : Math.abs(Math.sin(s * 9.3)) * (0.55 + 0.45 * Math.sin(s * 2.7));
      stage.setLevel(session, 0.004 + 0.16 * voice);
    }, 33);
    await wait(750);
    const words = phrase.match(/\S+\s*/g) ?? [];
    for (let i = 1; i <= words.length; i++) {
      stage.setText(session, words.slice(0, i).join("").trimEnd());
      await wait(190 + words[i - 1].length * 14);
    }
    await wait(350);
    clearInterval(talk);
    voice = 0;
    press(keys, false);
    send("transcribing");
    await wait(420);
    if (polishing) {
      send("polishing");
      await wait(polishing);
    }
    send("inserting");
    await wait(120);
    insert();
    send("idle", true);
  };
  return { dictate, wait };
}

const chat = document.querySelector<HTMLElement>("[data-chat]");
if (chat && !still) {
  const { dictate, wait } = speaker(chat, "dictation");
  const lines = chat.querySelector<HTMLElement>(".lines")!;
  const typed = chat.querySelector<HTMLElement>("[data-typed]")!;
  const script = [...lines.children] as HTMLElement[];
  const say = (line: HTMLElement) => {
    line.classList.add("new");
    lines.append(line);
  };

  void (async () => {
    await document.fonts.ready;
    // The conversation goes round: what comes next has left the top before it is said again.
    for (;;) {
      for (const [i, line] of script.entries()) {
        for (const next of [line, script[(i + 1) % script.length], script[(i + 2) % script.length]]) next.remove();
        await wait(300);
        if (line.classList.contains("me")) {
          await dictate(line.textContent!, () => (typed.textContent = line.textContent));
          await wait(1100);
          typed.textContent = "";
        }
        say(line);
        await wait(900);
      }
    }
  })();
}

// ── Selected text, changed by voice ─────────────────────────────────────────
// Without the script the texts and the requests stand one under another; here every request turns its
// text into the next one, in the same place.

const edit = document.querySelector<HTMLElement>("[data-edit]");
if (edit && !still) {
  const { dictate, wait } = speaker(edit.querySelector<HTMLElement>(".paper")!, "edit");
  const texts = [...edit.querySelectorAll<HTMLElement>(".texts p")];
  const requests = [...edit.querySelectorAll("q")].map((q) => q.textContent!);
  for (const text of texts) {
    const line = text.firstElementChild!;
    line.innerHTML = line.textContent!.replace(/\S+/g, "<i>$&</i>");
    line.querySelectorAll("i").forEach((word, i) => word.style.setProperty("--i", `${i}`));
  }
  const show = (n: number) => texts.forEach((text, i) => (text.className = i === n ? "on" : ""));
  edit.classList.add("live");
  show(0);
  void (async () => {
    await document.fonts.ready;
    for (;;) {
      for (const [i, request] of requests.entries()) {
        await wait(1300);
        texts[i].classList.add("selected");
        await wait(1100);
        await dictate(request, () => show(i + 1), 1300);
        await wait(1600);
      }
      await wait(1400);
      show(0);
    }
  })();
}

// ── The app's windows ───────────────────────────────────────────────────────
// Frames with the real clipboard shelf, screenshot overlay and screen recording (demo/), at their own size and
// scaled to the picture they replace. They load when they are near and stand still out of sight.

const lang = document.documentElement.lang;
const site = new URL(".", import.meta.url);
for (const stage of still ? [] : document.querySelectorAll<HTMLElement>("[data-demo]")) {
  const name = stage.dataset.demo!;
  const frame = document.createElement("iframe");
  frame.tabIndex = -1;
  frame.setAttribute("aria-hidden", "true");
  let size = "";
  const fit = () => {
    const small = matchMedia("(max-width: 760px)").matches;
    const [w, h] = small ? (name === "picker" ? [500, 720] : [700, 1008]) : [1280, 800];
    frame.style.width = `${w}px`;
    frame.style.height = `${h}px`;
    frame.style.transform = `scale(${stage.clientWidth / w})`;
    // The windows lay themselves out once: another size is another start.
    if (size && size !== `${w}`) frame.contentWindow?.location.reload();
    size = `${w}`;
  };
  addEventListener("message", (e) => {
    if (e.origin !== location.origin || e.source !== frame.contentWindow) return;
    if (e.data.demo === "ready") frame.classList.add("on");
    else press(name, e.data.demo === "down");
  });
  const near = new IntersectionObserver(
    ([e]) => {
      if (!e.isIntersecting) return;
      near.disconnect();
      fit();
      const position = size === "500" ? "right" : "center";
      frame.src = new URL(`demo/${name}.html?lang=${lang}&mock-live=0&mock-position=${position}`, site).href;
      stage.append(frame);
      new ResizeObserver(fit).observe(stage);
    },
    { rootMargin: "600px" },
  );
  near.observe(stage);
}

// ── The film ────────────────────────────────────────────────────────────────
// Silent and by itself while it is in view, from the start with sound at a press of the button. With
// reduced motion, or where the browser refuses to start it, the browser's own controls stay.

const film = document.querySelector<HTMLElement>("[data-film]");
if (film && !still) {
  const video = film.querySelector("video")!;
  const button = film.querySelector("button");
  const hand = (over: boolean) => {
    video.controls = over;
    if (button) button.hidden = over;
  };
  hand(false);
  const on = button?.textContent;
  button?.addEventListener("click", () => {
    video.muted = !video.muted;
    button.textContent = video.muted ? on! : button.dataset.off!;
    if (!video.muted) video.currentTime = 0;
    void video.play().catch(() => hand(true));
  });
  watch(video, (seen) => {
    if (!seen) video.pause();
    // Scrolled away before it began: that is no refusal.
    else void video.play().catch((e: DOMException) => e.name === "NotAllowedError" && hand(true));
  });
}

// ── A Mac ───────────────────────────────────────────────────────────────────
// The visitor's own system first: the Mac button leads, and the texts name the keys of a Mac.

if (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints < 2) {
  for (const a of document.querySelectorAll("[data-to-mac]")) {
    a.previousElementSibling?.classList.add("second");
    a.classList.remove("second");
    a.parentElement!.prepend(a);
  }
  for (const key of document.querySelectorAll<HTMLElement>("kbd[data-mac]")) key.textContent = key.dataset.mac!;
}

// ── Download ────────────────────────────────────────────────────────────────
// The link leads to the latest release. A click asks GitHub for the address of the file whose name ends
// as `data-download` says, so it starts at once; no answer in time, and the release page opens as usual.

for (const a of document.querySelectorAll<HTMLAnchorElement>("a[data-download]")) {
  a.addEventListener("click", async (e) => {
    if (e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault();
    let to = a.href;
    try {
      const r = await fetch("https://api.github.com/repos/prodbyEDDY/liqlip/releases/latest", { signal: AbortSignal.timeout(1500) });
      const release: { assets: { name: string; browser_download_url: string }[] } = await r.json();
      to = release.assets.find((f) => f.name.endsWith(a.dataset.download!))?.browser_download_url ?? to;
    } catch {
      // The release page it is.
    }
    location.href = to;
  });
}
