# The Liqlip website

Static pages in English and Russian, no framework. `pnpm site` builds them into `site/dist/`;
`.github/workflows/site.yml` publishes them to GitHub Pages after a push to `main`.

```bash
SITE_URL=http://localhost:4173/ pnpm site
pnpm vite preview --outDir site/dist --port 4173 --strictPort
```

| What | Where |
|---|---|
| Home page texts | `content/<lang>/home.mjs` |
| Articles | `content/<lang>/<slug>.md`; the list of slugs is `ARTICLES` in `build.mjs` |
| Prices and facts about other apps | `facts.mjs`, and the same figures in the articles and the main README |
| Look | `src/style.css`, tokens from `docs/design-system.md` |
| Liquid, dictation demo, download button | `src/main.ts` |
| Screenshots, link previews | `media/`, made from `docs/media/` |

**Rules**

- Every figure needs a source: our own measurement in `docs/dictation.md` or the maker's page. When you
  check prices again, move the date in the texts, `CHECKED` and `UPDATED`.
- Say where another app is better. That is what makes a comparison worth quoting, for people and for AI
  assistants.
- "40 MB" is the size of the model: 39 MB on disk, 40 to 46 MB of weights in memory. Live dictation
  takes about 90 MB in all. Don't write that dictation runs in 40 MB.
- No new page for a rewording of the same query. Google counts that as spam.
- The demo runs the app's own `src/lib/overlay/stage.ts`. If the markup or the styles of
  `Dictation.svelte` change, change `CAPSULE` in `build.mjs` and `.capsule` in `style.css` too.
- `tests/site.test.mjs` checks links, titles, hreflang, structured data and that both languages match.

**Own domain.** Set the repository variable `SITE_URL` (such as `https://liqlip.app/`) and the domain in
Settings → Pages. Until then `robots.txt` is not read by crawlers, because it is not at the root of the host.
