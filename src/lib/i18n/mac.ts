// What a Mac says differently: Windows' own names (Explorer, the tray, "administrator window") and
// the few texts where a key means the real one. Everything else is the common dictionary with its
// shortcuts printed the Mac way (`macText`). Loaded on a Mac only.
import { macText } from "$lib/platform";
import type { TranslationKey } from "./en";

type Texts = Partial<Record<TranslationKey, string>>;

const en: Texts = {
  "picker.empty.file.desc": "Copy files in Finder — they appear here.",
  "picker.hint.elevated": "no permission to paste",
  "picker.outcome.copied_elevated": "Copied — press ⌘V. To paste for you, Liqlip needs Accessibility",
  "picker.outcome.elevated": "Allow Liqlip in System Settings → Privacy & Security → Accessibility",
  "picker.menu.reveal": "Show in Finder",
  "settings.error.autostart": "macOS didn't let Liqlip change this. Try again in a moment.",
  "settings.general.autostart": "Open at login",
  "settings.general.autostart.desc": "Liqlip waits in the menu bar, and {hotkey} works right away.",
  "settings.general.autostart.descNoHotkey": "Liqlip waits in the menu bar.",
  "settings.general.language.system": "Same as macOS",
  "settings.general.theme.system": "Same as macOS",
  "settings.apps.dialog.empty": "No apps with windows are running. Open the app first, or pick it with “Choose a file…”.",
  "settings.hotkey.needsModifier": "Add ⌃, ⌥ or ⌘ — on its own this key would stop working for typing.",
  "settings.keys.a.reveal": "Show in Finder",
  "settings.ocr.reindex.desc": "After you add a language to macOS.",
  "settings.ocr.reindex.needsLanguage": "macOS has no recognition language yet.",
  "settings.ocr.status.ready": "Comes with macOS: {list}.",
  "settings.ocr.status.none": "macOS has no recognition language.",
  "onboarding.done.toastNoHotkey": "Liqlip is ready — open it from the menu bar",
  "settings.update.error.none": "Updates for macOS are on the releases page on GitHub.",
  "hud.elevated": "Allow Accessibility for Liqlip, or press {keys}",
  "hud.shotFailed": "No screenshot — check Screen Recording for Liqlip in System Settings",
  "hud.textUnavailable": "macOS can't recognize text in this language",
  "capture.action.textOff": "macOS can't recognize text in this language",
  "shots.textNoLang": "macOS can't recognize text in this language",
  "settings.shot.fileName.error.reserved": "Other systems don't allow these characters in file names: < > : \" / \\ | ? *",
  "settings.shot.error.hotkeyTaken": "macOS or another app holds this shortcut. Choose another.",
  "settings.dict.trigger.issue.typing": "“{key}” is used for typing. Add ⌃, ⌥ or ⌘ to it, or choose another key.",
  "settings.dict.key.LCtrl": "Left ⌃",
  "settings.dict.key.RCtrl": "Right ⌃",
  "settings.dict.key.LAlt": "Left ⌥",
  "settings.dict.key.RAlt": "Right ⌥",
  "settings.dict.key.LShift": "Left ⇧",
  "settings.dict.key.RShift": "Right ⇧",
  "settings.dict.key.LWin": "Left ⌘",
  "settings.dict.key.RWin": "Right ⌘",
  "settings.dict.mic.default": "As in macOS",
  "settings.dict.mic.defaultNamed": "As in macOS: {name}",
  "settings.dict.mic.none": "macOS does not see any microphone. Connect one and try again.",
  "settings.dict.error.mic_denied": "macOS does not let Liqlip use the microphone. Allow it in System Settings → Privacy & Security → Microphone.",
  "settings.dict.error.elevated": "Liqlip may not type into other apps. Allow it in System Settings → Privacy & Security → Accessibility.",
  "settings.dict.claude.key.desc": "Stored in the Keychain of this Mac.",
  "settings.dict.claude.key.saved": "Saved in the Keychain of this Mac.",
  "onboarding.clipboard.how2.tray": "Right-click the Liqlip icon in the menu bar and choose “Clipboard history”.",
  "dictation.error.micDenied": "Allow the microphone for Liqlip in System Settings",
  "dictation.error.elevated": "Allow Accessibility for Liqlip — press ⌘V to paste",
};

