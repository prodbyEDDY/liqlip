// Numbers of the dictation pages in the interface language.
import { getLocale, t, type TranslationKey } from "$lib/i18n/index.svelte";
import { formatBytes } from "../logic";

export function size(bytes: number): string {
  const { n, unit } = formatBytes(bytes, getLocale());
  return t(`common.size.${unit}` as TranslationKey, { n });
}

/** 340 ms → "0.3" seconds in the locale's notation. */
export function seconds(ms: number, digits = 1): string {
  return new Intl.NumberFormat(getLocale(), { minimumFractionDigits: digits, maximumFractionDigits: digits }).format(ms / 1000);
}
