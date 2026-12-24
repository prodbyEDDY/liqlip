// The screenshot demo: the app's own overlay (src/windows/capture) and thumbnail (src/windows/shots)
// over a drawn desktop, used with the mouse.
import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import "./demo.css";
import { mount } from "svelte";
import { initAppearance } from "$lib/appearance";
import { trackInput } from "$lib/motion/input";
import Capture from "../../src/windows/capture/Capture.svelte";
import Shots from "../../src/windows/shots/Shots.svelte";
import { loop, Mouse, shortcut, small, wait } from "./act";
import { capture, DESK } from "./shots";

document.body.style.setProperty("--wall", `url(${DESK})`);
initAppearance();
trackInput();
const app = document.getElementById("app")!;
mount(Shots, { target: app });
mount(Capture, { target: app });

const mouse = new Mouse(small ? 480 : 1060, small ? 860 : 560);
/** Points of the desktop: the corners of the shot, the arrow from … to the tallest bar, Thursday. */
const P = small
  ? { start: [54, 196], end: [646, 606], from: [180, 300], to: [288, 330], rest: [480, 860] }
  : { start: [270, 134], end: [952, 574], from: [430, 250], to: [560, 284], rest: [1060, 560] };

const button = (tool: string) => [...document.querySelectorAll<HTMLElement>(".tb__btn")].find((b) => b.getAttribute("aria-label")?.endsWith(`(${tool})`))!;
const done = () => [...document.querySelectorAll<HTMLElement>(".eb__main button")].at(-1)!;

void loop(async () => {
  await shortcut(() => capture(mouse));
  await wait(700);
  await mouse.to(small ? 120 : 200, small ? 850 : 640, 800);
  await wait(300);
  await mouse.to(P.start[0], P.start[1], 900);
  await wait(350);
  await mouse.drag(P.end[0], P.end[1], 1300);
  await wait(700);
  await mouse.click(button("A"));
  await wait(350);
  await mouse.to(P.from[0], P.from[1], 700);
  await mouse.drag(P.to[0], P.to[1], 600);
  await wait(700);
  await mouse.click(done());
  await wait(500);
  await mouse.to(P.rest[0], P.rest[1], 900);
  await wait(3800);
  const close = document.querySelector<HTMLElement>(".card .close");
  if (close) await mouse.click(close);
  await wait(900);
});
