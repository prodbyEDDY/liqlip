// What has been copied in the clipboard demo. Takes the place of the app's mock seed
// (src/lib/ipc/mock/seed.ts) in the demo build; the shape of the records is the same.
import { rng } from "$lib/ipc/mock/bus";
import { makeClip, metrics, previewOf, type MockClip, type MockDb } from "$lib/ipc/mock/seed";
import type { Kind } from "$lib/ipc/types";
import dunes from "./dunes.webp";
import sea from "./sea.webp";
import spheres from "./spheres.webp";
import { lang } from "./act";

export * from "$lib/ipc/mock/seed";

const L = {
  en: {
    apps: ["Browser", "Messages", "Editor", "Photos", "Files"],
    call: "Call on Thursday at 5 pm. I'll send the link in the morning.",
    address: "Delivery address: 12 Garden Street, apt 34. The gate code is 34K.",
    thanks: "Thank you! Everything arrived on time.",
    quote: "Simplicity is the ultimate sophistication.",
    file: "Contract.pdf",
    budget: "Budget 2027.xlsx",
    folders: ["Work", "Home"],
  },
  ru: {
    apps: ["Браузер", "Сообщения", "Редактор", "Фото", "Файлы"],
    call: "Созвон в четверг в 17:00. Ссылку пришлю утром.",
    address: "Адрес доставки: ул. Садовая, 12, кв. 34. Код на воротах 34К.",
    thanks: "Спасибо! Всё пришло вовремя.",
    quote: "Простота это предельная сложность.",
    file: "Договор.pdf",
    budget: "Бюджет 2027.xlsx",
    folders: ["Работа", "Дом"],
  },
}[lang];

const [BROWSER, CHAT, CODE, PHOTOS, FILES] = [1, 2, 3, 4, 5];
const icon = (letter: string, shade: string) =>
  `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect x="2" y="2" width="60" height="60" rx="16" fill="${shade}"/><text x="32" y="43" font-family="Inter,Segoe UI,Arial" font-size="32" font-weight="700" fill="#fff" text-anchor="middle">${letter}</text></svg>`)}`;

export const PICTURES = { dunes, sea, spheres };
/** The record the demo looks for. */
export const ADDRESS = L.address;

export function seed(): MockDb {
  const r = rng(1);
  const now = Date.now();
  let id = 40;
  const clip = (kind: Kind, app: number, over: Partial<MockClip>): MockClip => ({ ...makeClip(id, kind, r, now - (41 - id--) * 420_000, app), ocr: "none", ocrText: null, favorite: false, ...over });
  const text = (kind: Kind, app: number, s: string, over: Partial<MockClip> = {}) => clip(kind, app, { text: s, preview: previewOf(s), ...metrics(s), formats: ["text"], ...over });
  const image = (url: string) => clip("image", PHOTOS, { thumbUrl: url, imageUrl: url, width: 1760, height: 1320 });
  const color = (hex: string, rgb: string, hsl: string) => text("color", CODE, hex, { meta: { color: { hex, rgb, hsl } } });
  const link = (host: string, path: string) => text("link", BROWSER, `https://${host}${path}`, { meta: { url: `https://${host}${path}`, host } });
  const file = (name: string) => clip("file", FILES, { text: `C:\\Documents\\${name}`, preview: name, files: [{ path: `C:\\Documents\\${name}`, exists: true, size: 184_000 }], fileCount: 1, meta: { ext: name.split(".")[1], dir: "C:\\Documents" } });
  const clips = [
    text("text", CHAT, L.call),
    image(spheres),
    color("#FF5C41", "rgb(255, 92, 65)", "hsl(9, 100%, 63%)"),
    link("github.com", "/prodbyEDDY/liqlip"),
    text("code", CODE, "export const clamp = (v, lo, hi) =>\n  Math.min(hi, Math.max(lo, v));"),
    image(dunes),
    file(L.file),
    text("contact", CHAT, "anna@example.com", { meta: { contact: "email" } }),
    image(sea),
    text("text", CHAT, L.address),
    color("#4B4BDB", "rgb(75, 75, 219)", "hsl(240, 67%, 58%)"),
    text("text", BROWSER, L.quote),
    link("svelte.dev", "/docs/svelte"),
    text("text", CHAT, L.thanks),
    file(L.budget),
    text("code", CODE, "git switch -c release"),
  ];
  return {
    clips,
    apps: L.apps.map((name, i) => ({ id: i + 1, exe: `c:\\apps\\${i}.exe`, name, iconUrl: icon(name[0], ["#3a3a3a", "#2b2b2b", "#4a4a4a", "#1f1f1f", "#555"][i]) })),
    folders: L.folders.map((name, i) => ({ id: i + 1, name, position: i + 1, createdAt: now })),
    snippets: [],
    nextId: 41,
  };
}
