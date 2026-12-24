// What the site says about other apps, in one place. Every figure was read on the maker's own page on
// the day below; check them again before moving the date. Shown on the home page and in the articles.

export const CHECKED = "2026-12-24";

export const RELEASES = "https://github.com/prodbyEDDY/liqlip/releases/latest";
export const REPO = "https://github.com/prodbyEDDY/liqlip";

export const SOURCES = {
  wispr: "https://wisprflow.ai/pricing",
  wisprLimits: "https://docs.wisprflow.ai/articles/4760791189",
  wisprCloud: "https://wisprflow.ai/data-controls",
  spokenly: "https://spokenly.app/pricing",
  superwhisper: "https://superwhisper.com/docs/billing/plans.md",
  aqua: "https://aquavoice.com/windows",
};

/** The home page's table: columns, then rows of [label, …one cell per column]. The articles have the details. */
export const COMPARE = {
  en: {
    columns: ["", "Liqlip", "Wispr Flow", "Spokenly", "superwhisper", "Aqua Voice"],
    rows: [
      ["Full version", "$0", "$15 a month", "$12 a month, paid yearly", "$8.49 a month", "$10 a month, paid yearly"],
      ["Free", "Everything", "2,000 words a week", "Local models", "Local Whisper", "2,000 words in all"],
      ["Works offline", "Yes", "No", "Local models", "Local models", "No"],
      ["Clipboard and screenshots", "Yes", "No", "No", "No", "No"],
    ],
  },
  ru: {
    columns: ["", "Liqlip", "Wispr Flow", "Spokenly", "superwhisper", "Aqua Voice"],
    rows: [
      ["Полная версия", "0 $", "15 $ в месяц", "12 $ в месяц при оплате за год", "8,49 $ в месяц", "10 $ в месяц при оплате за год"],
      ["Бесплатно", "Всё", "2 000 слов в неделю", "Локальные модели", "Локальный Whisper", "2 000 слов всего"],
      ["Без интернета", "Да", "Нет", "Локальные модели", "Локальные модели", "Нет"],
      ["Буфер и скриншоты", "Да", "Нет", "Нет", "Нет", "Нет"],
    ],
  },
};
