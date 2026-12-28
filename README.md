<div align="center">

<img src="design/app-icon.svg" width="88" height="88" alt="Liqlip">

# Liqlip

**Say it. It's written.**<br>
Free, open source voice dictation for Windows and Mac. Hold a key and talk: a 40 MB model on your own
computer types it into any app. No cloud, no account, no subscription.

<a href="https://prodbyeddy.github.io/liqlip/"><img src="docs/media/dictation-live.webp" width="840" alt="Dictation in Liqlip: the words appear in a small black capsule while you speak, then the finished text lands in the message field"></a>

**[Download for Windows](https://github.com/prodbyEDDY/liqlip/releases/latest)** ·
[Mac](#macos) ·
[Website](https://prodbyeddy.github.io/liqlip/) ·
[Features](#features) ·
[Compared to paid apps](#a-free-alternative-to-wispr-flow-spokenly-and-superwhisper) ·
[Shortcuts](#keyboard-shortcuts) ·
[Privacy](#privacy)

[![Release](https://img.shields.io/github/v/release/prodbyEDDY/liqlip?style=flat-square&label=release&color=171717)](https://github.com/prodbyEDDY/liqlip/releases/latest)
[![Windows 10 / 11](https://img.shields.io/badge/Windows-10%20%7C%2011-171717?style=flat-square)](#windows)
[![macOS 14+](https://img.shields.io/badge/macOS-14%2B-171717?style=flat-square)](#macos)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-171717?style=flat-square)](LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/prodbyEDDY/liqlip/ci.yml?branch=main&style=flat-square&label=CI&color=171717)](https://github.com/prodbyEDDY/liqlip/actions/workflows/ci.yml)

</div>

## What it does

**Dictation.** Hold the right `Alt` and talk, and the text appears at the caret in any app. The words show up
as you speak. The first model Liqlip offers, TinyASR, is a 39 MB download and uses about 90 MB of memory
while you dictate. There are more than eighty others, up to Whisper Large v3. The same models turn
[audio and video files](#transcribe-files) into text or subtitles, for you and for the
[AI agents](#for-ai-agents-mcp) on your computer.

**Clipboard history.** `Alt + V` opens everything you copied: text, links, code, colors, images and files.
Start typing to search, press `Enter`, and the item is pasted where you were working.

**Screenshots.** `PrtSc` freezes the screen. Take a window or an area, draw arrows and text right there,
press `Enter`. The shot is on the clipboard, in a file and in the same history. On Windows, `Shift + PrtSc` records
the screen, a window or an area as a 60 fps video.

It all works offline, and your voice, clipboard and screenshots never leave the computer.

<img src="docs/media/shelf.webp" width="840" alt="The Liqlip shelf over a letter: clipboard history as cards with text, pictures, colors, links and files">

## Features

### Clipboard

**Capture**
- Records every copy without polling, using the Windows clipboard listener. A hung source app
  can't freeze Liqlip.
- Seven kinds of items: text, links, code, colors, contacts, images and files. Rich formats
  (HTML, RTF, PNG, file lists) are kept, so you can later paste an item in a specific format.
- Global de-duplication: copying something again moves the existing card to the top instead of
  adding a duplicate.
- Remembers the source app with its icon, so you can filter by it.

**The shelf**
- Instant full-text search with highlighting. Cyrillic and Latin both match case-insensitively.
- Filter tokens with autocomplete: `app:` `type:` `in:` `is:` `date:` `-word`.
- Pills for Favorites, Frequent (what you paste most), each type, Snippets and your own folders.
  Hold `Alt` to see their numbers.
- 2D keyboard navigation, `Ctrl + 1…9` to paste by position. Mark several cards and they are
  pasted in the order you marked them; the number is on the card.
- Come back within a minute and the shelf is where you left it, unless you copied something new.
- **Quick Look** (`Space`): the full item with details. Edit text in place with `Ctrl + E`.
- **Actions menu** (`Ctrl + K`): a searchable list of everything you can do with the item,
  including text transforms (case, trim, sort lines, JSON, Base64, slug, transliteration, text typed in
  the wrong keyboard layout…).
- **Take from the text:** pick the links, e-mails, phone numbers or codes out of a long text, or out of a
  picture whose text was recognized.
- Drag cards out of the shelf into other apps. Undo with `Ctrl + Z`.
- Five positions (center, top, bottom, left, right). Light and dark themes.

**Paste**
- Returns focus to the window you came from and releases any held modifier keys before pasting,
  so you never get a stray "v".
- Never types into the wrong window. If the target can't be confirmed, or it runs as
  administrator, the item is copied and a small HUD tells you which shortcut to press.
- A paste shortcut per app (`Ctrl + V`, `Shift + Insert` or your own), for terminals and other
  special cases.
- Plain-text paste, paste as a chosen format, and paste-and-keep-open. A shortcut of your own can paste
  the clipboard without formatting in any window, and links can go without their tracking tail.

**Organize**
- Favorites and folders, both in your own order (drag, or `Alt + arrows`).
- **Snippets** with placeholders: `{clipboard}`, `{date}`, `{time}`, `{uuid}`,
  `{date format="d MMMM yyyy"}`, `{date offset="+1d"}`, modifiers such as `| trim | uppercase`,
  and `{cursor}` to place the caret after pasting. Give a snippet a keyword such as `!sig`, type it in
  any window, and it turns into the text.
- **Paste stack:** queue several items, then press `Alt + Shift + V` to paste them one by one,
  in order, without opening the shelf.
- **OCR:** text in images is recognized in the background with the built-in Windows OCR engine.
  That text becomes searchable, and **Copy text from image** puts it on the clipboard.

**Everything else**
- A settings window with one place for each setting and a search (`Ctrl + F`), and a three-step onboarding.
- Retention by age, by item count and by disk space.
- Backups to a single `.liqlip` file, restored by replacing or by merging without duplicates.
- Read-only import of history from Liquid Tools, screenshots included, safe to repeat.
- Interface in English and Russian.

<table>
  <tr>
    <td width="50%">
      <img src="docs/media/search.webp" alt="Search narrowed to one app">
      <p align="center"><b>Search with filter tokens</b><br><sub><code>app:messages</code> becomes a chip; type to narrow further.</sub></p>
    </td>
    <td width="50%">
      <img src="docs/media/quicklook.webp" alt="Quick Look with item details">
      <p align="center"><b>Quick Look</b><br><sub>The full item, its source, size and history. <code>Ctrl + E</code> to edit.</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/media/actions.webp" alt="The actions menu">
      <p align="center"><b>Actions menu</b><br><sub>Every action for the item, searchable, with its shortcut.</sub></p>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/media/settings-dark.png">
        <img src="docs/media/settings-light.png" alt="Settings: a sidebar with search and a page of cards, one for each group of settings">
      </picture>
      <p align="center"><b>Settings</b><br><sub>Every page on one screen, with a search. Privacy defaults are already on.</sub></p>
    </td>
  </tr>
</table>

### Dictation

On from the first launch: a small model (about 39 MB) downloads by itself. Other models are in
Settings → Dictation, and dictation can be turned off there.

- **Any app.** The text goes in at the caret, like a paste, and your clipboard is put back after it.
- **Your key.** The right `Alt` out of the box; also `F13`–`F24`, side mouse
  buttons or a chord. Hold it and talk, or tap once to start and once more to stop. `Esc` cancels.
- **Live text.** Streaming models show the words while you speak, in a small overlay that never
  takes the focus and lets clicks through.
- **More than 80 models**, downloaded from the app: GigaAM and Parakeet, Whisper, SenseVoice,
  small streaming ones, and TinyASR, a tiny Russian and English model built in. Liqlip suggests one
  for your language and PC.
- **Fast on a CPU**, faster on a graphics card: Parakeet and GigaAM can run on any DirectX 12 GPU.
- **Clean text.** Filler words, spoken punctuation, your own vocabulary and replacements, all local.
  Save a sample file, let an AI chat fill it with your terms, and import the list.
- **AI cleanup, if you want it**, with your own key for Claude, OpenAI, Gemini, DeepSeek or OpenRouter:
  tidies the text up. The default mode is made for developers and restores product names and terms.
- **Nowhere to type?** The capsule grows upwards and shows the text with a **Copy** button.
- **Nothing is lost.** Cancelled a dictation or clicked away? `Alt + Shift + Z` brings the last one back.
  What you dictate is also kept in the same history.
- **Say "press enter"** at the end, and the message is sent.
- **A style for each app:** AI cleanup can write one way in mail and another in a chat.
- **Change text by voice.** Select text in any app, hold the right `Ctrl` and say what to do with it:
  "shorter and more polite", "translate into English". The new text replaces the selection at once, or is
  shown first with a **Replace** button. Ask "what does this mean?" and the answer opens above the capsule.
  It uses the same service and key.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/dictation-dark.png">
  <img src="docs/media/dictation-light.png" width="760" alt="Dictation settings: the list of speech models with sizes and Download buttons">
</picture>

### Transcribe files

Settings → Transcribe files turns the speech in audio and video into text, on your PC, with the model
you use for dictation.

- **Drop in what you have:** MP4, MOV, MKV, WebM, MP3, M4A, OGG, FLAC, WAV and more, several at a
  time. Formats such as WMA and AVI are read with the codecs of Windows.
- **Take it away** as plain text, with or without timecodes, or as SRT subtitles.
- Works in the background and steps aside while you dictate. The file never leaves the PC, and the
  text is kept only until you quit, unless you save it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/transcribe-dark.png">
  <img src="docs/media/transcribe-light.png" width="760" alt="The Transcribe files page: the text of a video with buttons to copy it, save it or take subtitles">
</picture>

### For AI agents (MCP)

Claude Code and Codex on your computer find Liqlip by themselves. Ask one to "transcribe call.mp4 and list
what we agreed on", and it gets the text from Liqlip, made on your PC by the model you chose.

- **Nothing to set up.** Liqlip adds itself to the settings of both and takes itself out when you turn this off or
  uninstall it. For another agent, Settings → MCP has the lines to paste.
- **No key, no upload.** The recording stays on your PC. The agent gets the text, and usually sends it to its own
  AI service, like everything else it reads.
- Long recordings, several files at once, timecodes and SRT subtitles work, too.

### Screenshots

**Capture**
- `PrtSc` freezes every monitor at once, before any Liqlip window appears, and dims the screen
  under the cursor. Until you start selecting, the overlay follows the cursor to another monitor.
- Hover highlights the window under the cursor, down to inner panes such as a browser page or a
  side panel (hold `Alt` for the outer window). Click to take that window, drag for an area
  (`Shift` for a square, `Alt` from the center, hold `Space` to move it), or click the desktop
  for the whole monitor.
- A magnifier with a crosshair and coordinates for pixel-exact edges (`M` to toggle, the mouse
  wheel to zoom), and the live size of the area. Click the size to type exact numbers or pick
  proportions. Arrow keys move the cursor by one pixel.
- The edges of the area catch on the borders of windows, so a neat frame takes one drag.
- The frame stays adjustable while you draw: its handles sit outside the area, so drawing never
  grabs them, and the tool panel docks beside the frame.
- `Ctrl + PrtSc` takes the screen under the cursor without the overlay. Capturing the active
  window, repeating the last region, copying text from the screen and a 3, 5 or 10 second delay
  are in the tray menu; the first three can also get their own shortcuts. For launchers and
  scripts: `liqlip --capture [region|screen|window|repeat|text|record]`.

**Record the screen** (Windows)
- `Shift + PrtSc`, or *Video* at the top of the screenshot overlay. Pick the screen, a window or an
  area, switch the microphone and the computer's sound on or off, press *Record*.
- 60 frames per second, MP4 (H.264), encoded by the graphics card when it can. A small bar shows the time, with pause
  and stop; it is not in the video. The same shortcut stops the recording.
- The video lands in the screenshot folder, on the clipboard and in the history. Drag its
  thumbnail straight into a chat.

**Annotate**
- Tools: arrow (straight, curved or double), line, rectangle, ellipse, pen, highlighter, text
  (plain or on a colored badge), numbered counters, hide (a solid bar, pixels or blur),
  spotlight and a color picker. `Ctrl + V` pastes an image as an object.
- **A drawing tool always draws.** A press starts a new object, even on top of another one, and
  the tool stays active, so three arrows take three drags. To move or change objects, switch to
  Select (`V`) or hold `Ctrl`; let go and you are drawing again.
- New objects get no box or handles. Changing the color, size or style right after drawing
  applies to the object you just drew, and each tool remembers its own settings.
- Eight color presets plus a custom color, five sizes, outline or fill. Full undo and redo.
- `Esc` never silently throws away your drawing: with objects on the screen, closing asks for a
  second `Esc`.

**After the shot**
- `Enter` copies the shot, saves it to the folder and adds it to your history, then returns
  focus to the window you were in, so `Ctrl + V` pastes it right away. All three are optional.
- A stack of up to four thumbnails in the bottom corner, which never takes focus. Click one to
  edit it, drag it into any app as a PNG file, or hover for **Copy**, **Save** (or **Show in folder**),
  edit, pin, copy text and delete. It hides after 10 seconds unless you
  hover it; the delay is configurable.
- **Editor window:** the same tools plus a non-destructive crop, zoom and pan. **Done** writes
  the result back into the same history item. Any image from your history opens here too
  (`Ctrl + E` in the shelf).
- **Pin to screen** (`Ctrl + P`): the picture floats above every window. Drag it, zoom with the
  wheel, change opacity with `Ctrl + wheel`. Up to six pins at a time.
- **Copy text from the screen:** select an area and its text goes to the clipboard, recognized
  by Windows OCR. No picture is kept.

**Storage**
- Shots live in the same history as your copies: a **Screenshots** pill, the `type:screenshot`
  token, favorites, folders, retention and backups all apply.
- Annotations are non-destructive. The original picture and the objects are stored separately,
  so **Edit** reopens a shot with arrows and text you can still move.
- Files go to `Pictures\Liqlip`, named `Liqlip {date} {time}` by default (`{app}` and `{n}` are
  available too), as PNG or JPG. The clipboard and the history always get PNG.

<table>
  <tr>
    <td width="68%">
      <img src="docs/media/capture.webp" alt="The capture overlay: a chart is selected, a red arrow points at a bar, the tool panel is docked under the frame">
      <p align="center"><b>Annotate in place</b><br><sub><code>PrtSc</code>, select, draw, press <code>Enter</code>. The panel docks to the frame.</sub></p>
    </td>
    <td width="32%">
      <img src="docs/media/thumbnail.webp" alt="The thumbnail of a new screenshot in the corner of the screen with its buttons">
      <p align="center"><b>Thumbnail</b><br><sub>Drag it into a chat or click to edit.</sub></p>
    </td>
  </tr>
</table>

<sub>The screen content in these pictures is made up.</sub>

## A free alternative to Wispr Flow, Spokenly and superwhisper

If you are looking for a free dictation app for Windows that works without a subscription, an
account or the internet, this is how Liqlip compares.

| | Liqlip | Wispr Flow | Spokenly | superwhisper |
|---|---|---|---|---|
| Price | Free | $15 a month, $12 paid yearly | Free with local models, Pro $12 a month paid yearly | Free with local Whisper, Pro $8.49 a month or $249.99 once |
| Limit of the free plan | None | 2,000 words a week, blocked at 5,000 | None on local models | No live text, no Parakeet |
| Speech is recognized | On your PC | In the cloud | On your PC or in the cloud | On your PC or in the cloud |
| Open source | GPL-3.0 | No | Not stated | Not stated |
| Clipboard history and screenshots | Built in | No | No | No |

<sub>From the makers' pages on 24 December 2026: [Wispr Flow](https://wisprflow.ai/pricing) and its
[limits](https://docs.wisprflow.ai/articles/4760791189), [Spokenly](https://spokenly.app/pricing),
[superwhisper](https://superwhisper.com/docs/billing/plans.md). They also do things Liqlip doesn't: phones,
meetings. Names belong to their owners.</sub>

Among the free, open source apps, the closest is [Handy](https://github.com/cjpais/Handy). It runs on Linux too and does
only dictation. Here is [how the two differ](https://prodbyeddy.github.io/liqlip/handy-vs-liqlip/).

**How good is a 40 MB model?** The same 30 FLEURS recordings on a Core i7-14700KF, 4 threads:

| | TinyASR (Russian, English, Ukrainian) | Parakeet Ultra int8 |
|---|---|---|
| Download | 39 MB | 668 MB |
| Memory | about 90 MB | about 1 GB |
| Wrong words, Russian | 6.4 % | 6.4 % |
| Wrong words, English | 6.4 % | 4.9 % |
| Processor during live dictation | 0.6 of a core | 5.5 cores |

A small sample, so read it as a comparison. If English accuracy matters most, download Parakeet Ultra
in the app. Details are in [docs/dictation.md](docs/dictation.md) (in Russian).

## Questions

**Is Liqlip really free?** Yes. There is no paid plan, no trial and no account. AI cleanup is
optional and uses your own key for Claude, OpenAI, Gemini, DeepSeek or OpenRouter.

**Does dictation work offline?** Yes, once a model is downloaded.

**Do I need a graphics card?** No. Small models run on the processor; Parakeet and GigaAM can use any
DirectX 12 card.

**Which languages can I dictate in?** Russian, English and Ukrainian with the first model, most
European and many Asian languages with other TinyASR models, 99 languages with Whisper.

## Keyboard shortcuts

**Global**

| Keys | Action |
|---|---|
| `Alt + V` | Open or close the shelf |
| right `Alt` | Dictate, once dictation is on: hold and talk, or tap to start and stop |
| right `Ctrl` | Change the selected text by voice, once a key for AI cleanup is saved: hold and say what to do |
| `Alt + Shift + Z` | Insert the last dictation again, or bring back a cancelled one |
| `Alt + Shift + V` | Paste the next item from the paste stack |
| `PrtSc` | Screenshot: pick a window or an area |
| `Ctrl + PrtSc` | Screenshot of the screen under the cursor |
| `Shift + PrtSc` | Record the screen; press again to stop (Windows) |

All of them are configurable. You can also bind *Pause recording*, *Skip next copy*, *Active
window*, *Repeat last region* and *Copy text from the screen*.

> **Windows 11 and `PrtSc`.** Windows can hand the Print Screen key to its Snipping Tool, and
> then Liqlip doesn't get it. When that happens, the onboarding takes `Ctrl + Shift + PrtSc` instead, and
> Settings → Screenshots shows a notice with **Open settings** and free shortcuts. To give the key back,
> turn off *Use the Print screen key to open screen capture* in Windows Settings →
> Bluetooth & devices → Keyboard (Accessibility → Keyboard before the August 2025 update). Liqlip never changes this
> setting for you.

**On a Mac**, `Ctrl` in these tables is `⌘`, `Alt` is `⌥` and `Shift` is `⇧`. Exceptions:

| Windows | macOS |
|---|---|
| `PrtSc` · `Ctrl + PrtSc` | `⌥⇧4` · `⌥⇧3` (`⌘⇧3` and `⌘⇧4` stay with the system) |
| `Ctrl + Tab` · `Ctrl + Space` | `⌃Tab` · `⌃Space` (macOS takes them with `⌘`) |

**In the shelf**

| Keys | Action |
|---|---|
| *type* | Search |
| `↑ ↓ ← →` · `PgUp` `PgDn` · `Home` `End` | Move through the cards |
| `Enter` | Paste into the previous window |
| `Shift + Enter` | Paste as plain text |
| `Alt + Enter` | Paste and keep the shelf open |
| `Ctrl + Enter` | Copy only |
| `Ctrl + 1…9` | Paste the N-th visible card |
| `Space` · `Ctrl + Y` | Quick Look |
| `Ctrl + K` · right-click | Actions menu |
| `Ctrl + D` | Add to or remove from favorites |
| `F2` · `Ctrl + E` | Rename · edit (pictures open in the editor) |
| `Ctrl + P` | Pin a picture to the screen |
| `Ctrl + O` · `Ctrl + Shift + O` | Open · show in Explorer |
| `Delete` · `Ctrl + Z` | Delete · undo |
| `Ctrl + A` · `Shift + arrows` | Select everything found · select a range |
| `Ctrl + Space` | Mark a card; marked cards are pasted in this order |
| `Alt + arrows` | Move the card within Favorites or a folder |
| `Ctrl + Shift + S` | Add to the paste stack |
| `Ctrl + Tab` · `Alt + 1…9` | Next pill · pill N (hold `Alt` to see the numbers) |
| `Ctrl + ,` | Settings |
| `Esc` | Step back: close a layer, clear the selection, clear the search, close the shelf |

**Screenshot overlay: picking a target**

| Keys | Action |
|---|---|
| click · drag | Take the window under the cursor · select an area |
| `Shift` · `Alt` · hold `Space` | While dragging: square · from the center · move the area |
| `↑ ↓ ← →` · `Enter` | Move the cursor by 1 px (`Shift`: 10 px) · start and finish an area |
| `F` · `R` | Whole screen · last region |
| `M` · mouse wheel | Magnifier on or off · zoom |
| `Esc` | Close the overlay |

**Screenshot overlay: with the frame**

| Keys | Action |
|---|---|
| `Enter` | Done: copy, save and keep the shot, as set in Settings |
| `Ctrl + C` · `Ctrl + S` · `Ctrl + Shift + S` | Copy, no file · save to the folder, no copy · save as… |
| `Ctrl + P` | Pin to the screen |
| `Ctrl + arrows` · `Alt + arrows` | Move the frame · resize it (`Shift`: 10 px) |
| `Esc` | Step back: the current gesture, text, selection, the Select tool, then close |

**Annotation tools** (in the overlay and in the editor window)

| Keys | Action |
|---|---|
| `V` | Select |
| `A` · `L` | Arrow · line |
| `R` · `E` | Rectangle · ellipse |
| `P` · `H` | Pen · highlighter |
| `T` · `N` | Text · counter |
| `B` · `S` | Hide (`Shift + B`: next style) · spotlight |
| `C` · `I` | Crop (editor window) · color picker |
| hold `Ctrl` | Select for a moment, then keep drawing |
| `1…5` · `[` `]` | Size |
| `Shift + 1…8` | Color preset |
| `F` | Outline or fill |
| `Delete` · `Ctrl + D` · `Ctrl + A` | Delete · duplicate · select all |
| `Ctrl + Z` · `Ctrl + Y` | Undo · redo |
| `Enter` | Done |
| `Esc` | Finish the text, clear the selection, back to Select |
| `?` | All shortcuts |

In the editor window, hold `Space` or the middle button to pan; `Ctrl + wheel` or `Ctrl + =` and
`Ctrl + -` zoom, `Ctrl + 0` fits the picture and `Ctrl + 1` shows it at 100 %.

Shortcuts are matched by physical key, so they work the same in the Russian keyboard layout.

## Search syntax

| Token | Example | Finds |
|---|---|---|
| `app:` | `app:chrome` | Items copied from an app |
| `type:` | `type:code` | `text` `link` `code` `color` `contact` `image` `screenshot` `file` |
| `in:` | `in:work` | Items in a folder |
| `is:` | `is:fav` · `is:snippet` | Favorites · snippets |
| `date:` | `date:today` | `today` `yesterday` `week` `month` |
| `-word` | `-draft` | Excludes items containing the word |

Typing `:` opens suggestions, and each token turns into a chip. Search covers the full text,
titles, URLs, file names and recognized image text.

## Privacy

Liqlip is private by default. Every protection below is on out of the box:

- **Password managers.** Copies marked private by Windows are ignored
  (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory`,
  `CanUploadToCloudClipboard`, `Clipboard Viewer Ignore`). This covers KeePass, KeePassXC,
  Bitwarden and Windows' own dialogs.
- **Ignored apps.** Nothing copied in these apps is saved. The list starts with KeePass,
  KeePassXC, 1Password and Bitwarden, and you can add any app.
- **Looks like a secret.** A copy that is entirely a card number (Luhn-checked), an API key with
  a known prefix (`sk-`, `ghp_`, `github_pat_`, `xoxb-`, `AKIA…`, `AIza…`) or a PEM private key
  is not saved.
- **Pause, skip and delete.** Pause recording for a while, skip the next copy, or delete
  everything from the last 5 minutes to 24 hours. Deleted items leave no traces on disk.
- **Screenshots stay on your PC.** A shot goes only to the clipboard, your history and the
  folder you chose. There is no upload, no cloud and no share link.
- **Out of other apps' recordings.** The capture overlay and the thumbnails are excluded from
  screen recording and screen sharing by other apps. Pinned pictures stay visible, since you pin
  them to show them.
- **Local only.** History lives in a SQLite database in `%APPDATA%\com.liqlip.app`. Its logs
  never contain what you copy or dictate.
- **When the network is used.** To look for an update, to download the small dictation model on the first launch,
  for what you turn on in dictation, and once to count the install.
  From 1.3.1 on, Liqlip asks GitHub for the number of the latest version once a day; nothing about you
  is in the request, and you can turn it off in Settings → About. An update is downloaded only when
  you say so. Speech is recognized
  on your PC; downloading a speech model fetches its files. If you save your own API key
  for AI cleanup (it can be turned off), the **text** of a dictation, your clean-up
  instructions and your vocabulary are sent to the service you chose: Anthropic, OpenAI, Google,
  DeepSeek or OpenRouter (which passes them on to Google). When you change selected text by
  voice, that text and your request are sent there too. Audio and clipboard history
  are never sent. Keys are encrypted for your Windows account (DPAPI) and are not included in
  backups.
- **What is counted.** Installs, and nothing else. From 1.4.0 on, a new copy downloads one tiny file from
  GitHub once, after the first setup, and the number of downloads is the number of installs. No ID and
  nothing about you is in the request, updates are not counted, and you can turn it off in the first
  setup or in Settings → Privacy.

## Install

### Windows

1. Download `Liqlip_1.6.0_x64-setup.exe` from
   [Releases](https://github.com/prodbyEDDY/liqlip/releases/latest).
2. Run it. No administrator rights are needed: it installs per user into `%LOCALAPPDATA%\Liqlip`.
   The installer isn't code-signed, so SmartScreen may warn you. Choose **More info → Run
   anyway**.
3. Press `Alt + V`. The first launch opens three short screens: the clipboard, screenshots and
   dictation, a key to press on each.

Liqlip starts with Windows; you can turn that off in Settings → General. To update, press **Check**
in Settings → About (from version 1.2.1; an older one is updated by installing over it). From
1.3.1 on, it also looks once a day by itself and tells you when there is a new one. WebView2 is part of
Windows 10 and 11. If it's missing, the installer downloads it.

**Uninstall:** Settings → Apps → Installed apps → Liqlip. Tick **Delete the application data**
to also remove your history and settings.

### macOS

macOS 14 or later, Apple silicon or Intel. The Mac version is new and has had far less use than the
Windows one: please report what breaks.

1. Download the `.dmg` for your Mac from [Releases](https://github.com/prodbyEDDY/liqlip/releases):
   `aarch64` for Apple silicon, `x64` for Intel. Version 1.2.2 and older have no Mac build.
2. Drag Liqlip to Applications and open it. It isn't signed with an Apple certificate, so macOS
   blocks the first launch: go to System Settings → Privacy & Security and choose **Open Anyway**.
3. Press `⌥V`. Liqlip lives in the menu bar and has no Dock icon.

macOS asks for permissions when they are first needed, all under Privacy & Security:

| Permission | What needs it |
|---|---|
| Accessibility | Pasting into other apps, the dictation key. Without it Liqlip copies, and you press `⌘V` |
| Screen Recording | Screenshots |
| Microphone | Dictation |

After an update macOS may ask for them again. To update, install the new `.dmg` over the old version.

## Build from source

Requirements: Windows 10 or 11, or macOS 14+ with the Xcode command line tools; [Node.js](https://nodejs.org) 24+, [pnpm](https://pnpm.io) 12+,
[Rust](https://rustup.rs) 1.90+ (on Windows the MSVC toolchain) and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
pnpm install
pnpm tauri dev      # run the app
pnpm tauri build    # → src-tauri/target/release/bundle/nsis/Liqlip_<version>_x64-setup.exe
                    #   on a Mac: bundle/dmg/Liqlip_<version>_<arch>.dmg
```

**UI without the native app.** `pnpm dev` serves the UI at `http://localhost:1430` with an
in-memory mock backend, so the shelf, settings and the screenshot windows work in a normal
browser:
- `/picker.html`
- `/settings.html`
- `/hud.html?kind=copied`
- `/capture.html` (a made-up desktop to capture), `/editor.html`, `/shots.html`,
  `/pin.html?clip=<id>`

Flags such as `?mock-empty=1`, `?mock-error=1`, `?mock-position=bottom` and `?mock-scale=1.5`
show other states; the full list is in [`src/lib/ipc/mock/bus.ts`](src/lib/ipc/mock/bus.ts).

**Checks** (the same ones CI runs):

```bash
pnpm check                                          # svelte-check: 0 errors, 0 warnings
pnpm test                                           # node:test, incl. the TS ↔ Rust contract guard
pnpm build                                          # type check + production frontend build
cargo test --manifest-path src-tauri/Cargo.toml     # Rust unit tests
```

## Project structure

```
src-tauri/src/
  capture/     clipboard listener, snapshot, privacy markers, classification
  store/       SQLite (WAL, FTS5 trigram), feed, retention, media, backups, screenshots
  paste/       focus handling, SendInput, per-app paste shortcuts, paste stack, drag-out
  picker/      shelf window state machine, docking, HUD
  hotkeys/     global hotkeys and the shortcut recorder
  ocr/         Windows.Media.Ocr background queue
  mac/         the macOS side of all of the above
  import/      Liquid Tools import, .liqlip backups
  dictation/   microphone, speech engines and the model catalog, triggers, text rules, insertion
  transcribe/  text of audio and video files: decoding, cutting, the queue
  mcp/         the MCP server for AI agents and their settings
  screenshot/  screen freeze, window tree, capture sessions, commit, files, and the
               thumbnail, editor and pin windows
src/
  windows/picker/     the shelf (Svelte 5): grid, search, Quick Look, actions, snippets
  windows/settings/   settings window and onboarding
  windows/hud/        paste / copy toasts
  windows/dictation/  the dictation overlay
  windows/capture/    the screenshot overlay: window or area, frame, tool panel
  windows/shots/      thumbnails after a shot
  windows/editor/     the editor window
  windows/pin/        pictures pinned to the screen
  lib/editor/         the annotation editor shared by the overlay and the editor window
  lib/                IPC contract and mock, i18n (EN + RU), components, snippet engine
site/                 the website: texts in Markdown, a small static build
docs/                 spec, architecture, design system (in Russian)
```

**Stack:** Tauri 2, Rust, Svelte 5 (runes), Vite, Tailwind CSS 4, TypeScript. On the Rust side:
`rusqlite` (bundled SQLite with FTS5), `windows` (Win32 and WinRT), `image`, `sherpa-onnx`, `ort`
(ONNX Runtime with DirectML) and TinyASR for speech. Fonts are Inter
and JetBrains Mono; icons are Heroicons.

## Documentation

Developer docs are in [`docs/`](docs/), written in Russian:
- [SPEC](docs/SPEC.md): every surface, key, action and setting.
- [ARCHITECTURE](docs/ARCHITECTURE.md): windows, SQLite schema, the capture, paste, hotkey and
  screenshot pipelines, and the IPC contract.
- [Dictation](docs/dictation.md): models, engines, triggers and insertion.
- [Transcribing files](docs/transcribe.md): decoding, the queue and the page.
- [MCP](docs/mcp.md): how AI agents find Liqlip and what they can ask for.
- [macOS](docs/macos.md): the Mac layer, permissions and builds.
- [Design system](docs/design-system.md).
- [ROADMAP](docs/ROADMAP.md).

[`CLAUDE.md`](CLAUDE.md) holds the hard rules for contributors and coding agents.

## Known limitations

- **No code signing yet**, so SmartScreen may warn about the first install. Updates inside the app
  carry our own signature and are checked against it.
- **OCR quality depends on the Windows language pack.** In *System* mode, Windows may pick a
  non-English engine that misreads Latin text. For English screenshots, choose English in
  Settings → History → Text in images.
- **Very short search terms.** Terms of one or two characters match titles and previews rather
  than the full text, because the full-text index works on trigrams.
- **Built-in `Shift + Insert` paste** applies only to mintty and PuTTY. For other terminals,
  set a per-app paste shortcut in Settings → Window and pasting.
- **No scrolling capture, no GIF and no cloud upload.** A screen recording can't be trimmed in Liqlip,
  and the mouse cursor isn't in screenshots. An area can't span two monitors.
- **Capture uses GDI.** On HDR displays and for DRM-protected video, parts of a shot may come
  out dark or black.

**On a Mac**

- **No Apple signature or notarization**, hence **Open Anyway** on the first launch and
  permissions that may have to be given again after an update.
- **Updates are not installed from the app.** Install a new `.dmg` from Releases.
- **Dictation runs on the CPU.**
- **A shortcut that another app already uses isn't reported:** macOS gives it to both.

## Contributing

Issues and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the dev setup,
the checks and the house rules. To report a vulnerability, see [SECURITY.md](SECURITY.md).

## License

[GPL-3.0-or-later](LICENSE) © 2026 prodbyEDDY. Versions up to 1.1.0 were released under MIT.

Third-party components keep their own licenses; see
[`public/licenses/THIRD-PARTY.txt`](public/licenses/THIRD-PARTY.txt). Icons are
[Heroicons](https://heroicons.com) (MIT).

[![As seen on Open Source Alternatives](site/media/badge-osa.svg)](https://www.opensourcealternatives.to)
