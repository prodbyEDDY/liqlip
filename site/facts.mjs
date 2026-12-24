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

/** The home page's table: columns, then rows of [label, …one cell per column]. */
export const COMPARE = {
  en: {
    columns: ["", "Liqlip", "Wispr Flow", "Spokenly", "superwhisper", "Aqua Voice"],
    rows: [
      ["Price", "Free", "$15 a month, or $12 paid yearly", "Free with local models. Pro is $12 a month, paid yearly", "Free with local Whisper. Pro is $8.49 a month or $249.99 once", "$10 a month, paid yearly"],
      ["Limit of the free plan", "None", "A weekly allowance: 2,000 words, blocked at 5,000", "None on local models", "No live text, no Parakeet, no own API keys", "2,000 words in total"],
      ["Where speech is recognized", "On your PC", "In the cloud, always", "On your PC, or in the cloud", "On your PC, or in the cloud", "In the cloud"],
      ["Works offline", "Yes", "No", "Yes, with local models", "Yes, with local models", "No"],
      ["Open source", "Yes, GPL-3.0", "No", "Not stated", "Not stated", "Not stated"],
      ["Clipboard history and screenshots", "Built in", "No", "No", "No", "No"],
      ["Systems", "Windows 10 and 11", "Windows, Mac, Linux, iOS, Android", "Windows, Mac, Linux, iOS, Android", "Windows, Mac, phones", "Windows, Mac, iPhone, Android"],
    ],
  },
  ru: {
    columns: ["", "Liqlip", "Wispr Flow", "Spokenly", "superwhisper", "Aqua Voice"],
    rows: [
      ["Цена", "Бесплатно", "15 $ в месяц или 12 $ при оплате за год", "Бесплатно с локальными моделями. Pro 12 $ в месяц при оплате за год", "Бесплатно с локальным Whisper. Pro 8,49 $ в месяц или 249,99 $ один раз", "10 $ в месяц при оплате за год"],
      ["Лимит бесплатной версии", "Нет", "Недельная норма: 2 000 слов, на 5 000 диктовка блокируется", "Нет для локальных моделей", "Без живого текста, Parakeet и своих ключей API", "2 000 слов всего"],
      ["Где распознаётся речь", "На вашем ПК", "Всегда в облаке", "На вашем ПК или в облаке", "На вашем ПК или в облаке", "В облаке"],
      ["Работает без интернета", "Да", "Нет", "Да, с локальными моделями", "Да, с локальными моделями", "Нет"],
      ["Открытый код", "Да, GPL-3.0", "Нет", "Не указано", "Не указано", "Не указано"],
      ["История буфера и скриншоты", "Встроены", "Нет", "Нет", "Нет", "Нет"],
      ["Системы", "Windows 10 и 11", "Windows, Mac, Linux, iOS, Android", "Windows, Mac, Linux, iOS, Android", "Windows, Mac, телефоны", "Windows, Mac, iPhone, Android"],
    ],
  },
};
