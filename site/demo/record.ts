// The recording demo: the app's own overlay in "Video", its bar with the time and its card
// (src/windows/{capture,recorder,shots}) over a desktop where something moves. A window is recorded,
// and the film is dragged into a chat, where it plays: what was recorded, frame by frame.
import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import "./demo.css";
import { mount, unmount } from "svelte";
import { initAppearance } from "$lib/appearance";
import { trackInput } from "$lib/motion/input";
import Capture from "../../src/windows/capture/Capture.svelte";
import Recorder from "../../src/windows/recorder/Recorder.svelte";
import Shots from "../../src/windows/shots/Shots.svelte";
import largeEn from "../media/desk-record-large-en.webp";
import largeRu from "../media/desk-record-large-ru.webp";
import smallEn from "../media/desk-record-small-en.webp";
import smallRu from "../media/desk-record-small-ru.webp";
import { lang, loop, Mouse, shortcut, small, wait } from "./act";
import { HOME, paint, Table, type Frame } from "./balls";
import windows from "./desk.json";
import { capture, dropped, stopped } from "./shots";

const DESK = small ? { en: smallEn, ru: smallRu }[lang] : { en: largeEn, ru: largeRu }[lang];
/** The window with the marbles, topmost, without its title bar. */
const HEADER = 40;
const [win, chat] = windows.record[small ? "small" : "large"].map(({ x, y, w, h }) => ({ x: x / 2, y: y / 2, w: w / 2, h: h / 2 }));
const table = { x: win.x, y: win.y + HEADER, w: win.w, h: win.h - HEADER };

document.body.style.setProperty("--wall", `url(${DESK})`);
const canvas = (w: number, h: number, scale: number) => Object.assign(document.createElement("canvas"), { width: w * scale, height: h * scale });
const live = canvas(table.w, table.h, 2);
live.className = "table";
live.style.cssText = `left:${table.x}px;top:${table.y}px;width:${table.w}px;height:${table.h}px`;
document.body.prepend(live);

initAppearance();
trackInput();
const app = document.getElementById("app")!;
mount(Shots, { target: app });
mount(Capture, { target: app });
/** The bar is a window of its own, under the recorded one (src-tauri/src/record/window.rs). */
const bar = document.createElement("div");
bar.className = "recorder";
bar.style.cssText = `left:${win.x + win.w / 2 - 170}px;top:${win.y + win.h + 12 - 24}px`;
document.body.append(bar);

const marbles = new Table(table.w / table.h);
/** The recording: the marbles of every frame and when it was. */
let film: { t: number; at: Frame }[] | null = null;
let since = 0;
let player: { canvas: HTMLCanvasElement; film: { t: number; at: Frame }[]; from: number } | null = null;

let last = performance.now();
const draw = (now: number) => {
  const dt = Math.min(0.034, Math.max(0.001, (now - last) / 1000));
  last = now;
  marbles.step(dt / 2);
  marbles.step(dt / 2);
  paint(live, marbles.at);
  film?.push({ t: now - since, at: [...marbles.at] });
  if (player) {
    const at = (now - player.from) % player.film.at(-1)!.t;
    paint(player.canvas, (player.film.find((f) => f.t >= at) ?? player.film[0]).at);
  }
  requestAnimationFrame(draw);
};
requestAnimationFrame(draw);

const url = async (of: HTMLCanvasElement) => URL.createObjectURL(await new Promise<Blob>((r) => of.toBlob((b) => r(b!), "image/jpeg", 0.9)));

