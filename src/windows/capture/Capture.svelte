<script lang="ts">
  // The capture overlay (SPEC §9.2, ARCHITECTURE §18.7; W6-D). The window is pre-created in
  // `setup()` and loaded once: it listens to `shot:session` and asks `shotSession()` on load
  // (the overlay may open before the subscription lands). The frozen frame is an
  // `<img crossorigin="anonymous">` (never tainted) → `ImageBitmap` for the magnifier and the
  // editor. Pointer positions go to frame px through `frame.width / innerWidth`.
  //
  //   select (stage 1) — dim ~20 %, the window under the cursor (Alt — the outer one); click or
  //     Enter — that window (the desktop — the whole monitor); drag — an area (Shift square, Alt
  //     from the centre, Space moves it); Ctrl — this one at once, without stage 2; Ctrl+C / Ctrl+S
  //     — copy / save the highlighted target; magnifier (M, wheel); C — copy the pixel's colour;
  //     arrows move the cursor, Space drops a corner of an area, Enter takes it; F — the monitor;
  //     R — the last area; Esc or a right click — cancel.
  //   frame (stage 2) — the frame with handles OUTSIDE it (Shift keeps the proportions, Alt — from
  //     the centre) and the editor (`mode:'overlay'`, `clip` = the frame) inside; the docked panel;
  //     Enter / a double click on empty space with Select (the editor's `done` intent) — Done;
  //     Ctrl+C/S/Shift+S/P; arrows move the frame, Alt+arrows resize it (Shift — 10 px; INT-5:
  //     Ctrl+Alt+arrows rotate the screen on some Intel drivers). Until something is drawn a drag
  //     outside picks a new area with any tool, and Esc goes back to stage 1.
  //     A click on the size chip — the exact size and the proportions; the wheel — thickness.
  //     An area being drawn and an edge being dragged catch on visible window borders (magnet.ts).
  //   committing — `shot_commit` with the framed body (§18.4); an error keeps the overlay.
  //
  // Video (§21): the bar at the top (`ModeBar`, V) switches to it; a click takes a whole window, the frame
  // stage has no editor but the sound switches and "Record" (`RecordPanel`, Enter) — `record_start`.
  //
  // Text sessions (OCR) stop after stage 1; "capture on release" (`session.quick`) skips stage 2.
  // Browser preview on the mock: /capture.html (?mock-shot=text|record, ?mock-shot-quick=1, ?mock-scale=1.5).
  import { onMount, untrack } from "svelte";
  import { quintOut } from "svelte/easing";
  import { Tween } from "svelte/motion";
  import { isBrowserShortcut } from "$lib/browserKeys";
  import { refuseDrop } from "$lib/dropGuard";
  import { t } from "$lib/i18n/index.svelte";
  import { duration, motionDuration } from "$lib/motion";
  import { isMac } from "$lib/platform";
  import { ocrStatus, recordStart, settingsGet, shotCancel, shotCommit, shotSession, shotStage, textCopy } from "$lib/ipc/commands";
  import { errorCode, errorMessage } from "$lib/ipc/errors";
  import { onShotEnd, onShotSession } from "$lib/ipc/events";
  import type { AnnotDoc, RecordTarget, Rect, ShotAction, ShotSession, ShotStage, Size } from "$lib/ipc/types";
  // The ONE place the overlay imports the editor (W6-C, ARCHITECTURE §18.6).
  import {
    Cheatsheet,
    createEditorState,
    Editor,
    emptyDoc,
    frameDoc,
    secondaryPress,
    type EditorApi,
    type EditorIntent,
    type EditorState,
  } from "$lib/editor";
  import { targetAt } from "./captureTargets";
  import { dockPanel, hintSide, overlaps } from "./dock";
  import {
    arrowDelta,
    clamp,
    clampPoint,
    contains,
    framePoint,
    fullRect,
    HANDLE_CURSOR,
    handlePixel,
    hitFrame,
    isDrag,
    moveRect,
    nudgeRect,
    rectToView,
    regionFrom,
    resizeWith,
    sameRect,
    snapRect,
    toView,
    viewScale,
    type Handle,
    type Point,
  } from "./geometry";
  import { magnet, magnetHandle, MAGNET, type Caught, type Edge } from "./magnet";
  import { hexOf, LOUPE_DEFAULT_ZOOM, zoomBy } from "./loupe";
  import { begin, choose, COMMIT_TIMEOUT_MS, CONFIRM_MS, commitFailed, commitHeader, commitTimedOut, escapeLadder, IDLE, recordTarget, reportedStage, reselect, sessionChange, startCommit, startRecord, switchMode, type HostState } from "./machine";
  import FrameChrome from "./FrameChrome.svelte";
  import HintBar from "./HintBar.svelte";
  import ModeBar from "./ModeBar.svelte";
  import Loupe from "./Loupe.svelte";
  import Notice, { type NoticeData } from "./Notice.svelte";
  import Panel, { type PanelAction } from "./Panel.svelte";
  import RecordPanel from "./RecordPanel.svelte";
  import Shade from "./Shade.svelte";

  /** Dim around the target: stage 1 (SPEC §9.2 "~20 %") and around the stage-2 frame. */
  const DIM_SELECT = 0.2;
  const DIM_FRAME = 0.42;
  /** Error notices stay this long. */
  const ERROR_MS = 6000;
  const COLOR_MS = 2000;
  /** Wheel travel for one step of thickness (a mouse notch is 100–120). */
  const WHEEL_NOTCH = 80;
  /** A tooltip row needs this much room below / above the panel (view px). */
  const TIP_ROOM = 44;
  /** The place of the bar of the modes (`ModeBar`), centred at the top. */
  const MODE_BAR = { w: 460, h: 80 };

  // ── session ──
  let session = $state.raw<ShotSession | null>(null);
  let host = $state.raw<HostState>(IDLE);
  let bitmap = $state.raw<ImageBitmap | null>(null);
  let editorDoc = $state.raw<AnnotDoc | null>(null);
  let editorState = $state.raw<EditorState | null>(null);
  let editor = $state<EditorApi | undefined>();
  let ocrOff = $state(false);
  /** What Done does (Settings → "After the shot"), for its tooltip. */
  let doneHint = $state(t("capture.v12.done.plain"));
  // ── video (§21) ──
  const video = $derived(host.mode === "record");
  /** What a click or a drag means while choosing; a drag is an area also with "window". */
  let aim = $state<RecordTarget>("window");
  /** The window that was picked and its place then. */
  let pickedWindow = $state.raw<{ id: number; rect: Rect } | null>(null);
  let mic = $state(false);
  let sound = $state(true);
  let overBar = $state(false);

  /** The last session that ended: its late events are ignored. */
  let ended = 0;
  let magnifier = $state(true);
  let zoom = $state(LOUPE_DEFAULT_ZOOM);
  let root = $state<HTMLDivElement | null>(null);

  // ── viewport ──
  let vw = $state(0);
  let vh = $state(0);
  const view = $derived({ w: vw, h: vh });
  const frameSize = $derived(session ? { w: session.monitor.width, h: session.monitor.height } : { w: 0, h: 0 });
  const k = $derived(viewScale(frameSize, view));

  // ── pointer and keys ──
  /** The host's own gestures (the editor tracks its own). `press` — down, not yet a drag. */
  type Gesture =
    | { kind: "press"; id: number; down: Point; anchor: Point }
    | { kind: "region"; id: number; anchor: Point; last: Point }
    | { kind: "move"; id: number; down: Point; start: Rect; chip: boolean }
    | { kind: "resize"; id: number; down: Point; start: Rect; handle: Handle };
  let gesture = $state.raw<Gesture | null>(null);
  /** Enter … Enter: an area from the keyboard (its anchor). */
  let kbAnchor = $state.raw<Point | null>(null);
  /** The cursor: view px and the frame grid position (arrows move it, the mouse resets it). Rust
   *  gives the grid position with the session; the view position follows from it (`at`). */
  let cursorView = $state.raw<Point | null>(null);
  let cursor = $state.raw<Point | null>(null);
  let shiftHeld = $state(false);
  let altHeld = $state(false);
  let ctrlHeld = $state(false);
  let spaceHeld = $state(false);
  /** The last input was a key: what answers a key is never animated (design-system §6). */
  let byKey = $state(false);
  /** The exact-size popover of the frame's chip. */
  let sizing = $state(false);
  /** The right button went down on stage 1 (its release cancels). */
  let rightDown = false;
  /** A pointer gesture inside the editor is running (the panel turns see-through under it). */
  let editorGesture = $state(false);
  let outsideCursor = $state("crosshair");

  // ── notices ──
  let notice = $state.raw<NoticeData | null>(null);
  let armedAt: number | null = null;
  let noticeTimer: ReturnType<typeof setTimeout> | null = null;

  // ── panel ──
  let panelW = $state(0);
  let panelH = $state(0);

  const busy = $derived(host.stage === "committing");
  const selecting = $derived(host.stage === "select" || (busy && host.resume === "select"));
  const inFrame = $derived(host.stage === "frame" || (busy && host.resume === "frame"));
  /** The cursor in view px, also before the mouse has moved. */
  const at = $derived(cursorView ?? (cursor && toView({ x: cursor.x + 0.5, y: cursor.y + 0.5 }, k)));
  const center = $derived({ x: Math.floor(frameSize.w / 2), y: Math.floor(frameSize.h / 2) });

  const reach = $derived(MAGNET * k.kx);
  /** What the dragged corner / edge has caught on. Not with Shift, Alt or Space: there the cursor
   *  sets a shape or a place, not an edge; Ctrl lets a frame handle pass freely. */
  function catchAt(p: Point): Caught {
    return session && !shiftHeld && !altHeld && !spaceHeld ? magnet(session.windows, p, reach, frameSize) : { point: p, x: null, y: null };
  }
  const drawnTo = $derived(gesture?.kind === "region" && cursor ? catchAt(cursor) : null);
  let resizedTo = $state.raw<Caught | null>(null);
  /** The borders caught right now, as lines on the screen (view px). */
  const guides = $derived.by(() => {
    const c = drawnTo ?? (gesture?.kind === "resize" ? resizedTo : null);
    const line = (e: Edge | null, vertical: boolean) => {
      if (!e) return [];
      const a = toView(vertical ? { x: e.at, y: e.from } : { x: e.from, y: e.at }, k);
      const b = toView(vertical ? { x: e.at, y: e.to } : { x: e.to, y: e.at }, k);
      return [{ vertical, x: a.x, y: a.y, len: vertical ? b.y - a.y : b.x - a.x }];
    };
    return c ? [...line(c.x, true), ...line(c.y, false)] : [];
  });

  /** The area being drawn — a mouse drag (stage 1, or a new area outside the stage-2 frame) or the keyboard. */
  const drawing = $derived.by((): Rect | null => {
    if (gesture?.kind === "region" && drawnTo) return regionFrom(gesture.anchor, drawnTo.point, { square: shiftHeld, fromCenter: altHeld }, frameSize);
    if (kbAnchor && cursor) return regionFrom(kbAnchor, cursor, { square: false, fromCenter: false }, frameSize);
    return null;
  });

  /** The window under the cursor (Alt — the outer window); the desktop — the whole monitor. */
  function targetRect(p: Point): Rect {
    const w = session ? targetAt(session.windows, p.x, p.y, altHeld || video) : null;
    return w ? { x: w.x, y: w.y, w: w.w, h: w.h } : fullRect(frameSize);
  }
  const hover = $derived(selecting && cursor && !drawing && !overBar && !(video && aim === "area") ? targetRect(cursor) : null);

  // The highlight glides from window to window instead of jumping; from the keyboard, on the first
  // window and once something is chosen or drawn it is where it belongs at once.
  const glide = new Tween<Rect | null>(null, { easing: quintOut, interpolate: (a, b) => (f) => (a && b && f < 1 ? { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f, w: a.w + (b.w - a.w) * f, h: a.h + (b.h - a.h) * f } : b) });
  $effect.pre(() => {
    const to = hover && rectToView(hover, k);
    untrack(() => {
      if (sameRect(glide.target, to)) return;
      void glide.set(to, { duration: byKey || !glide.target || !to ? 0 : motionDuration(duration.exit) });
    });
  });

  /** The clear hole: the area being drawn, the chosen target while it commits, the hovered target, the frame. */
  const holeFrame = $derived(drawing ?? (busy && host.frame ? host.frame : selecting ? hover : inFrame ? host.frame : null));
  const hole = $derived(holeFrame && holeFrame === hover && glide.current ? glide.current : holeFrame ? rectToView(holeFrame, k) : null);
  const frameView = $derived(host.frame ? rectToView(host.frame, k) : null);
  const drawingView = $derived(drawing ? rectToView(drawing, k) : null);

  const docked = $derived(frameView && panelW ? dockPanel(frameView, { w: panelW, h: panelH }, view) : { x: 0, y: 0, side: "below" as const });
  const panelRect = $derived(panelW ? { x: docked.x, y: docked.y, w: panelW, h: panelH } : null);
  const modeBar = $derived(!isMac && host.mode !== "text" && (selecting || video));
  const modeBarAway = $derived(busy || !!drawing || gesture !== null || (inFrame && !!panelRect && overlaps(panelRect, { x: (vw - MODE_BAR.w) / 2, y: 0, ...MODE_BAR })));
  const anyGesture = $derived(gesture !== null || editorGesture);
  /** Dragging a handle, the panel trails the edge under the magnifier: it steps back too. */
  const panelGhost = $derived(gesture?.kind === "resize" || (anyGesture && !!at && !!panelRect && contains(panelRect, at)));
  /** The hints of the panel's rows open away from it — the first row up, the second down — so
   *  they never cover its buttons; at a monitor edge without room, the other way. */
  const tips = $derived.by((): ["below" | "above", "below" | "above"] => [
    panelRect && panelRect.y < TIP_ROOM ? "below" : "above",
    panelRect && panelRect.y + panelRect.h + TIP_ROOM > vh ? "above" : "below",
  ]);

  const sizeText = (r: Rect) => `${r.w} × ${r.h}`;
  /** Precision matters while an area is picked or an edge is dragged (also in stage 2). */
  const loupeOn = $derived(magnifier && !overBar && !!bitmap && !!cursor && !!at && !busy && ((selecting && !(video && aim === "window" && !drawing)) || gesture?.kind === "region" || gesture?.kind === "resize"));
  const loupePixel = $derived.by((): Point | null => {
    if (!cursor) return null;
    const tip = drawnTo?.point ?? cursor;
    const c = { x: Math.min(tip.x, frameSize.w - 1), y: Math.min(tip.y, frameSize.h - 1) };
    return gesture?.kind === "resize" && host.frame ? handlePixel(host.frame, gesture.handle, c) : c;
  });
  /** The colour under the cursor — while nothing is being drawn. */
  const loupeColor = $derived(loupeOn && !drawing && gesture?.kind !== "resize" && loupePixel ? colorAt(loupePixel) : null);
  const loupeCaption = $derived.by(() => {
    if (!loupePixel || gesture?.kind === "resize") return ""; // the frame's own chip says the size
    if (drawing) return session?.dimensions ? sizeText(drawing) : "";
    return loupeColor ?? "";
  });
  /** The live size: of the hovered window inside its corner, of the area being drawn above it (the
   *  magnifier's caption says it when it is on). */
  const sizeTag = $derived.by(() => {
    if (!session?.dimensions || busy) return null;
    if (drawing && drawingView) return loupeOn ? null : { text: sizeText(drawing), box: drawingView, inside: drawingView.y < 40 };
    return hover && hole ? { text: sizeText(hover), box: hole, inside: true } : null;
  });

  const probe = typeof OffscreenCanvas === "undefined" ? null : new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true });
  function colorAt(p: Point): string | null {
    if (!bitmap || !probe) return null;
    probe.drawImage(bitmap, p.x, p.y, 1, 1, 0, 0, 1, 1);
    return hexOf(probe.getImageData(0, 0, 1, 1).data);
  }

  const rootCursor = $derived(
    busy
      ? "wait"
      : gesture?.kind === "resize"
        ? HANDLE_CURSOR[gesture.handle]
        : gesture?.kind === "move"
          ? "move"
          : gesture
            ? "crosshair"
            : "default",
  );

  // ── session lifecycle ──

  function reportStage(id: number, stage: ShotStage): void {
    void shotStage(id, stage).catch((e) => console.warn("[capture] shot_stage", stage, e));
  }

  // `shot_stage` (W7-R4): Rust follows the cursor to another monitor only on `select`, so the
  // stage goes out as soon as a selection starts in stage 1 (a press, an area from the keyboard)
  // and comes back to `select` when it is abandoned — `reportedStage`. One report per change.
  let reported: { id: number; stage: ShotStage } | null = null;
  $effect(() => {
    const id = host.sessionId;
    const want = reportedStage(host, gesture !== null || kbAnchor !== null);
    if (id === null || want === null) {
      reported = null;
      return;
    }
    if (reported?.id === id && reported.stage === want) return;
    reported = { id, stage: want };
    reportStage(id, want);
  });

  function dropBitmap(): void {
    bitmap?.close();
    bitmap = null;
  }

  function clearNotice(): void {
    if (noticeTimer) clearTimeout(noticeTimer);
    noticeTimer = null;
    notice = null;
    armedAt = null;
  }

  function showNotice(n: NoticeData, ms: number): void {
    if (noticeTimer) clearTimeout(noticeTimer);
    notice = n;
    noticeTimer = setTimeout(clearNotice, ms);
  }

  function showError(message: string): void {
    armedAt = null;
    showNotice({ kind: "error", message }, ERROR_MS);
  }

  /** Forget the pointer, the keys and the notices (a new session, a monitor change, the end). */
  function resetInput(): void {
    gesture = null;
    kbAnchor = null;
    editorGesture = false;
    sizing = false;
    clearNotice();
  }

  /** The session is over (committed, cancelled, `shot:end`): nothing stays in memory. */
  function toIdle(): void {
    ended = Math.max(ended, host.sessionId ?? 0);
    resetInput();
    host = IDLE;
    pickedWindow = null;
    overBar = false;
    session = null;
    dropBitmap();
    editorDoc = null;
    editorState = null;
    editor = undefined;
    cursor = null;
    cursorView = null;
  }

  function applySession(s: ShotSession): void {
    const change = sessionChange(session, host.stage, s, ended);
    if (change === "ignore") return;
    const frameChanged = !session || session.monitor.frameUrl !== s.monitor.frameUrl;
    resetInput();
    if (change === "new") {
      host = begin(s);
      magnifier = s.magnifier;
      zoom = LOUPE_DEFAULT_ZOOM;
      editorState = createEditorState();
      editor = undefined;
      ocrOff = false;
      aim = "window";
      pickedWindow = null;
      void ocrStatus()
        .then((st) => (ocrOff = !st.available))
        .catch(() => (ocrOff = false));
      void settingsGet()
        .then(({ screenshot: { copy, save, recordMic, recordSound } }) => {
          doneHint = t(`capture.v12.done.${copy && save ? "copySave" : copy ? "copy" : save ? "save" : "plain"}`);
          mic = recordMic;
          sound = recordSound;
        })
        .catch((e) => console.warn("[capture] settings_get", e));
    }
    if (frameChanged) dropBitmap();
    session = s;
    editorDoc = emptyDoc(s.monitor.width, s.monitor.height, s.monitor.scale);
    if (s.cursor) {
      cursor = s.cursor;
      cursorView = null; // the old monitor's
    } else cursor = cursorView ? framePoint(cursorView, viewScale({ w: s.monitor.width, h: s.monitor.height }, view), { w: s.monitor.width, h: s.monitor.height }) : null;
  }

  async function onFrameLoad(e: Event): Promise<void> {
    const img = e.currentTarget as HTMLImageElement;
    const want = session?.monitor.frameUrl;
    try {
      const bmp = await createImageBitmap(img);
      if (!session || session.monitor.frameUrl !== want) return bmp.close();
      dropBitmap();
      bitmap = bmp;
    } catch (err) {
      console.error("[capture] frame decode failed", err);
      showError(t("capture.error.frame"));
    }
  }

  function onFrameError(): void {
    console.error("[capture] frame failed to load", session?.monitor.frameUrl);
    showError(t("capture.error.frame"));
  }

  onMount(() => {
    let alive = true;
    const offs: (() => void)[] = [];
    const keep = (p: Promise<() => void>) => void p.then((off) => (alive ? offs.push(off) : off()));
    keep(onShotSession((s) => applySession(s)));
    keep(
      onShotEnd((p) => {
        if (host.sessionId === null || p.sessionId === host.sessionId) toIdle();
      }),
    );
    void shotSession()
      .then((s) => alive && s && applySession(s))
      .catch((e) => console.error("[capture] shot_session failed", e));
    return () => {
      alive = false;
      offs.forEach((off) => off());
      if (noticeTimer) clearTimeout(noticeTimer);
      bitmap?.close();
    };
  });

  // ── choosing, committing, closing ──

  /** A target was chosen (window, area, monitor, last area; a new area in stage 2). */
  function pick(rect: Rect | null, flip = false, windowId = 0): void {
    const r = rect && snapRect(rect, frameSize);
    pickedWindow = r && windowId ? { id: windowId, rect: r } : null;
    gesture = null;
    kbAnchor = null;
    if (!r || host.sessionId === null) return;
    const { state, commit: action } = choose(host, r, flip);
    host = state;
    if (action) void commit(action);
  }

  /** The target at a point: a click or Enter. Choosing an area to record, only a drag counts. */
  function pickAt(p: Point, flip = false): void {
    if (video && aim === "area") return;
    pick(targetRect(p), flip, (video && session && targetAt(session.windows, p.x, p.y, true)?.id) || 0);
  }

  function setVideo(on: boolean): void {
    if (gesture || kbAnchor || isMac) return;
    host = switchMode(host, on);
    editorGesture = false;
    sizing = false;
  }

  /** Screen / window / area: the screen is chosen at once, the others are picked next. */
  function setTarget(next: RecordTarget): void {
    if (busy) return;
    aim = next;
    sizing = false;
    if (next === "screen") pick(fullRect(frameSize));
    else host = reselect(host);
  }

  /** Back to choosing. The screen has nothing to choose, so it gives way to the window. */
  function reaim(): void {
    host = reselect(host);
    if (aim === "screen") aim = "window";
  }

  /** Ctrl+C / Ctrl+S in stage 1: the highlighted target, without stage 2. */
  function take(action: ShotAction): void {
    const r = snapRect(drawing ?? targetRect(cursor ?? center), frameSize);
    if (!r || host.stage !== "select" || host.mode !== "region") return;
    gesture = null;
    kbAnchor = null;
    host = { ...host, frame: r };
    void commit(action);
  }

  async function copyColor(): Promise<void> {
    const c = loupePixel && colorAt(loupePixel);
    if (!c) return;
    try {
      await textCopy(c);
      showNotice({ kind: "color", color: c }, COLOR_MS);
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  /** The commit in flight (its timer and its answer check that they are still the current one). */
  let attempt = 0;

  async function commit(action: ShotAction): Promise<void> {
    const next = startCommit(host, action);
    const rect = next?.frame ? snapRect(next.frame, frameSize) : null;
    if (!next || !rect || !session) return;
    const id = next.sessionId!;
    const mine = ++attempt;
    host = next;
    gesture = null;
    sizing = false;
    clearNotice();
    // W8-A: no answer in 15 s (a hung clipboard or disk) → back to the stage, Esc / Cancel work again
    const timer = setTimeout(() => {
      // Rust closes the overlay first, then may wait for a dialog: only an overlay still open is stuck
      if (attempt !== mine || host.sessionId !== id) return;
      attempt++; // a late failure of this commit says nothing more
      host = commitTimedOut(host, id);
      showError(t("capture.error.timeout"));
    }, COMMIT_TIMEOUT_MS);
    try {
      // the frame-relative document goes with every picture action (W8-A: also without objects —
      // its `unit` is the monitor scale the editor window draws with later); text reads the screen
      const base = editor?.doc() ?? editorDoc ?? emptyDoc(frameSize.w, frameSize.h, session.monitor.scale);
      const doc = action === "text" ? null : frameDoc(base, rect);
      let header = commitHeader(id, rect, action, doc, null);
      let rgba: Uint8Array | null = null;
      // the drawing goes as the flattened crop (§18.4)
      if (doc?.objects.length && editor) {
        const px = await editor.exportRGBA(rect);
        header = commitHeader(id, rect, action, doc, { width: px.width, height: px.height });
        rgba = px.data;
      }
      await shotCommit(header, rgba);
      // also a late answer: Rust took and closed the session, the overlay is done
      if (host.sessionId === id) toIdle();
    } catch (e) {
      console.error("[capture] shot_commit failed", e);
      if (attempt !== mine || host.sessionId !== id) return;
      host = commitFailed(host);
      showError(`${t("capture.error.commit")} ${errorMessage(e)}`);
    } finally {
      clearTimeout(timer);
      if (attempt === mine) attempt++;
    }
  }

  /** "Record": Rust closes the overlay and counts down. */
  async function record(): Promise<void> {
    const next = startRecord(host);
    if (!next?.frame) return;
    const id = next.sessionId!;
    const mine = ++attempt;
    host = next;
    gesture = null;
    sizing = false;
    clearNotice();
    const timer = setTimeout(() => {
      if (attempt !== mine || host.sessionId !== id) return;
      attempt++;
      host = commitTimedOut(host, id);
      showError(t("capture.video.failed"));
    }, COMMIT_TIMEOUT_MS);
    try {
      await recordStart({ sessionId: id, rect: next.frame, ...recordTarget(next.frame, pickedWindow, frameSize), mic, sound });
      if (host.sessionId === id) toIdle();
    } catch (e) {
      console.error("[capture] record_start failed", e);
      if (attempt !== mine || host.sessionId !== id) return;
      host = commitFailed(host);
      showError(errorCode(e) === "busy" ? t("capture.video.running") : `${t("capture.video.failed")} ${errorMessage(e)}`);
    } finally {
      clearTimeout(timer);
      if (attempt === mine) attempt++;
    }
  }

  async function cancelSession(): Promise<void> {
    const id = host.sessionId;
    if (id === null || busy) return;
    try {
      await shotCancel(id);
      if (host.sessionId === id) toIdle();
    } catch (e) {
      console.error("[capture] shot_cancel failed", e);
      showError(`${t("capture.error.cancel")} ${errorMessage(e)}`);
    }
  }

  /** Arm "Close without saving?"; a second Esc (or Cancel) within 3 s closes. */
  function armClose(now: number): void {
    showNotice({ kind: "confirm" }, CONFIRM_MS);
    armedAt = now;
  }

  /** Esc: the host's gesture → the editor's steps → close (asking first when something is drawn). */
  function escape(): void {
    if (sizing) {
      sizing = false;
      return;
    }
    const now = Date.now();
    const hostGesture = gesture !== null || kbAnchor !== null;
    const st = editorState;
    const untouched = host.stage === "frame" && !!st && !st.cheatsheet && !st.colorOpen && !st.typing && !st.busy && !editor?.hasObjects();
    const out = escapeLadder({
      hostGesture,
      untouched,
      editorEscaped: !hostGesture && !untouched && inFrame && !!editor?.escape(),
      hasObjects: inFrame && !!editor?.hasObjects(),
      armedAt,
      now,
    });
    if (out === "gesture") cancelGesture();
    else if (out === "reselect") reaim();
    else if (out === "arm") armClose(now);
    else if (out === "cancel") void cancelSession();
  }

  /** The Cancel button / the editor's `close` intent: only the last step of the ladder. */
  function requestClose(): void {
    const now = Date.now();
    const out = escapeLadder({ hostGesture: false, editorEscaped: false, hasObjects: inFrame && !!editor?.hasObjects(), armedAt, now });
    if (out === "arm") armClose(now);
    else void cancelSession();
  }

  function cancelGesture(): void {
    const g = gesture;
    if (g?.kind === "move" || g?.kind === "resize") host = { ...host, frame: g.start };
    gesture = null;
    kbAnchor = null;
  }

  function onPanelAction(a: PanelAction): void {
    if (a === "cancel") requestClose();
    else void commit(a);
  }

  function onIntent(i: EditorIntent): void {
    if (i === "close") requestClose();
    else void commit(i);
  }

  // ── pointer ──

  function track(e: PointerEvent): void {
    byKey = false;
    cursorView = { x: e.clientX, y: e.clientY };
    cursor = framePoint(cursorView, k, frameSize);
    shiftHeld = e.shiftKey;
    altHeld = e.altKey;
    ctrlHeld = e.ctrlKey;
  }

  /** The start of a possible new area: its first corner catches on a border too. */
  function press(e: PointerEvent): void {
    grab(e, { kind: "press", id: e.pointerId, down: cursorView!, anchor: catchAt(cursor!).point });
  }

  /** Host gestures capture on the root, so they survive the shade boxes changing under them. */
  function grab(e: PointerEvent, g: Gesture): void {
    try {
      root?.setPointerCapture(e.pointerId);
    } catch {
      // the pointer is already gone (released before the handler ran): the window listeners still see it
    }
    gesture = g;
  }

  function onSelectDown(e: PointerEvent): void {
    if (host.stage !== "select") return;
    if (e.button === 2) {
      // during a drag a right click cancels it; otherwise it closes — on release, so the button-up
      // never lands in the app below and opens its menu
      if (gesture) cancelGesture();
      else rightDown = true;
      return;
    }
    if (e.button !== 0) return;
    rightDown = false;
    track(e);
    kbAnchor = null;
    press(e);
  }

  /** May a drag outside the frame start a new area? Without a drawing tool, or while nothing is
   *  drawn yet (SPEC §9.2). */
  const canRedraw = () => !editor || editor.tool() === "select" || !editor.hasObjects();

  function onOutsideDown(e: PointerEvent): void {
    if (host.stage !== "frame" || !frameView || !host.frame) return;
    if (e.button === 2) {
      if (gesture) cancelGesture();
      return;
    }
    if (e.button !== 0) return;
    sizing = false;
    track(e);
    const hit = hitFrame(cursorView!, frameView, view);
    if (hit.kind === "handle") onHandle(hit.handle, e);
    else if (hit.kind === "band") onMove(e, false);
    else if (hit.kind === "outside" && canRedraw()) press(e);
  }

  function onOutsideMove(e: PointerEvent): void {
    if (gesture || !frameView) return;
    const hit = hitFrame({ x: e.clientX, y: e.clientY }, frameView, view);
    outsideCursor = hit.kind === "band" ? "move" : hit.kind === "handle" ? HANDLE_CURSOR[hit.handle] : canRedraw() ? "crosshair" : "default";
  }

  function onHandle(handle: Handle, e: PointerEvent): void {
    if (host.stage !== "frame" || !host.frame || e.button !== 0) return;
    track(e);
    sizing = false;
    resizedTo = null;
    grab(e, { kind: "resize", id: e.pointerId, down: cursorView!, start: host.frame, handle });
  }

  /** The band around the frame or its chip (`chip`: a press without a drag opens the exact size). */
  function onMove(e: PointerEvent, chip: boolean): void {
    if (host.stage !== "frame" || !host.frame || e.button !== 0) return;
    track(e);
    grab(e, { kind: "move", id: e.pointerId, down: cursorView!, start: host.frame, chip });
  }

  function onPointerMove(e: PointerEvent): void {
    if (!session) return;
    // A right press while a host gesture holds the left button arrives as a pointermove with
    // `button === 2` — Pointer Events send no second pointerdown for a chorded press (W7-R3, as in
    // the editor): it cancels the gesture (SPEC §9.2 "a right click cancels the gesture").
    if (gesture && secondaryPress(e)) return cancelGesture();
    // An editor gesture whose release never reached this window (let go over another monitor)
    // would keep the panel see-through and click-through: no button held = it is over (W7-R4).
    if (editorGesture && (e.buttons & 1) === 0) editorGesture = false;
    const g = gesture;
    if (g && g.id === e.pointerId && e.buttons === 0) return finishGesture(e); // released outside the window
    track(e);
    if (!g || g.id !== e.pointerId) return;
    const at = cursorView!;
    const c = cursor!;
    if (g.kind === "press") {
      if (isDrag(g.down, at)) gesture = { kind: "region", id: g.id, anchor: g.anchor, last: c };
    } else if (g.kind === "region") {
      // Space held: the area moves with the cursor instead of growing
      const anchor = spaceHeld ? clampPoint({ x: g.anchor.x + c.x - g.last.x, y: g.anchor.y + c.y - g.last.y }, frameSize) : g.anchor;
      gesture = { ...g, anchor, last: c };
    } else followFrame(g, at);
  }

  /** The frame follows a move or a resize; again when Shift or Alt changes on the way. */
  function followFrame(g: Extract<Gesture, { kind: "move" | "resize" }>, to: Point): void {
    let dx = Math.round((to.x - g.down.x) * k.kx);
    let dy = Math.round((to.y - g.down.y) * k.ky);
    // the chip is also a button: a hand's tremble is not a move
    if (g.kind === "move" && g.chip && sameRect(host.frame, g.start) && !isDrag(g.down, to)) return;
    if (g.kind === "resize") {
      const from = { x: g.start.x + (g.handle.includes("e") ? g.start.w : 0), y: g.start.y + (g.handle.includes("s") ? g.start.h : 0) };
      const free = ctrlHeld || shiftHeld || altHeld || !session;
      resizedTo = free ? null : magnetHandle(session!.windows, g.handle, { x: from.x + dx, y: from.y + dy }, framePoint(to, k, frameSize), reach, frameSize);
      if (resizedTo) {
        dx = resizedTo.point.x - from.x;
        dy = resizedTo.point.y - from.y;
      }
    }
    const frame = g.kind === "move" ? moveRect(g.start, dx, dy, frameSize) : resizeWith(g.start, g.handle, dx, dy, { ratio: shiftHeld, fromCenter: altHeld }, frameSize);
    host = { ...host, frame };
  }

  function modifiersChanged(): void {
    if (gesture?.kind === "resize" && cursorView) followFrame(gesture, cursorView);
  }

  function finishGesture(e: PointerEvent): void {
    const g = gesture;
    if (!g) return;
    if (root?.hasPointerCapture(e.pointerId)) root.releasePointerCapture(e.pointerId);
    if (g.kind === "press") {
      gesture = null;
      if (host.stage === "select") pickAt(cursor ?? g.anchor, ctrlHeld); // a click: the window under it
    } else if (g.kind === "region") {
      pick(regionFrom(g.anchor, drawnTo?.point ?? cursor ?? g.last, { square: shiftHeld, fromCenter: altHeld }, frameSize), ctrlHeld);
    } else {
      if (g.kind === "move" && g.chip && sameRect(host.frame, g.start) && !isDrag(g.down, cursorView ?? g.down)) sizing = !sizing;
      gesture = null;
    }
  }

  function onPointerUp(e: PointerEvent): void {
    if (e.button === 0) editorGesture = false;
    if (e.button === 2 && rightDown) {
      rightDown = false;
      if (host.stage === "select" && !gesture) void cancelSession();
      return;
    }
    if (!gesture || gesture.id !== e.pointerId) return;
    track(e);
    finishGesture(e);
  }

  function onPointerCancel(e: PointerEvent): void {
    editorGesture = false;
    if (gesture?.id === e.pointerId) cancelGesture();
  }

  function onEditorDown(e: PointerEvent): void {
    sizing = false;
    if (e.button === 0) editorGesture = true;
  }

  function onWheel(e: WheelEvent): void {
    if (e.deltaY === 0) return;
    if (loupeOn) {
      e.preventDefault();
      zoom = zoomBy(zoom, e.deltaY < 0 ? 1 : -1);
    } else if (inFrame && !busy && !anyGesture) wheelSize(e);
  }

  /** The wheel at the frame — the thickness of the tool, and of what was just drawn (rule 4). One
   *  notch of a mouse is one step; a touchpad adds its small moves up. */
  let wheelSum = 0;
  let wheelAt = 0;
  function wheelSize(e: WheelEvent): void {
    const st = editorState;
    if (!st?.style || st.cheatsheet || st.colorOpen || !st.props.includes("size")) return;
    e.preventDefault();
    if (e.timeStamp - wheelAt > 250 || Math.sign(e.deltaY) !== Math.sign(wheelSum)) wheelSum = 0;
    wheelAt = e.timeStamp;
    wheelSum += e.deltaMode === 1 ? e.deltaY * 33 : e.deltaY;
    if (Math.abs(wheelSum) < WHEEL_NOTCH) return;
    const steps = Math.trunc(wheelSum / WHEEL_NOTCH); // a fast spin arrives as one big move
    const size = clamp(st.style.size - steps, 1, 5) as Size;
    wheelSum = 0;
    if (size !== st.style.size) st.setProp("size", size);
  }

  // ── keys (KeyboardEvent.code — the Russian layout too) ──

  const isEditable = (el: EventTarget | null) =>
    el instanceof HTMLElement && (el.isContentEditable || el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement);

  function moveCursor(p: Point): void {
    cursor = clampPoint(p, frameSize);
    cursorView = toView({ x: cursor.x + 0.5, y: cursor.y + 0.5 }, k);
  }

  /** Enter in stage 1: what is highlighted — the area begun from the keyboard (an empty one — the
   *  target under the cursor), else that target. */
  function keyboardEnter(): void {
    const c = cursor ?? center;
    const r = kbAnchor && regionFrom(kbAnchor, c, { square: false, fromCenter: false }, frameSize);
    if (r && r.w >= 1 && r.h >= 1) pick(r);
    else pickAt(c);
  }

  /** Space without a mouse drag: drops the area's first corner at the cursor. */
  function dropCorner(): void {
    if (kbAnchor) return;
    const c = cursor ?? center;
    kbAnchor = c;
    moveCursor(c);
  }

  function selectKey(e: KeyboardEvent): boolean {
    const plain = !e.ctrlKey && !e.altKey && !e.metaKey;
    if (e.code === "Escape") {
      escape();
      return true;
    }
    if (e.code === "Space") {
      if (gesture) spaceHeld = true; // moves the area being drawn
      else dropCorner();
      return true;
    }
    if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && (e.code === "KeyC" || e.code === "KeyS")) {
      take(e.code === "KeyC" ? "copy" : "save");
      return true;
    }
    if (!plain) return false;
    if (e.code === "Enter" || e.code === "NumpadEnter") {
      if (!gesture) keyboardEnter();
      return true;
    }
    const d = arrowDelta(e.code);
    if (d) {
      const step = e.shiftKey ? 10 : 1;
      const c = cursor ?? center;
      moveCursor({ x: c.x + d.x * step, y: c.y + d.y * step });
      return true;
    }
    if (e.shiftKey || gesture) return false;
    switch (e.code) {
      case "KeyF":
        pick(fullRect(frameSize));
        return true;
      case "KeyR":
        if (session?.lastRegion) pick(session.lastRegion);
        return true;
      case "KeyC":
        void copyColor();
        return true;
      case "KeyM":
        magnifier = !magnifier;
        return true;
      case "KeyV":
        if (host.mode !== "text") setVideo(!video);
        return true;
      default:
        return false;
    }
  }

  function frameKey(e: KeyboardEvent): boolean {
    // the host's own drag: Esc cancels it, Space moves a new area; nothing reaches the editor
    if (gesture) {
      if (e.code === "Escape") cancelGesture();
      else if (e.code === "Space") spaceHeld = true;
      return true;
    }
    if (!video && editor?.handleKey(e)) return true; // the editor first (§18.7)
    if (e.code === "Escape") {
      escape();
      return true;
    }
    if (isEditable(e.target)) return false;
    const ctrl = e.ctrlKey && !e.metaKey;
    let action: ShotAction | null = null;
    if ((e.code === "Enter" || e.code === "NumpadEnter") && !ctrl && !e.altKey && !e.shiftKey) {
      if (e.target instanceof HTMLButtonElement) return false; // a keyboard-focused button: Enter presses it
      if (video) {
        void record();
        return true;
      }
      action = "done";
    } else if (ctrl && !e.altKey) {
      if (e.code === "KeyC" && !e.shiftKey) action = "copy";
      else if (e.code === "KeyS") action = e.shiftKey ? "save_as" : "save";
      else if (e.code === "KeyP" && !e.shiftKey) action = "pin";
    }
    if (video) {
      if (action) return true;
      if (e.code === "KeyV" && !ctrl && !e.altKey && !e.shiftKey) {
        setVideo(false);
        return true;
      }
    }
    if (action) {
      void commit(action);
      return true;
    }
    // Arrows the editor did not take (nothing selected) move the frame, with or without Ctrl; Alt+arrows resize it (Shift — 10 px). Not Ctrl+Alt+arrows:
    // some Intel graphics drivers rotate the screen on it (INT-5).
    const d = arrowDelta(e.code);
    const mode = e.altKey && !ctrl ? "resize" : e.altKey ? null : "move";
    if (d && mode && host.frame) {
      host = { ...host, frame: nudgeRect(host.frame, d, e.shiftKey ? 10 : 1, mode, frameSize) };
      return true;
    }
    return false;
  }

  /** A held key repeats: it must not run on through the steps — Esc past the "Close without
   *  saving?" question, Enter from the window straight into Done, a second Ctrl+C. */
  function oncePerPress(e: KeyboardEvent): boolean {
    if (!e.repeat) return false;
    if (e.code === "Escape") return true;
    if (isEditable(e.target)) return false;
    if (host.stage === "select") return !arrowDelta(e.code);
    return e.code === "Enter" || e.code === "NumpadEnter" || (e.ctrlKey && ["KeyC", "KeyS", "KeyP"].includes(e.code));
  }

  /** The window is up but the page has no session (its event was lost): Esc still closes it. */
  function closeUnknown(): boolean {
    void shotSession()
      .then((s) => s && shotCancel(s.id))
      .catch((e) => console.error("[capture] closing an unknown session failed", e));
    return true;
  }

  function onKeydown(e: KeyboardEvent): void {
    byKey = true;
    if (e.key === "Control") ctrlHeld = true;
    if (e.key === "Shift") shiftHeld = true;
    if (e.key === "Alt") {
      altHeld = true;
      e.preventDefault(); // no menu-key behaviour in the webview
    }
    if (e.isComposing) return;
    modifiersChanged();
    let handled = false;
    if (oncePerPress(e)) handled = true;
    else if (host.stage === "committing") handled = true;
    else if (host.stage === "frame") handled = frameKey(e);
    else if (host.stage === "select") handled = selectKey(e);
    else if (e.code === "Escape") handled = closeUnknown();
    // WebView2 browser keys (reload, print, …) never run here (FIX-15)
    if (handled || isBrowserShortcut(e, { find: true })) e.preventDefault();
  }

  function onKeyup(e: KeyboardEvent): void {
    if (e.key === "Control") ctrlHeld = false;
    if (e.key === "Shift") shiftHeld = false;
    if (e.key === "Alt") {
      altHeld = false;
      e.preventDefault();
    }
    if (e.code === "Space") spaceHeld = false;
    modifiersChanged();
  }

  function onBlur(): void {
    shiftHeld = false;
    altHeld = false;
    ctrlHeld = false;
    spaceHeld = false;
    rightDown = false;
  }
</script>

<svelte:window
  bind:innerWidth={vw}
  bind:innerHeight={vh}
  onkeydown={onKeydown}
  onkeyup={onKeyup}
  onblur={onBlur}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onpointercancel={onPointerCancel}
  oncontextmenu={(e) => e.preventDefault()}
  ondragenter={refuseDrop}
  ondragover={refuseDrop}
  ondrop={refuseDrop}
/>

{#if session}
  <div bind:this={root} class="capture" class:capture--still={byKey} style="cursor:{rootCursor}" onwheel={onWheel} role="application" aria-label={t("capture.label")} aria-busy={busy}>
    <!-- keyed: on another monitor the old picture must go at once, not when the new one has loaded -->
    {#key session.monitor.frameUrl}<img class="frame" crossorigin="anonymous" src={session.monitor.frameUrl} alt="" draggable="false" onload={onFrameLoad} onerror={onFrameError} />{/key}

    {#if inFrame && !video && bitmap && editorState && editorDoc}
      {#key host.sessionId}
        <div class="editor-host" onpointerdowncapture={onEditorDown} role="presentation">
          <Editor bind:this={editor} state={editorState} base={bitmap} doc={editorDoc} mode="overlay" clip={host.frame} onintent={onIntent} />
        </div>
      {/key}
    {/if}

    <Shade
      {hole}
      {view}
      ring={drawing || selecting ? "hover" : "frame"}
      dim={inFrame ? DIM_FRAME : DIM_SELECT}
      interactive={inFrame}
      cursor={busy ? "wait" : outsideCursor}
      onpointerdown={onOutsideDown}
      onpointermove={onOutsideMove}
    />

    {#if selecting}
      <div class="surface" class:surface--busy={busy} onpointerdown={onSelectDown} role="presentation"></div>
    {/if}

    {#if inFrame && video && frameView}
      <div
        class="grab"
        style="left:{frameView.x}px; top:{frameView.y}px; width:{frameView.w}px; height:{frameView.h}px"
        title={t("capture.video.move")}
        onpointerdown={(e) => onMove(e, false)}
        role="presentation"
      ></div>
    {/if}

    {#each guides as g (g.vertical)}
      <div class="guide" class:guide--v={g.vertical} style="left:{g.x}px; top:{g.y}px; {g.vertical ? 'height' : 'width'}:{g.len}px" aria-hidden="true"></div>
    {/each}

    {#if sizeTag}
      <div class="size" class:size--inside={sizeTag.inside} style="left:{Math.max(8, Math.min(sizeTag.box.x, vw - 140))}px; top:{sizeTag.box.y}px">
        {sizeTag.text}
      </div>
    {/if}

    {#if loupeOn && bitmap && loupePixel && at}
      <Loupe {bitmap} pixel={loupePixel} {at} {view} cell={zoom} density={k.kx} caption={loupeCaption} color={loupeColor} />
    {/if}

    {#if selecting && !busy}
      <HintBar mode={kbAnchor ? "keyboard" : drawing ? "draw" : "pick"} text={host.mode === "text"} video={video ? (aim === "area" ? "area" : "window") : null} low={modeBar} last={!!session.lastRegion} quick={host.quick} side={hintSide(at, drawingView, view)} />
    {/if}

    {#if inFrame && frameView && !drawing}
      <FrameChrome frame={frameView} {view} size={session.dimensions && host.frame ? sizeText(host.frame) : null} {sizing} rect={host.frame!} bounds={frameSize} avoid={panelRect} {busy} gesture={anyGesture} onhandle={onHandle} onchip={(e) => onMove(e, true)} onsize={(r) => (host = { ...host, frame: r })} onsizeclose={() => (sizing = false)} />
      {#if video}
        <RecordPanel x={docked.x} y={docked.y} ghost={panelGhost} passthrough={anyGesture} {busy} bind:mic bind:sound bind:width={panelW} bind:height={panelH} onstart={() => void record()} oncancel={() => void cancelSession()} />
      {:else}
        <Panel
          editor={bitmap ? editorState : null}
          x={docked.x}
          y={docked.y}
          {tips}
          ghost={panelGhost}
          passthrough={anyGesture}
          {busy}
          {ocrOff}
          {doneHint}
          measuring={!panelW}
          bind:width={panelW}
          bind:height={panelH}
          onaction={onPanelAction}
        />
      {/if}
    {/if}

    {#if modeBar}
      <ModeBar {video} target={inFrame && host.frame ? recordTarget(host.frame, pickedWindow, frameSize).target : aim} hidden={modeBarAway} bind:over={overBar} onmode={setVideo} ontarget={setTarget} />
    {/if}

    {#if inFrame && !video && editorState?.cheatsheet}<Cheatsheet state={editorState} />{/if}

    {#if notice}
      <Notice {notice} low={modeBar && !modeBarAway} onclose={clearNotice} onconfirm={() => void cancelSession()} />
    {/if}
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
    user-select: none;
  }
  .capture {
    position: fixed;
    inset: 0;
    overflow: hidden;
    touch-action: none;
  }
  .frame {
    position: fixed;
    inset: 0;
    z-index: 0;
    width: 100%;
    height: 100%;
    object-fit: fill;
    pointer-events: none;
    user-select: none;
  }
  .editor-host {
    position: fixed;
    inset: 0;
    z-index: 1;
  }
  .surface {
    position: fixed;
    inset: 0;
    z-index: 4;
    cursor: crosshair;
    touch-action: none;
  }
  .grab {
    position: fixed;
    z-index: 1;
    cursor: move;
    touch-action: none;
  }
  .surface--busy {
    cursor: wait;
  }
  .capture--still :global(:is(.shade path, .panel)) {
    transition: none;
  }
  /* the window border an edge has caught on: a hairline that reads on any picture */
  .guide {
    position: fixed;
    z-index: 5;
    height: 1px;
    margin-top: -0.5px;
    background: var(--color-white);
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--color-black) 45%, transparent);
    pointer-events: none;
  }
  .guide--v {
    width: 1px;
    margin: 0 0 0 -0.5px;
  }
  /* live W × H (Settings → "Show sizes"): above the drawn area's corner, inside the hovered window's */
  .size {
    position: fixed;
    z-index: 6;
    display: inline-flex;
    align-items: center;
    height: var(--h-sm);
    padding: 0 10px;
    border-radius: 999px;
    background: var(--color-raised);
    box-shadow: var(--shadow-over);
    color: var(--color-ink);
    font-family: var(--font-mono);
    font-size: var(--text-meta);
    font-weight: 500;
    white-space: nowrap;
    transform: translateY(calc(-100% - 8px));
    pointer-events: none;
  }
  .size--inside {
    transform: translate(8px, 8px);
  }
</style>
