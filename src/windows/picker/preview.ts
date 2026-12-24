// Card badge + file family icon + automatic title — port of Liquid Tools
// `shotlibrary/preview.ts` onto the Liqlip `Clip` (kind/meta from the store instead of
// re-deriving from strings). Pure — node-tested (tests/pickerFormat).
import type { Clip } from "$lib/ipc/types";
import type { IconName } from "$lib/icons";

type BadgeClip = Pick<Clip, "kind" | "preview" | "meta" | "formats">;

/** Short format name of a record (a file's in the meta row, any in Quick Look): `TXT · URL · CODE · HEX · RGB · PNG · PDF · ZIP · EMAIL · TEL …`. */
export function entryFormat(c: BadgeClip): string {
  switch (c.kind) {
    case "file": {
      const ext = c.meta.ext ?? c.preview.split("\n")[0].match(/\.([a-z0-9]{1,8})$/i)?.[1];
      return ext ? ext.toUpperCase() : "FILE";
    }
    case "image":
    case "screenshot":
      return c.formats.includes("png") || c.formats.length === 0 ? "PNG" : c.formats[0].toUpperCase();
    case "contact":
      return (c.meta.contact ?? (c.preview.includes("@") ? "email" : "phone")) === "email" ? "EMAIL" : "TEL";
    case "color": {
      const v = c.preview.trim();
      return v.startsWith("#") ? "HEX" : (v.split("(")[0].replace(/a$/i, "").toUpperCase() || "HEX");
    }
    case "link":
      return "URL";
    case "code":
      return "CODE";
    default:
      return "TXT";
  }
}

/** Icon of a file's format family (archive, table, document, video, audio, image, code). */
export function fileIcon(format: string): IconName {
  if (/^(ZIP|RAR|7Z|TAR|GZ|BZ2|XZ)$/.test(format)) return "archive";
  if (/^(XLSX?|CSV|ODS|TSV)$/.test(format)) return "table";
  if (/^(PDF|DOCX?|ODT|RTF|TXT|MD|PPTX?|ODP)$/.test(format)) return "document";
  if (/^(MP4|MOV|AVI|WEBM|MKV)$/.test(format)) return "video";
  if (/^(MP3|WAV|FLAC|M4A|OGG)$/.test(format)) return "music";
  if (/^(PNG|JPE?G|GIF|SVG|WEBP|AVIF|BMP|HEIC|ICO|TIFF?)$/.test(format)) return "image";
  if (/^(JSON|JS|TS|PY|RS|HTML|CSS|XML|YAML|YML|SQL|SH|PS1|C|CPP|H|CS|GO|JAVA)$/.test(format)) return "code";
  if (format === "FILE") return "folder";
  return "file";
}

/** Base name of a Windows/POSIX path. */
export function baseName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/**
 * The tail of a folder path for a file card (FIX-08, `ClipMeta.dir`): the last `keep`
 * folders behind "…" (`C:\Users\me\Documents` → `…\me\Documents`); a short path stays whole
 * (`C:\Projects`, `C:\`, `\\server\share`). Empty / missing → "" (the card shows nothing).
 * The full path goes into the tooltip.
 */
export function pathTail(dir: string | null | undefined, keep = 2): string {
  const raw = (dir ?? "").trim();
  if (!raw) return "";
  const sep = raw.includes("\\") || !raw.includes("/") ? "\\" : "/";
  const parts = raw.split(/[\\/]+/).filter(Boolean);
  if (parts.length <= keep) {
    // A bare drive keeps its root separator ("C:" → "C:\"); anything else as written, minus
    // a trailing separator.
    if (parts.length === 1 && /^[A-Za-z]:$/.test(parts[0])) return `${parts[0]}\\`;
    return raw.length > 1 ? raw.replace(/[\\/]+$/, "") : raw;
  }
  return `…${sep}${parts.slice(-keep).join(sep)}`;
}

/** A file's format for the end of its meta row (the name may be cut); a folder has none → `null`. */
export function fileFormat(c: BadgeClip): string | null {
  const format = entryFormat(c);
  return format === "FILE" ? null : format;
}

/** A picture's size ("1920 × 1080") — the title of its card; other kinds → `null`. */
export function pictureSize(c: Pick<Clip, "kind" | "width" | "height">): string | null {
  return (c.kind === "image" || c.kind === "screenshot") && c.width && c.height ? `${c.width} × ${c.height}` : null;
}

/** A few words (an address, a code, "thanks!"): the card shows them larger. */
export function isShortText(text: string): boolean {
  return text.length <= 48 && (text.match(/\n/g)?.length ?? 0) <= 2;
}

/**
 * Cells copied from a spreadsheet — at least two rows, every row with the same number of tabs — as
 * rows of cells for the card (the first `limit` rows); anything else → `null`.
 */
export function tableRows(text: string, limit = 8): string[][] | null {
  if (!text.includes("\t")) return null;
  // The stored preview is cut at a fixed length: its last row may be incomplete.
  const lines = text.split(/\r?\n/).filter((l) => l.trim());
  if (lines.length < 2) return null;
  const rows = lines.map((l) => l.split("\t").map((c) => c.trim()));
  const columns = rows[0].length;
  if (columns < 2 || !rows.slice(0, -1).every((r) => r.length === columns) || rows[rows.length - 1].length > columns) return null;
  return rows.slice(0, limit);
}