/** The desktop as it is: the overlay freezes it. */
const desk = Object.assign(new Image(), { src: DESK });
await desk.decode();
async function freeze(): Promise<string> {
  const all = canvas(innerWidth, innerHeight, 2);
  const ctx = all.getContext("2d")!;
  ctx.drawImage(desk, 0, 0, all.width, all.height);
  // The window has round corners below.
  ctx.beginPath();
  ctx.roundRect(table.x * 2, table.y * 2, live.width, live.height, [0, 0, 24, 24]);
  ctx.clip();
  ctx.drawImage(live, table.x * 2, table.y * 2);
  return url(all);
}
/** The first picture of the film, with the title bar: a window is recorded whole. */
async function still(): Promise<string> {
  const one = canvas(win.w, win.h, 1);
  const ctx = one.getContext("2d")!;
  const k = desk.width / innerWidth;
  ctx.drawImage(desk, win.x * k, win.y * k, win.w * k, win.h * k, 0, 0, win.w, win.h);
  const first = canvas(table.w, table.h, 1);
  paint(first, film![0].at);
  ctx.drawImage(first, 0, HEADER);
  return url(one);
}

const mouse = new Mouse(small ? 160 : 1000, small ? 860 : 700);
const find = (selector: string) => document.querySelector<HTMLElement>(selector)!;
/** A place on the table, in the measure of the marbles. */
const on = (x: number, y: number): [number, number] => [table.x + x * table.h, table.y + y * table.h];
const hold = (x: number, y: number) => (marbles.hand = { x: (x - table.x) / table.h, y: (y - table.y) / table.h });

/** Takes the red marble, swings it and lets it go. */
async function play(): Promise<void> {
  await mouse.to(...on(HOME[0], HOME[1]), 650);
  mouse.onmove = hold;
  hold(mouse.x, mouse.y);
  await wait(150);
  await mouse.to(...on(0.34, 0.68), 420);
  await mouse.to(...on(0.62, 0.5), 200, 0);
  mouse.onmove = null;
  marbles.hand = null;
  await mouse.to(...on(0.8, 0.86), 700);
  await wait(1900);
}

void loop(async () => {
  document.querySelector(".message")?.remove();
  player = null;
  marbles.home = true;
  await wait(900);

  const frozen = await freeze();
  await shortcut(() => capture(mouse, frozen));
  await wait(900);
  await mouse.to(win.x + win.w * 0.62, win.y + win.h * 0.5, 900);
  await wait(500);
  await mouse.press();
  await wait(700);
  await mouse.click(find(".panel .choice input, .panel .choice button"));
  await wait(400);
  await mouse.click(find(".panel .start"));
  const recorder = mount(Recorder, { target: bar });
  await wait(2100);
  URL.revokeObjectURL(frozen);

  marbles.home = false;
  marbles.at = [...HOME];
  since = performance.now();
  film = [];
  await play();
  await mouse.click([...bar.querySelectorAll<HTMLElement>("button")].at(-1)!);
  const [picture, done] = [await still(), film!];
  film = null;
  await stopped(picture);
  void unmount(recorder);
  await wait(900);

  // Into the chat: the picture goes with the cursor, as Windows drags a file.
  const thumb = find(".card .thumb").getBoundingClientRect();
  await mouse.to(thumb.x + thumb.width * 0.5, thumb.y + thumb.height * 0.45, 800);
  await wait(350);
  const ghost = Object.assign(new Image(), { src: picture, className: "ghost" });
  mouse.onmove = (x, y) => {
    ghost.style.transform = `translate(${x - 75}px,${y - 55}px)`;
    if (!ghost.isConnected) document.body.append(ghost);
  };
  await mouse.drag(chat.x + chat.w * 0.6, chat.y + chat.h * 0.62, 950, -0.05);
  mouse.onmove = null;
  ghost.remove();
  dropped();

  const message = document.createElement("div");
  message.className = "message";
  const width = Math.min(280, chat.w - 90);
  message.style.cssText = `left:${chat.x + chat.w - 22 - width}px;top:${chat.y + 160}px;width:${width}px`;
  const screen = canvas(width, (width * table.h) / table.w, 2);
  message.append(screen);
  document.body.insertBefore(message, app);
  player = { canvas: screen, film: done, from: performance.now() };
  void mouse.to(small ? 160 : 1000, small ? 860 : 700, 900);
  await wait(6500);
  URL.revokeObjectURL(picture);
});