const ru: Texts = {
  "picker.empty.file.desc": "Скопируйте файлы в Finder — они появятся здесь.",
  "picker.hint.elevated": "нет разрешения на вставку",
  "picker.outcome.copied_elevated": "Скопировано — нажмите ⌘V. Чтобы вставлять самому, Liqlip нужен «Универсальный доступ»",
  "picker.outcome.elevated": "Включите Liqlip: Системные настройки → Конфиденциальность и безопасность → Универсальный доступ",
  "picker.menu.reveal": "Показать в Finder",
  "settings.error.autostart": "macOS не дала это изменить. Попробуйте ещё раз чуть позже.",
  "settings.general.autostart": "Открывать при входе",
  "settings.general.autostart.desc": "Liqlip ждёт в строке меню, и {hotkey} сразу работает.",
  "settings.general.autostart.descNoHotkey": "Liqlip ждёт в строке меню.",
  "settings.general.language.system": "Как в macOS",
  "settings.general.theme.system": "Как в macOS",
  "settings.apps.dialog.empty": "Нет запущенных приложений с окнами. Сначала откройте приложение или выберите его через «Выбрать файл…».",
  "settings.hotkey.needsModifier": "Добавьте ⌃, ⌥ или ⌘ — без них эта клавиша перестанет печатать.",
  "settings.keys.a.reveal": "Показать в Finder",
  "settings.ocr.reindex.desc": "После того как добавите язык в macOS.",
  "settings.ocr.reindex.needsLanguage": "В macOS пока нет языка распознавания.",
  "settings.ocr.status.ready": "Есть в macOS: {list}.",
  "settings.ocr.status.none": "В macOS нет языка распознавания.",
  "onboarding.done.toastNoHotkey": "Liqlip готов — откройте его значком в строке меню",
  "settings.update.error.none": "Обновления для macOS лежат на GitHub, на странице релизов.",
  "hud.elevated": "Включите «Универсальный доступ» или нажмите {keys}",
  "hud.shotFailed": "Снимка нет — проверьте «Запись экрана» для Liqlip в Системных настройках",
  "hud.textUnavailable": "macOS не распознаёт текст на этом языке",
  "capture.action.textOff": "macOS не распознаёт текст на этом языке",
  "shots.textNoLang": "macOS не распознаёт текст на этом языке",
  "settings.shot.fileName.error.reserved": "Эти символы другие системы не разрешают в именах файлов: < > : \" / \\ | ? *",
  "settings.shot.error.hotkeyTaken": "Сочетание держит macOS или другое приложение. Выберите другое.",
  "settings.dict.trigger.issue.typing": "«{key}» нужна для набора текста. Добавьте к ней ⌃, ⌥ или ⌘ либо выберите другую.",
  "settings.dict.key.LCtrl": "Левый ⌃",
  "settings.dict.key.RCtrl": "Правый ⌃",
  "settings.dict.key.LAlt": "Левый ⌥",
  "settings.dict.key.RAlt": "Правый ⌥",
  "settings.dict.key.LShift": "Левый ⇧",
  "settings.dict.key.RShift": "Правый ⇧",
  "settings.dict.key.LWin": "Левый ⌘",
  "settings.dict.key.RWin": "Правый ⌘",
  "settings.dict.mic.default": "Как в macOS",
  "settings.dict.mic.defaultNamed": "Как в macOS: {name}",
  "settings.dict.mic.none": "macOS не видит ни одного микрофона. Подключите его и повторите.",
  "settings.dict.error.mic_denied": "macOS не разрешает Liqlip использовать микрофон. Включите: Системные настройки → Конфиденциальность и безопасность → Микрофон.",
  "settings.dict.error.elevated": "Liqlip нельзя печатать в других приложениях. Включите: Системные настройки → Конфиденциальность и безопасность → Универсальный доступ.",
  "settings.dict.claude.key.desc": "Хранится в Связке ключей этого Mac.",
  "settings.dict.claude.key.saved": "Сохранён в Связке ключей этого Mac.",
  "onboarding.clipboard.how2.tray": "Нажмите правой кнопкой на значок Liqlip в строке меню и выберите «История буфера обмена».",
  "dictation.error.micDenied": "Разрешите Liqlip микрофон в Системных настройках",
  "dictation.error.elevated": "Включите «Универсальный доступ» — нажмите ⌘V",
};

/** Exported for the test that both languages override the same keys. */
export const MAC_TEXTS = { en, ru };

export function forMac(locale: "en" | "ru", dict: Record<TranslationKey, string>): Record<TranslationKey, string> {
  const out = { ...dict };
  for (const key of Object.keys(out) as TranslationKey[]) out[key] = macText(out[key]);
  return Object.assign(out, MAC_TEXTS[locale]);
}
