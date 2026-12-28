// Search over the settings (Ctrl+F). Pure: the window passes its `t`, so results are in the
// interface language. A place is named by the i18n key of its row (or group) title — the window
// finds the row by that title, so nothing has to be annotated in the sections. `words` are never
// shown: they are what a person may call the thing (both languages, any layout of thought).
import type { TranslationKey } from "$lib/i18n/en";
import { isMac } from "$lib/platform";
import { swapLayout } from "../picker/layoutSwap";
import { parentOf, sectionTitleKey, type SectionKey, type Target } from "./sections";

export interface Place extends Target {
  label: TranslationKey;
  /** Title of its group, for a label that is only half a sentence without it. */
  group?: TranslationKey;
  words?: string;
}

const inSection = (section: SectionKey, places: Omit<Place, "section">[]): Place[] => places.map((p) => ({ section, ...p }));

export const PLACES: readonly Place[] = [
  ...inSection("home", [{ label: "settings.section.home", words: "главная карточки home cards overview" }]),
  ...inSection("general", [
    { label: "settings.section.general", words: "основные главное main" },
    { label: "settings.general.autostart", words: "автозагрузка автозапуск старт startup boot login трей tray" },
    { label: "settings.general.theme", words: "тёмная темная светлая ночь dark light цвет оформление appearance" },
    { label: "settings.general.language", words: "русский английский перевод russian english locale" },
    { label: "settings.import.backup", words: "экспорт импорт сохранить перенос бэкап пк восстановить export import restore liqlip новый компьютер переезд new computer pc move" },
    { label: "settings.import.lt", near: "settings.general.data", words: "импорт перенос liquid tools import" },
    { label: "settings.about.dataDir", words: "база данных путь диск appdata path files где хранится" },
  ]),
  ...inSection("hotkeys", [
    { label: "settings.section.hotkeys", words: "горячие сочетания хоткеи shortcuts hotkeys" },
    { label: "settings.hotkeys.summon", words: "liqlip горячая клавиша сочетание хоткей alt v shortcut hotkey" },
    { label: "settings.hotkeys.pastePlain", words: "хоткей сочетание вставка чистый текст стиль hotkey shortcut plain clean" },
    { label: "settings.hotkeys.stackNext", words: "очередь стек stack queue" },
    { label: "settings.hotkeys.pauseToggle", words: "хоткей сочетание приватность hotkey shortcut" },
    { label: "settings.hotkeys.ignoreNext", words: "хоткей сочетание приватность hotkey shortcut" },
    { label: "settings.shot.hotkey.shotRegion", words: "скриншот клавиша горячая сочетание screenshot shortcut hotkey скрин принтскрин ножницы printscreen prtsc snipping" },
    { label: "settings.shot.hotkey.shotScreen", words: "скрин принтскрин монитор printscreen monitor" },
    { label: "settings.shot.hotkey.shotWindow", words: "скрин window" },
    { label: "settings.shot.hotkey.shotRepeat", words: "скрин снова again" },
    { label: "settings.shot.hotkey.shotText", words: "ocr распознать скан recognize" },
    ...(isMac ? [] : [{ label: "settings.shot.hotkey.shotRecord" as const, words: "запись экрана видео скринкаст снять ролик screen recording video capture record mp4" }]),
    { label: "settings.dict.trigger.record", near: "settings.section.dictation", group: "settings.section.dictation", words: "горячая клавиша хоткей мышь правый alt ctrl hotkey mouse диктовка запуск кнопка мыши mouse button dictation" },
    { label: "settings.hotkeys.dictationLast", words: "повторить вернуть отмена esc последняя диктовка repeat undo restore dictation" },
    { label: "settings.hotkeys.sheets", words: "шпаргалка справка cheat sheet help горячие клавиши список" },
  ]),
  ...inSection("window", [
    { label: "settings.section.window", words: "шелф буфер clipboard shelf" },
    { label: "settings.picker.position", words: "открывается где открывается open opens место центр слева справа сверху снизу край шелф shelf edge side окно сбоку" },
    { label: "settings.picker.monitor", near: "settings.picker.position", words: "открывается где открывается open opens экран второй screen monitor" },
    { label: "settings.picker.hoverOpen", near: "settings.picker.position", words: "открывается где открывается open opens мышь наведение hover peek" },
    { label: "settings.picker.centerRow", near: "settings.picker.position", words: "открывается где открывается open opens компактно ряд compact" },
    { label: "settings.picker.hints", words: "подсказка строка hint bar" },
    { label: "settings.picker.closeOnCopy", words: "скрывать hide" },
    { label: "settings.picker.rememberSearch", words: "запрос фильтр filter query" },
    { label: "settings.picker.favoritesFirst", words: "закрепить сверху порядок сортировка pin order sort" },
    { label: "settings.picker.bumpOnPaste", words: "порядок сортировка order sort top" },
    { label: "settings.picker.clickAction", words: "клик мышь нажатие mouse click" },
    { label: "settings.picker.alwaysPlain", words: "форматирование стиль чистый html rtf formatting plain обычный" },
    { label: "settings.picker.pasteKeys", words: "терминал не вставляется shift insert terminal" },
    { label: "settings.picker.mergeSeparator", words: "объединить склеить merge join" },
    { label: "settings.picker.newlineAfterPaste", words: "очередь стек столбец stack enter" },
  ]),
  ...inSection("history", [
    { label: "settings.section.history", words: "буфер clipboard" },
    { label: "settings.privacy.pause", words: "остановить стоп час минут hour пауза остановить не записывать приватность pause privacy stop" },
    { label: "settings.storage.retention", words: "срок сколько дней автоудаление days keep год месяц неделя хранение year month week storage" },
    { label: "settings.storage.maxEntries", words: "лимит количество limit count" },
    { label: "settings.storage.maxSize", words: "лимит диск память гб занято limit disk gb space освободить место free up" },
    { label: "settings.storage.types", words: "типы картинки ссылки код файлы images links code files" },
    { label: "settings.ocr.enabled", words: "ocr распознавание картинка поиск recognition search" },
    { label: "settings.ocr.language", words: "ocr распознавание recognition" },
    { label: "settings.ocr.reindex", words: "ocr распознавание recognition" },
    { label: "settings.privacy.recent", group: "settings.storage.clear", words: "стереть последнее erase last 15 минут последние удалить delete minutes" },
    { label: "settings.storage.clearHistory", group: "settings.storage.clear", words: "стереть удалить erase delete очистить clear" },
    { label: "settings.storage.clearAll", group: "settings.storage.clear", words: "удалить всё стереть сброс erase reset удалить очистить delete clear" },
  ]),
  ...inSection("privacy", [
    { label: "settings.section.privacy", words: "интернет сеть онлайн internet network online безопасность конфиденциальность security" },
    { label: "settings.privacy.respectMarkers", words: "пароль keepass bitwarden 1password приватность privacy password" },
    { label: "settings.privacy.secretPatterns", words: "карта секрет пароль api token приватность privacy secret card" },
    ...(isMac ? [{ label: "settings.access.title" as const, words: "разрешение доступ универсальный запись экрана микрофон permission accessibility screen recording microphone allow" }] : []),
    { label: "settings.privacy.ignored", words: "исключить программа исключения игнорировать банк приватность privacy ignore exclude исключение приложение" },
    { label: "settings.privacy.count", words: "счётчик установка статистика телеметрия аналитика telemetry analytics statistics install counter" },
  ]),
  ...inSection("folders", [
    { label: "settings.section.folders", words: "вкладка группа новая создать порядок new create folder tab order" },
  ]),
  ...inSection("snippets", [
    { label: "settings.section.snippets", words: "шаблон заготовка подпись автотекст новый создать template signature new create" },
  ]),
  ...inSection("screenshot", [
    { label: "settings.section.screenshot", words: "скрин снимок экрана capture" },
    { label: "settings.shot.quick", words: "редактор стрелки быстро annotate instant fast" },
    { label: "settings.shot.magnifier", words: "увеличение пипетка zoom pixel colour color" },
    { label: "settings.shot.dimensions", group: "capture.v12.settings.selecting", words: "пиксели ширина высота width height pixels" },
    { label: "settings.shot.sound", words: "щелчок click затвор shutter снимка" },
    { label: "settings.shot.copy", words: "ctrl v clipboard" },
    { label: "settings.shot.afterCapture", words: "миниатюра превью редактор thumbnail preview editor после снимка окно after" },
    { label: "settings.shot.corner", near: "settings.shot.afterCapture", words: "миниатюра превью preview" },
    { label: "settings.shot.timeout", near: "settings.shot.afterCapture", words: "миниатюра превью таймер preview timer" },
    { label: "settings.shot.save", words: "диск файл disk png" },
    { label: "settings.shot.folder", words: "путь каталог куда сохраняются path directory где сохраняются снимки where saved" },
    { label: "settings.shot.fileName", words: "название шаблон дата template date" },
    { label: "settings.shot.format", group: "settings.shot.file", words: "png jpg jpeg" },
    { label: "settings.shot.quality", near: "settings.shot.format", words: "jpg jpeg сжатие compression" },
    { label: "settings.shot.editor.reset", words: "редактор стрелка editor arrow" },
  ]),
  ...inSection("dictation", [
    { label: "settings.section.dictation", words: "голос речь голосовой ввод voice speech" },
    { label: "settings.dict.mic", words: "гарнитура наушники звук headset input" },
    { label: "settings.dict.language", words: "русский английский russian english" },
    { label: "settings.dict.live", words: "живой текст на лету поток streaming live" },
    { label: "settings.dict.overlay", words: "оверлей плашка overlay bar" },
    { label: "settings.dict.muteAudio", words: "выключать приглушить музыка тишина громкость music volume" },
    { label: "settings.dict.sounds", words: "сигнал beep" },
    { label: "settings.dict.silenceStopSec", words: "пауза автостоп silence pause" },
    { label: "settings.dict.maxMinutes", words: "лимит длительность limit length" },
    { label: "settings.dict.insert", words: "вставка печать paste typing" },
    { label: "settings.dict.restoreClipboard" },
    { label: "settings.dict.trailingSpace" },
    { label: "settings.dict.history" },
  ]),
  ...inSection("models", [
    { label: "settings.section.models", words: "скачать модель whisper parakeet gigaam tinyasr распознавание речь download speech" },
    { label: "settings.dict.memory", fold: "performance", words: "выгрузить загрузить ram unload load" },
    { label: "settings.dict.unloadAfterMin", fold: "performance", words: "выгрузить ram memory unload" },
    { label: "settings.dict.preload", fold: "performance", words: "память ram memory" },
    { label: "settings.dict.device", fold: "performance", words: "видеокарта процессор gpu cpu cuda" },
    { label: "settings.dict.threads", fold: "performance", words: "процессор ядра cpu cores" },
  ]),
  ...inSection("rules", [
    { label: "settings.section.rules", words: "правила текст исправление rules text" },
    { label: "settings.dict.punctuation", words: "запятые точки commas" },
    { label: "settings.dict.capitalization", words: "большие буквы регистр case" },
    { label: "settings.dict.removeFillers", words: "слова паразиты ээ мм um uh" },
    { label: "settings.dict.voiceCommands", words: "новая строка абзац энтер отправить new line paragraph enter send" },
    { label: "settings.dict.replacements", words: "заменить слово replace word автозамена словарь импорт файл образец autocorrect import file sample" },
    { label: "settings.dict.vocabulary", words: "словарь фамилии импорт файл образец dictionary import file sample" },
  ]),
  ...inSection("claude", [
    { label: "settings.section.claude", words: "claude anthropic openai chatgpt gpt gemini google deepseek openrouter ии ai" },
    { label: "settings.dict.claude.provider", words: "claude anthropic openai chatgpt gpt gemini google deepseek openrouter провайдер сервис ии нейросеть provider ai" },
    { label: "settings.dict.claude.key", words: "api ключ claude anthropic openai chatgpt gpt gemini google deepseek openrouter ии нейросеть ai" },
    { label: "settings.dict.claude.enabled", words: "claude ии нейросеть улучшить ai polish" },
    { label: "settings.dict.claude.preset", near: "settings.dict.claude.key", words: "стиль перевод письмо style translate" },
    { label: "settings.dict.claude.apps", near: "settings.dict.claude.key", words: "приложение программа telegram slack vs code outlook program per app" },
    { label: "settings.dict.editResult", near: "settings.dict.claude.key", words: "заменить показать плашка выделенный скопировать replace show copy selection" },
    { label: "settings.dict.edit", near: "settings.dict.claude.key", words: "выделенный текст изменить переписать перевести голосом команда selected selection rewrite translate voice" },
  ]),
  ...inSection("transcribe", [
    { label: "settings.section.transcribe", words: "транскрибация транскрипция расшифровать аудио видео файл запись звук субтитры srt голосовое подкаст лекция mp3 mp4 речь в текст transcription audio video subtitles voice message speech to text" },
  ]),
  ...inSection("mcp", [
    { label: "settings.section.mcp", words: "агент агенты claude code codex cursor gemini cli нейросеть ии коннектор сервер подключить ai agent agents connector server model context protocol connect" },
    { label: "settings.mcp.enabled", words: "mcp агент claude code codex запретить разрешить ai agent allow deny" },
    { label: "settings.mcp.other", near: "settings.mcp.enabled", words: "mcp cursor gemini claude desktop windsurf json конфиг config" },
  ]),
  ...inSection("about", [
    { label: "settings.section.about", words: "версия version" },
    { label: "settings.update", words: "обновления обновить версия новая update version github обновление проверить check" },
    { label: "settings.update.auto", words: "автообновление автоматически проверка напоминание уведомление окошко отключить каждый день auto update automatic reminder daily turn off" },
    { label: "settings.about.logDir", words: "журнал ошибка log error debug" },
    { label: "settings.about.licenses", words: "gpl открытый код версия version open source" },
  ]),
];

