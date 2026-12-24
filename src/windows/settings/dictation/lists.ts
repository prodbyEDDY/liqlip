// Files for "Names and terms" and "Replacements" (Dictation → Text): the sample a person hands to
// an AI chat, and the reading of what comes back. Pure: files and toasts are in ListFile.svelte.
//
// Format, UTF-8 text: one entry per line; "# …" is a comment. A term is the line itself, a
// replacement is `what is heard => what to write` (nothing on the right = remove the words).
// Chats decorate their answers, so bullets, numbering, code fences and `backticks` are taken off.
import type { Replacement } from "$lib/ipc/types";
import { addWords, replacementIssue, LIST_MAX } from "./logic";

export type ListKind = "vocabulary" | "replacements";
export const LIST_FILE_MAX = 1024 * 1024;

export interface ListImport<T> {
  list: T[];
  added: number;
  updated: number;
  /** lines that do not fit: too long, over the limit, or of the other kind */
  skipped: number;
  /** most lines are of the other kind: the file was meant for the other list */
  otherKind: boolean;
}

const ARROW = /\s*(?:=>|->|→|⇒|\t)\s*/;

/** Text of a file saved by anything: UTF-8, UTF-16 with a mark, or the old Windows encoding. */
export function decodeText(bytes: Uint8Array): string {
  const utf16 = bytes[0] === 0xff && bytes[1] === 0xfe ? "utf-16le" : bytes[0] === 0xfe && bytes[1] === 0xff ? "utf-16be" : null;
  if (utf16) return new TextDecoder(utf16).decode(bytes);
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return new TextDecoder("windows-1251").decode(bytes);
  }
}

const unquote = (s: string) => s.trim().replace(/^(`+|\*\*)(.+)\1$/, "$2").trim();

function lines(text: string): string[] {
  return text
    .split(/\r\n|\r|\n/)
    .map((l) => l.trim())
    .filter((l) => l && !/^#+(\s|$)/.test(l) && !/^```/.test(l))
    .map((l) => l.replace(/^(?:[-*•–—]|\d{1,4}[.)])\s+/, ""));
}

export function importVocabulary(now: readonly string[], text: string): ListImport<string> {
  let list = [...now];
  let skipped = 0;
  let other = 0;
  const rows = lines(text);
  for (const row of rows) {
    if (ARROW.test(row)) {
      other++;
      continue;
    }
    const r = addWords(list, unquote(row));
    list = r.words;
    skipped += r.skipped;
  }
  return { list, added: list.length - now.length, updated: 0, skipped: skipped + other, otherKind: other * 2 > rows.length };
}

/** A phrase that is in the list already gets the new text; the last line about a phrase wins. */
export function importReplacements(now: readonly Replacement[], text: string): ListImport<Replacement> {
  const list = now.map((r) => ({ ...r }));
  const key = (s: string) => s.trim().toLocaleLowerCase();
  const at = new Map(list.map((r, i) => [key(r.from), i]));
  const fresh = new Set<number>();
  const changed = new Set<number>();
  let skipped = 0;
  let other = 0;
  const rows = lines(text);
  for (const row of rows) {
    const m = ARROW.exec(row);
    if (!m) {
      other++;
      continue;
    }
    const from = unquote(row.slice(0, m.index)).replace(/\s+/g, " ");
    const to = unquote(row.slice(m.index + m[0].length));
    const i = at.get(key(from));
    if (replacementIssue(from, to, list, i ?? -1)) {
      skipped++;
    } else if (i === undefined) {
      at.set(key(from), list.length);
      fresh.add(list.length);
      list.push({ from, to });
    } else if (list[i].to !== to) {
      list[i].to = to;
      if (!fresh.has(i)) changed.add(i);
    }
  }
  return { list, added: fresh.size, updated: changed.size, skipped: skipped + other, otherKind: other * 2 > rows.length };
}

// ── the sample ───────────────────────────────────────────────────────────────

