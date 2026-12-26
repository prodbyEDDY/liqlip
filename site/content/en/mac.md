---
title: Liqlip for Mac: free offline dictation, clipboard, screenshots
description: Free, open source voice dictation, clipboard history and screenshots for macOS 14 and later. Downloads for Apple silicon and Intel, installation and permissions.
name: Liqlip for Mac
h1: Liqlip for Mac
---

The same app as on Windows: dictation without the cloud, clipboard history and screenshots, for free. It needs macOS 14 or later.

## Which file to take

Open the Apple menu, then About This Mac. If it says Chip: Apple M1 or newer, take Apple silicon. If it says Processor: Intel, take Intel.

## How to install it

- Open the `.dmg` and drag Liqlip to Applications.
- Open Liqlip. macOS blocks the first launch, because the app has no Apple certificate yet.
- Go to System Settings, Privacy & Security, and choose Open Anyway.
- Press `⌥ V`. Liqlip lives in the menu bar and has no Dock icon.

## What macOS asks permission for

| Permission | What it is for |
|---|---|
| Accessibility | To paste into other apps and to hear the dictation key |
| Microphone | Dictation |
| Screen Recording | Screenshots |

The Allow button in Liqlip opens the right page. All three are in System Settings, Privacy & Security. After an update macOS may ask again.

## The keys

| | Mac | Windows |
|---|---|---|
| Dictation | Right `⌥` | Right `Alt` |
| Changing selected text by voice | Right `⌘` | Right `Ctrl` |
| Clipboard history | `⌥ V` | `Alt + V` |
| Screenshot of a window or an area | `⌥ ⇧ 4` | `PrtSc` |
| Screenshot of the whole screen | `⌥ ⇧ 3` | `Ctrl + PrtSc` |

You can change them in Settings. `⌘ ⇧ 3` and `⌘ ⇧ 4` stay with macOS.

## How finished it is

The Mac version came out on 25 December 2026 and few people have used it yet. We test it on real Macs with both kinds of processor. Dictation is the least tested part: it was checked with recorded speech, not with many live microphones. If something breaks, [tell us on GitHub](https://github.com/prodbyEDDY/liqlip/issues).

Screen recording is only on Windows for now. Liqlip tells you when a new version is out, and you install the new `.dmg` over the old one.

## Questions

### Is Liqlip free on a Mac?

Yes. There is no paid plan, no trial and no account, the same as on Windows.

### Does dictation work offline on a Mac?

Yes. Once a speech model is downloaded, speech is recognized on the Mac itself.

### Why does macOS say it can't check the app?

Liqlip is not signed with a paid Apple certificate. The code is open, so you can read it or build the app yourself.
