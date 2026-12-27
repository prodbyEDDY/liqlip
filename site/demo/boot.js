// Runs before the app's code: the language comes from the page (?lang=), the theme is always light,
// and nothing here may take the focus from the page around the frame.
const lang = new URLSearchParams(location.search).get("lang") === "ru" ? "ru" : "en";
document.documentElement.lang = lang;
Object.defineProperty(navigator, "language", { get: () => (lang === "ru" ? "ru-RU" : "en-US") });
try {
  localStorage.removeItem("liqlip.locale");
  localStorage.removeItem("liqlip.theme");
} catch {
  // Blocked storage: the defaults are the same.
}
// The recording is on Windows only, whatever the visitor has.
if (location.pathname.endsWith("record.html")) Object.defineProperty(navigator, "userAgent", { get: () => "Windows NT 10.0" });
const media = window.matchMedia.bind(window);
window.matchMedia = (query) => media(query.includes("prefers-color-scheme") ? "not all" : query);
HTMLElement.prototype.focus = () => {};
