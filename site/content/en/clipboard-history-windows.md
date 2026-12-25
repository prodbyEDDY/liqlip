---
title: Clipboard history on Windows beyond the 25 items of Win + V
description: Win + V keeps 25 items and forgets them after a restart. How to turn it on, what its limits are, and free ways to keep a longer clipboard history on your PC.
name: Clipboard history on Windows
h1: Clipboard history on Windows: more than 25 items
---

Windows has its own clipboard history: press `Win + V` and turn it on. It keeps 25 items and clears them when you restart. If that is not enough, a free clipboard manager such as Liqlip or Ditto keeps thousands and lets you search them.

![Clipboard history in Liqlip: cards with text, pictures, colors and links](media:picker-large)

## What Win + V can do

[Microsoft lists these limits](https://support.microsoft.com/en-us/windows/apps/using-the-clipboard):

- **25 items.** The oldest one goes when a new one comes, unless you pinned it.
- **4 MB for one item.** A large screenshot may not fit.
- **Text, HTML and bitmap images.** Copied files are not on the list.
- **Until a restart.** Only pinned items stay.

It does one thing Liqlip can't: with a Microsoft account it syncs the copied text between your PCs.

## The same in Liqlip

| | Win + V | Liqlip |
|---|---|---|
| Items | 25 | 5,000 by default, or no limit |
| After a restart | Only pinned ones | Everything stays |
| How long | Until a restart | A month by default, up to forever |
| Kinds | Text, HTML, images | Also files, links, code and colors |
| Text inside images | Not mentioned | Found by search |
| Sync between PCs | Yes | No |

Press `Alt + V`, start typing what you remember and press `Enter`. The item is pasted where you were working. `Win + V` keeps working next to it.

## Is it safe to keep everything you copy?

The history is a file on your computer and is not sent anywhere. Liqlip skips what password managers such as KeePass, Bitwarden and 1Password mark as secret, as well as card numbers and access keys. You can exclude any app, pause recording or delete the last few minutes. The history file itself is not encrypted, so lock your PC as usual.

## Liqlip or Ditto

[Ditto](https://github.com/sabrogden/Ditto) is a long-standing open source clipboard manager, also free and local. **Take Ditto if** you want a clipboard manager and nothing else. **Take Liqlip if** you want to see your pictures and links as cards, and would like [dictation and screenshots](page:features) in the same app.

## Questions

### How do I turn on clipboard history in Windows 11?

Press Win + V and choose Turn on. The same switch is in Settings, System, Clipboard.

### Can I get back something I copied yesterday?

With Win + V, only if you have not restarted the PC and have copied fewer than 25 things since. A clipboard manager has to be running before you copy: it can't bring back what was there before it was installed.

### Can Win + V keep more than 25 items?

No, Microsoft gives 25 as the maximum. For more you need a separate app.
