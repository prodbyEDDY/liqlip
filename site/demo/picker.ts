// The clipboard demo: the app's own shelf (src/windows/picker) over a letter, used with the keyboard.
import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import "./demo.css";
import { mount } from "svelte";
import { initAppearance } from "$lib/appearance";
import { trackInput } from "$lib/motion/input";
import Picker from "../../src/windows/picker/Picker.svelte";
import wall from "../media/wall-clipboard.webp";
import { key, lang, loop, shortcut, small, type, wait } from "./act";
import { ADDRESS, PICTURES } from "./seed";

const T = {
  en: { name: "Letter", to: "Hi Anna,", first: "here is the place I told you about:", second: "And the address, as you asked.", find: "address" },
  ru: { name: "Письмо", to: "Анна, привет!", first: "Вот то место, про которое я рассказывал:", second: "И адрес, как ты просила.", find: "адрес" },
}[lang];

document.body.style.setProperty("--wall", `url(${wall})`);
document.body.insertAdjacentHTML(
  "afterbegin",
  `<div class="letter"><header>${T.name}<svg width="92" height="12" viewBox="0 0 92 12" fill="none" stroke="currentColor"><path d="M1 6h10M41 1.5h9v9h-9zM81 1l10 10M91 1 81 11"/></svg></header><main></main></div>`,
);
const page = document.querySelector<HTMLElement>(".letter main")!;
const caret = Object.assign(document.createElement("i"), { className: "caret" });
const line = (text = "") => {
  const p = document.createElement("p");
  p.textContent = text;
  p.append(caret);
  page.append(p);
  return p;
};
/** The person's own typing. */
const write = async (text: string) => {
  const p = line();
  for (const letter of text) {
    caret.before(letter);
    await wait(24);
  }
  return p;
};

initAppearance();
trackInput();
mount(Picker, { target: document.getElementById("app")! });

const search = () => document.querySelector<HTMLInputElement>("#app input")!;
/** Alt + V, as the app's mock listens to it: opens the shelf and closes it. */
const summon = () => key("KeyV", { altKey: true });
const press = (code: string) => key(code, {}, search());

await wait(500);
summon(); // the mock opens the shelf on load
// The shelf loads its pictures lazily; in the app they come from the disk at once.
await Promise.all([wait(400), ...Object.values(PICTURES).map((src) => Object.assign(new Image(), { src }).decode())]);

void loop(async () => {
  page.replaceChildren();
  line(T.to);
  await write(T.first);
  await wait(500);

  await shortcut(summon);
  await wait(1100);
  // The photo of the dunes is the sixth record: two rows of four, or three of two on a phone.
  for (const code of small ? ["ArrowDown", "ArrowDown", "ArrowRight"] : ["ArrowRight", "ArrowDown"]) {
    press(code);
    await wait(420);
  }
  await wait(500);
  press("Enter");
  await wait(160);
  const photo = Object.assign(new Image(), { src: PICTURES.dunes, className: "pasted" });
  page.append(photo);
  await wait(1300);
  await write(T.second);
  await wait(500);

  await shortcut(summon);
  await wait(800);
  await type(search(), T.find);
  await wait(1000);
  press("Enter");
  await wait(160);
  line(ADDRESS).className = "pasted";
  await wait(3600);
});
