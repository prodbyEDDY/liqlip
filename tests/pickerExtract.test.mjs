// "Take from the text" and links without a tracking tail (SPEC §3.7).
import assert from "node:assert/strict";
import test from "node:test";
import { importTs } from "./helpers/bundle.mjs";

const { extractParts, cleanLinks } = await importTs("src/windows/picker/extract.ts");
const of = (text, kind) => extractParts(text).filter((p) => p.kind === kind).map((p) => p.text);

test("links: punctuation of the sentence stays out, a paired bracket stays in", () => {
  assert.deepEqual(of("Смотри https://a.dev/x?y=1, и (https://ru.wikipedia.org/wiki/Rust_(язык)).", "link"), [
    "https://a.dev/x?y=1",
    "https://ru.wikipedia.org/wiki/Rust_(язык)",
  ]);
  assert.deepEqual(of("www.example.com/a и github.com/acme/app.", "link"), ["www.example.com/a", "github.com/acme/app"]);
  assert.deepEqual(of("файл src/main.rs, foo.bar/baz, и/или", "link"), []);
});

test("e-mails: not cut out of a link", () => {
  assert.deepEqual(of("Пишите: ivan.petrov+shop@mail.example.ru, или sales@пример.рф!", "email"), ["ivan.petrov+shop@mail.example.ru", "sales@пример.рф"]);
  assert.deepEqual(of("https://medium.com/@user/post", "email"), []);
});

test("phones: Russian and international, not any run of digits", () => {
  assert.deepEqual(of("Тел. +7 (999) 123-45-67, 8 800 555 35 35; +44 20 7946 0958, (495) 123-45-67", "phone"), [
    "+7 (999) 123-45-67",
    "8 800 555 35 35",
    "+44 20 7946 0958",
    "(495) 123-45-67",
  ]);
  assert.deepEqual(of("89991234567", "phone"), [], "the record is the phone itself");
  assert.deepEqual(of("итого 12 500 000 и 192.168.100.200, 2024-10-05 12:30", "phone"), []);
});

test("codes: order numbers, one-time codes, cards; no years, dates, prices, or digits of what is taken", () => {
  assert.deepEqual(of("Код 482913, заказ AB-20418-X, карта 4276 1234 5678 9012", "code"), ["4276 1234 5678 9012", "482913", "AB-20418-X"]);
  assert.deepEqual(of("В 2024 году, 2024-10-05, 05.10.2024, 12:30, 1234.56, 2019-2024, 10-2024", "code"), []);
  assert.deepEqual(of("https://a.dev/order/123456 +7 999 123-45-67", "code"), []);
});

test("no repeats, a whole-text part gives nothing, at most 12 of a kind, huge text is cut", () => {
  assert.deepEqual(extractParts(" https://a.dev/x \n"), []);
  assert.deepEqual(of("a@b.ru a@b.ru", "email"), ["a@b.ru"]);
  assert.deepEqual(extractParts(""), []);
  assert.equal(of(Array.from({ length: 40 }, (_, i) => `n${10000 + i}`).join(" "), "code").length, 12);
  const t0 = performance.now();
  extractParts("a.".repeat(300_000));
  extractParts("1 ".repeat(300_000));
  extractParts("a-".repeat(300_000));
  extractParts("https://" + "(".repeat(100_000) + ")".repeat(100_000));
  assert.ok(performance.now() - t0 < 1500, `took ${performance.now() - t0} ms`);
});

test("cleanLinks: only trackers go, the rest stays as written", () => {
  assert.equal(cleanLinks("https://a.dev/p?utm_source=tg&id=5&fbclid=Iw#part"), "https://a.dev/p?id=5#part");
  assert.equal(cleanLinks("https://a.dev/p?utm_source=tg&UTM_Medium=x"), "https://a.dev/p");
  assert.equal(cleanLinks("https://youtu.be/abc?si=XyZ&t=42"), "https://youtu.be/abc?t=42");
  assert.equal(cleanLinks("https://x.com/u/status/1?s=20&t=abc"), "https://x.com/u/status/1");
  assert.equal(cleanLinks("https://shop.ru/?s=boots&t=1"), "https://shop.ru/?s=boots&t=1", "common names stay on other sites");
  assert.equal(cleanLinks("https://a.dev/%D0%B0?q=a+b&&x"), "https://a.dev/%D0%B0?q=a+b&&x");
  assert.equal(cleanLinks("https://a.dev/#/r?utm_source=x"), "https://a.dev/#/r?utm_source=x", "a route inside the hash is the page's own");
  assert.equal(cleanLinks("Вот: https://a.dev/?gclid=1, и https://b.dev/?yclid=2."), "Вот: https://a.dev/, и https://b.dev/.");
});