/** `"Тёмную"` → `"темную"`: ё and case never matter. */
const fold = (s: string) => s.toLocaleLowerCase().replaceAll("ё", "е");
const split = (s: string) => fold(s).split(/[^\p{L}\p{N}]+/u).filter(Boolean);

/** Words that say nothing about the place: "где сохраняются снимки", "how to delete". */
const EMPTY = new Set("где как в во на и для из с со что мне пожалуйста please i the a to in of for where how my is are".split(" "));

/** What a person wants to do with a setting: true of all of them, so it finds none ("поменять
 *  клавишу", "turn off sounds"). Left out when the query has another word. By the beginning. */
const ACTIONS = /^(поменя|сменить|смени|измени|включи|включа|выключи|выключа|отключи|отключа|настро|убра|сделать|хочу|нужно|change|turn$|off$|on$|disable|enable|set$|setup|want)/;

/** 0 — `w` begins the word, 1 — another form of it ("обновление" ~ "обновления", "папку" ~
 *  "папка"): the same beginning, only the ending differs. `null` — a different word. */
function sameWord(h: string, w: string): 0 | 1 | null {
  if (h.startsWith(w)) return 0;
  if (w.length < 4) return null;
  let n = 0;
  while (n < w.length && h[n] === w[n]) n++;
  // Four letters are too few to be loose with: only the last one may differ ("тему" ~ "тема").
  if (w.length === 4) return n >= 3 && h.length <= 4 ? 1 : null;
  return n >= Math.max(4, w.length - 2) && h.length - n <= 3 ? 1 : null;
}

