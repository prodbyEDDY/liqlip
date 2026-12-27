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
| Articles | `content/<lang>/<slug>.md`; the list of slugs is `ARTICLES` in `build.mjs`, its place in the footer is `FOOTER` there |
| Prices and facts about other apps | `facts.mjs`, and the same figures in the articles and the main README |
| Look | `src/style.css`: the look of the settings window (`docs/settings.md` §1), live cards that float over a wallpaper, in two themes. The first visit takes the theme of the system, the card with two "Aa" changes it |
| Downloads and stars | `github()` in `build.mjs` reads them at build time, and `site.yml` builds every morning. Installers only (`.exe`, `.dmg`), without update manifests and the mark of an install; the in-app update takes the same installer, so it counts too. A number under 9 (`ENOUGH`) is not shown |
| Wallpaper, the capsule in the header, a card growing into its section, dictation in the hero and the change of selected text (`speaker()`), download buttons (a Mac gets the Mac one first), Mac keys (`<kbd data-mac>`) | `src/main.ts`, `src/folds.ts` |
| Clipboard, screenshot and recording demos | `demo/`: the app's own `Picker`, `Capture`, `Recorder` and `Shots` in a frame, on the app's browser mock |
| The film at the top of the README | `tools/film.mjs` makes `docs/media/dictation-live.webp` from the hero |
| Pictures | `media/`, made by `tools/media.mjs`; the icon is apart, and `transcribe-<lang>.webp` is made by `tools/settings.mjs`, with the pictures of the settings in the main README (`docs/media/{settings,dictation,transcribe}-*.png`) |
| The film about dictation | `media/film-{large,small}-<lang>.mp4` (1080p at 60 fps, 720p at 30 for phones) and `film-<lang>.webp`, its frame at 2.6 s. The words are in the picture, so a language gets it with its own render and a `film` block in `home.mjs` (`sound` and `mute` name the button). The sound is music only: a synthetic voice was turned down |
| A picture in an article | `![what is on it](media:name)` on its own line takes `media/name-<lang>.webp`, 1920 × 1200 |

**The demos** are the real windows of the app, so they change with it. `demo/picker.ts`, `demo/capture.ts` and
`demo/record.ts` are the scripts: they press keys and move a mouse through `demo/act.ts`. What the
person has copied is `demo/seed.ts`, the frozen desktop is `demo/shots.ts`, and the marbles that are recorded are `demo/balls.ts`. After a change to the look of
the shelf or the overlay, run `node site/tools/media.mjs` for new first pictures.

**Rules**

- Little text on the home page: a heading and a sentence or two for each section, no captions. Details
  belong in the articles.
- Every figure needs a source: our own measurement in `docs/dictation.md` or the maker's page. When you
  check prices again, move the date in the texts, `CHECKED` and `UPDATED`.
- Say where another app is better. That is what makes a comparison worth quoting, for people and for AI
  assistants.
- "40 MB" is the size of the model: 39 MB on disk, 40 to 46 MB of weights in memory. Live dictation
  takes about 90 MB in all. Don't write that dictation runs in 40 MB.
- No new page for a rewording of the same query. Google counts that as spam.
- The hero runs the app's own `src/lib/overlay/stage.ts`. If the markup or the styles of
  `Dictation.svelte` change, change `CAPSULE` in `build.mjs` and `.capsule` in `style.css` too.
- `tests/site.test.mjs` checks links, titles, hreflang, structured data and that both languages match.

**Search engines.** After each publication `tools/indexnow.mjs` sends the addresses from the sitemap to
IndexNow, which Bing and Yandex read. Google does not: its Search Console holds the sitemap, and the file
`google….html` in `build.mjs` keeps the access to it. The `msvalidate.01` tag does the same for Bing.
The badge under the footer of the home page and in the main README is the price of the free listing on
opensourcealternatives.to.

**Own domain.** Set the repository variable `SITE_URL` (such as `https://liqlip.app/`) and the domain in
Settings → Pages. Until then `robots.txt` is not read by crawlers, because it is not at the root of the host.