const SAMPLE = {
  ru: {
    vocabulary: {
      about: [
        "Liqlip: имена и термины для диктовки",
        "",
        "Как заполнить: по одному слову или названию на строку, ровно так, как его нужно писать.",
        `Не больше ${LIST_MAX} строк. Строки, которые начинаются с решётки, Liqlip пропускает.`,
        "",
        "Список может составить нейросеть. Отправьте ей этот файл и расскажите, чем занимаетесь.",
        "Нейросети: замени примеры ниже именами, названиями продуктов, инструментами и терминами,",
        "которые этот человек будет диктовать. Бери те, что программа распознавания речи может",
        "написать неправильно; обычные слова не нужны. Верни текстовый файл в этом же формате.",
        "",
        "Потом в Liqlip: Настройки → Диктовка → Текст → Имена и термины → Импорт.",
      ],
      example: ["Claude Code", "Kubernetes", "Next.js", "Анна Смирнова"],
      yours: "Уже есть в вашем списке:",
    },
    replacements: {
      about: [
        "Liqlip: замены для диктовки",
        "",
        "Как заполнить: по одной замене на строку, слева что слышится, справа что написать:",
        "    слышится => написать",
        "Если справа ничего нет, слова слева просто уберутся.",
        `Не больше ${LIST_MAX} строк. Строки, которые начинаются с решётки, Liqlip пропускает.`,
        "",
        "Список может составить нейросеть. Отправьте ей этот файл и расскажите, чем занимаетесь.",
        "Нейросети: замени примеры ниже своими. Слева пиши маленькими буквами и так, как слово",
        "произносят: программа распознавания речи часто пишет английские названия русскими буквами.",
        "Если вариантов несколько, дай каждому свою строку. Не ставь слева обычные слова, которые",
        "встречаются в речи сами по себе. Верни текстовый файл в этом же формате.",
        "",
        "Потом в Liqlip: Настройки → Диктовка → Текст → Замены → Импорт.",
      ],
      example: ["клод код => Claude Code", "гит хаб => GitHub", "гитхаб => GitHub", "моя рабочая почта => name@example.com"],
      yours: "Уже есть в вашем списке:",
    },
  },
  en: {
    vocabulary: {
      about: [
        "Liqlip: names and terms for dictation",
        "",
        "How to fill it in: one word or name per line, spelled exactly as it should be written.",
        `Up to ${LIST_MAX} lines. Liqlip skips lines that start with a hash sign.`,
        "",
        "An AI chat can write the list. Send it this file and tell it what you do.",
        "For the AI: replace the examples below with the people, products, tools and terms this person",
        "will dictate. Choose the ones a speech recognizer may misspell; ordinary words are not",
        "needed. Return a text file in this same format.",
        "",
        "Then in Liqlip: Settings → Dictation → Text → Names and terms → Import.",
      ],
      example: ["Claude Code", "Kubernetes", "Next.js", "Siobhan Murphy"],
      yours: "Already in your list:",
    },
    replacements: {
      about: [
        "Liqlip: replacements for dictation",
        "",
        "How to fill it in: one replacement per line, what is heard on the left, what to write on the right:",
        "    heard => written",
        "With nothing on the right the words on the left are simply removed.",
        `Up to ${LIST_MAX} lines. Liqlip skips lines that start with a hash sign.`,
        "",
        "An AI chat can write the list. Send it this file and tell it what you do.",
        "For the AI: replace the examples below. On the left write in lower case what a speech recognizer",
        "would hear; give every variant its own line. Do not put ordinary words that occur in speech",
        "on their own there. Return a text file in this same format.",
        "",
        "Then in Liqlip: Settings → Dictation → Text → Replacements → Import.",
      ],
      example: ["cloud code => Claude Code", "get hub => GitHub", "my work email => name@example.com"],
      yours: "Already in your list:",
    },
  },
} as const;

/** The sample; a person who has a list gets their own entries instead of the examples, so the chat
 *  can go on from there. Windows line ends: it is opened in Notepad. */
export function sampleFile(kind: ListKind, locale: "ru" | "en", rows: readonly string[]): string {
  const s = SAMPLE[locale][kind];
  const about = s.about.map((l) => (l ? `# ${l}` : "#"));
  const body = rows.length > 0 ? [`# ${s.yours}`, ...rows] : s.example;
  return [...about, "", ...body, ""].join("\r\n");
}

export const replacementRow = (r: Replacement): string => `${r.from.trim()} => ${r.to.replace(/\s*[\r\n]+\s*/g, " ").trim()}`.trimEnd();