/** Every word of the query is a word of the place (its title, hidden words, page or explanation).
 *  Titles come before hidden words, those before pages and explanations; on a tie a page stands
 *  above its rows. Nothing found → without the verbs, then the same keys in the other keyboard
 *  layout, then the places that know at least half of the words. */
export function searchPlaces(query: string, t: (key: TranslationKey) => string, desc: (key: TranslationKey) => string, max = 12): Place[] {
  const all = split(query);
  if (all.length === 0) return [];
  const said = all.filter((w) => !EMPTY.has(w));
  const words = said.filter((w) => !ACTIONS.test(w));
  // The whole phrase first: "выключать" may be a word of a title.
  for (const ws of [said, words]) {
    const found = find(ws.length > 0 ? ws : all, t, desc, max);
    if (found.length > 0) return found;
  }
  const other = swapLayout(query);
  const swapped = other ? find(split(other), t, desc, max) : [];
  // A phrase with a word nobody foresaw: the places that know most of the others.
  return swapped.length > 0 || words.length < 2 ? swapped : find(words, t, desc, 5, Math.ceil(words.length / 2));
}

function find(words: string[], t: (key: TranslationKey) => string, desc: (key: TranslationKey) => string, max: number, enough = words.length): Place[] {
  if (words.length === 0) return [];
  const scored: { place: Place; score: number; i: number }[] = [];
  PLACES.forEach((place, i) => {
    const parent = parentOf(place.section);
    const fields = [
      t(place.label),
      `${place.group ? t(place.group) : ""} ${place.words ?? ""}`,
      `${t(sectionTitleKey(place.section))} ${parent ? t(sectionTitleKey(parent)) : ""}`,
      desc(place.label),
    ].map(split);
    let score = 0;
    let known = 0;
    for (const w of words) {
      let best = Infinity;
      fields.forEach((hay, f) => {
        for (const h of hay) {
          const same = sameWord(h, w);
          if (same !== null) best = Math.min(best, f * 2 + same);
        }
      });
      if (best === Infinity) continue;
      known++;
      score += best;
    }
    if (known < enough) return;
    score += (words.length - known) * 100;
    scored.push({ place, score, i });
  });
  return scored
    .sort((a, b) => a.score - b.score || Number(isPage(b.place)) - Number(isPage(a.place)) || a.i - b.i)
    .slice(0, max)
    .map((s) => s.place);
}

const isPage = (p: Place) => p.label === sectionTitleKey(p.section);
