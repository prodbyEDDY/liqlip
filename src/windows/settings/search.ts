// Search over the settings (Ctrl+F). Pure: the window passes its `t`, so results are in the
// interface language. A place is named by the i18n key of its row (or group) title — the window
// finds the row by that title, so nothing has to be annotated in the sections. `words` are never
// shown: they are what a person may call the thing (both languages, any layout of thought).
import type { TranslationKey } from "$lib/i18n/en";
import type { SectionKey, Target } from "./sections";

export interface Place extends Target {
  label: TranslationKey;
  /** Title of its group, for a label that is only half a sentence without it. */
  group?: TranslationKey;
  words?: string;
}

const inSection = (section: SectionKey, places: Omit<Place, "section">[]): Place[] => places.map((p) => ({ section, ...p }));
const folded = (fold: string, places: Omit<Place, "section">[]): Omit<Place, "section">[] => places.map((p) => ({ fold, ...p }));

export const PLACES: readonly Place[] = [
  ...inSection("general", [
    { label: "settings.general.autostart", words: "автозагрузка автозапуск старт startup boot login" },
    { label: "settings.general.language", words: "русский английский перевод russian english locale" },
    { label: "settings.general.theme", words: "тёмная темная светлая ночь dark light цвет оформление appearance" },
    { label: "settings.import.backup", words: "экспорт импорт сохранить перенос бэкап восстановить export import restore liqlip" },
    { label: "settings.import.lt", near: "settings.general.data", words: "импорт перенос liquid tools import" },
    { label: "settings.about.dataDir", words: "база данных путь диск appdata path files" },
  ]),
  ...inSection("clipboard", [
    { label: "settings.hotkeys.summon", words: "горячая клавиша сочетание хоткей alt v shortcut hotkey" },
    { label: "settings.picker.position", words: "место центр слева справа сверху снизу край шелф shelf edge side" },
    { label: "settings.picker.hoverOpen", near: "settings.picker.position", words: "мышь наведение hover peek" },
    { label: "settings.picker.centerRow", near: "settings.picker.position", words: "компактно ряд compact" },
    { label: "settings.picker.monitor", near: "settings.picker.position", words: "экран второй screen monitor" },
    { label: "settings.picker.hints", words: "подсказка строка hint bar" },
    { label: "settings.picker.clickAction", words: "клик мышь нажатие mouse click" },
    { label: "settings.picker.alwaysPlain", words: "форматирование стиль чистый html rtf formatting" },
    { label: "settings.picker.favoritesFirst", words: "закрепить сверху порядок сортировка pin order sort" },
    { label: "settings.picker.folders", words: "папка вкладка группа порядок folder tab order" },
    ...folded("clipboard", [
      { label: "settings.picker.closeOnCopy", words: "скрывать hide" },
      { label: "settings.picker.bumpOnPaste", words: "порядок сортировка order sort top" },
      { label: "settings.picker.rememberSearch", words: "запрос фильтр filter query" },
      { label: "settings.hotkeys.stackNext", words: "очередь стек stack queue" },
      { label: "settings.picker.mergeSeparator", words: "объединить склеить merge join" },
      { label: "settings.picker.newlineAfterPaste", words: "очередь стек столбец stack enter" },
      { label: "settings.picker.pasteKeys", words: "терминал не вставляется shift insert terminal" },
    ]),
  ]),
  ...inSection("history", [
    { label: "settings.storage.retention", words: "срок сколько дней автоудаление days keep" },
    { label: "settings.storage.maxEntries", words: "лимит количество limit count" },
    { label: "settings.storage.maxSize", words: "лимит диск память гб занято limit disk gb space" },
    { label: "settings.storage.types", words: "типы картинки ссылки код файлы images links code files" },
    { label: "settings.privacy.respectMarkers", words: "пароль keepass bitwarden 1password приватность privacy password" },
    { label: "settings.privacy.secretPatterns", words: "карта секрет пароль api token приватность privacy secret card" },
    { label: "settings.privacy.ignored", words: "исключения игнорировать банк приватность privacy ignore exclude" },
    { label: "settings.privacy.pause", words: "остановить не записывать приватность privacy stop" },
    { label: "settings.privacy.recent", group: "settings.storage.clear", words: "стереть последнее erase last" },
    { label: "settings.storage.clearHistory", group: "settings.storage.clear", words: "стереть удалить erase delete" },
    { label: "settings.storage.clearAll", group: "settings.storage.clear", words: "стереть сброс erase reset" },
  ]),
  { section: "snippets", label: "settings.section.snippets", words: "шаблон заготовка подпись автотекст template signature" },
  ...inSection("screenshot", [
    { label: "settings.shot.hotkey.shotRegion", words: "скрин принтскрин ножницы printscreen prtsc snipping" },
    { label: "settings.shot.hotkey.shotScreen", words: "скрин принтскрин монитор printscreen monitor" },
    { label: "settings.shot.hotkey.shotWindow", words: "скрин window" },
    { label: "settings.shot.hotkey.shotRepeat", words: "скрин снова again" },
    { label: "settings.shot.hotkey.shotText", words: "ocr распознать скан recognize" },
    { label: "settings.shot.quick", words: "редактор стрелки быстро annotate instant fast" },
    { label: "settings.shot.copy", words: "ctrl v clipboard" },
    { label: "settings.shot.save", words: "диск файл disk png" },
    { label: "settings.shot.folder", words: "путь каталог куда сохраняются path directory" },
    { label: "settings.shot.afterCapture", words: "миниатюра превью редактор thumbnail preview editor" },
    { label: "settings.shot.corner", near: "settings.shot.afterCapture", words: "миниатюра превью preview" },
    { label: "settings.shot.timeout", near: "settings.shot.afterCapture", words: "миниатюра превью таймер preview timer" },
    { label: "settings.ocr.enabled", words: "ocr распознавание картинка поиск recognition search" },
    { label: "settings.ocr.language", words: "ocr распознавание recognition" },
    ...folded("screenshot", [
      { label: "settings.shot.magnifier", words: "увеличение пипетка zoom pixel colour color" },
      { label: "settings.shot.dimensions", group: "capture.v12.settings.selecting", words: "пиксели ширина высота width height pixels" },
      { label: "settings.shot.sound", words: "щелчок click" },
      { label: "settings.shot.fileName", words: "название шаблон дата template date" },
      { label: "settings.shot.format", group: "settings.shot.file", words: "png jpg jpeg" },
      { label: "settings.shot.quality", near: "settings.shot.format", words: "jpg jpeg сжатие compression" },
      { label: "settings.shot.editor.reset", words: "редактор стрелка editor arrow" },
      { label: "settings.ocr.reindex", words: "ocr распознавание recognition" },
    ]),
  ]),
  ...inSection("dictation", [
    { label: "settings.dict.enabled", tab: "main", words: "голос речь голосовой ввод voice speech" },
    { label: "settings.dict.engine", tab: "main", words: "распознавание голос речь whisper parakeet gigaam speech" },
    { label: "settings.dict.triggers", tab: "main", words: "горячая клавиша хоткей мышь правый alt ctrl hotkey mouse" },
    { label: "settings.hotkeys.dictationLast", tab: "main", words: "повторить вернуть отмена esc последняя repeat undo restore" },
    { label: "settings.dict.mic", tab: "main", words: "гарнитура наушники звук headset input" },
    { label: "settings.dict.live", tab: "main", words: "живой текст на лету поток streaming live" },
    { label: "settings.dict.overlay", tab: "main", words: "оверлей плашка overlay bar" },
    { label: "settings.dict.muteAudio", tab: "main", words: "музыка тишина громкость music volume" },
    { label: "settings.dict.sounds", tab: "main", words: "сигнал beep" },
    { label: "settings.dict.history", tab: "main" },
    ...folded("dictation", [
      { label: "settings.dict.insert", tab: "main", words: "вставка печать paste typing" },
      { label: "settings.dict.trailingSpace", tab: "main" },
      { label: "settings.dict.restoreClipboard", tab: "main" },
      { label: "settings.dict.language", tab: "main", words: "русский английский russian english" },
      { label: "settings.dict.silenceStopSec", tab: "main", words: "пауза автостоп silence pause" },
      { label: "settings.dict.maxMinutes", tab: "main", words: "лимит длительность limit length" },
      { label: "settings.dict.device", tab: "main", words: "видеокарта процессор gpu cpu cuda" },
      { label: "settings.dict.threads", tab: "main", words: "процессор ядра cpu cores" },
      { label: "settings.dict.preload", tab: "main", words: "память ram memory" },
      { label: "settings.dict.unloadAfterMin", tab: "main", words: "выгрузить ram memory unload" },
      { label: "settings.dict.memory", tab: "main", words: "выгрузить загрузить ram unload load" },
    ]),
    { label: "settings.dict.models.more", tab: "models", words: "скачать модель whisper parakeet gigaam tinyasr download model" },
    { label: "settings.dict.punctuation", tab: "text", words: "запятые точки commas" },
    { label: "settings.dict.capitalization", tab: "text", words: "большие буквы регистр case" },
    { label: "settings.dict.removeFillers", tab: "text", words: "слова паразиты ээ мм um uh" },
    { label: "settings.dict.voiceCommands", tab: "text", words: "новая строка абзац энтер отправить new line paragraph enter send" },
    { label: "settings.dict.replacements", tab: "text", words: "автозамена словарь импорт файл образец autocorrect import file sample" },
    { label: "settings.dict.vocabulary", tab: "text", words: "словарь фамилии импорт файл образец dictionary import file sample" },
    { label: "settings.dict.claude.key", tab: "claude", words: "api ключ anthropic ии нейросеть ai" },
    { label: "settings.dict.claude.enabled", tab: "claude", words: "anthropic ии нейросеть улучшить ai polish" },
    { label: "settings.dict.claude.preset", tab: "claude", near: "settings.dict.claude.key", words: "стиль перевод письмо style translate" },
    { label: "settings.dict.claude.apps", tab: "claude", near: "settings.dict.claude.key", words: "приложение программа telegram slack vs code outlook program per app" },
  ]),
  ...inSection("hotkeys", [
    { label: "settings.hotkeys.pastePlain", words: "хоткей сочетание вставка чистый текст стиль hotkey shortcut plain clean" },
    { label: "settings.hotkeys.pauseToggle", words: "хоткей сочетание приватность hotkey shortcut" },
    { label: "settings.hotkeys.ignoreNext", words: "хоткей сочетание приватность hotkey shortcut" },
    { label: "settings.hotkeys.sheets", words: "шпаргалка справка cheat sheet help" },
  ]),
  ...inSection("about", [
    { label: "settings.update", words: "обновить версия новая update version github" },
    { label: "settings.about.logDir", words: "журнал ошибка log error debug" },
    { label: "settings.about.licenses", words: "gpl открытый код версия version open source" },
  ]),
];

/** `"Тёмную"` → `"темную"`: ё and case never matter. */
const fold = (s: string) => s.toLocaleLowerCase().replaceAll("ё", "е");

/** Every word of the query starts a word of the place (its title, hidden words, explanation or
 *  section). Titles come before hidden words, those before explanations; ties keep page order. */
export function searchPlaces(query: string, t: (key: TranslationKey) => string, desc: (key: TranslationKey) => string, max = 12): Place[] {
  const words = fold(query).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  if (words.length === 0) return [];
  const starts = (hay: string, w: string) => hay.split(/[^\p{L}\p{N}]+/u).some((h) => h.startsWith(w));
  const scored: { place: Place; score: number; i: number }[] = [];
  PLACES.forEach((place, i) => {
    const fields: [string, number][] = [
      [fold(`${t(place.label)} ${place.group ? t(place.group) : ""}`), 0],
      [fold(place.words ?? ""), 1],
      [fold(t(`settings.section.${place.section}`)), 2],
      [fold(desc(place.label)), 3],
    ];
    let score = 0;
    for (const w of words) {
      const hit = fields.find(([hay]) => starts(hay, w));
      if (!hit) return;
      score += hit[1];
    }
    scored.push({ place, score, i });
  });
  return scored
    .sort((a, b) => a.score - b.score || a.i - b.i)
    .slice(0, max)
    .map((s) => s.place);
}
