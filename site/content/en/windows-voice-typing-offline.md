---
title: Win + H not working? Windows voice typing with no internet
description: Why Windows voice typing (Win + H) stops working, how to fix it in a few minutes, and how to dictate on Windows 10 and 11 with no internet connection at all.
name: Win + H without internet
h1: Win + H is not working: fixes and an offline way
---

The usual reason is the connection: Windows voice typing (`Win + H`) [needs the internet](https://support.microsoft.com/en-us/accessibility/windows/use-voice-typing-to-talk-instead-of-type-on-your-pc), because the speech is recognized online. Without a network it can't work. To dictate offline you need an app with its own speech model, such as Liqlip.

## What to check first

- **The cursor.** Click into a text field, then press `Win + H`. Try it in Notepad.
- **The internet.** A VPN or a hotel Wi-Fi page can block recognition.
- **The microphone.** Settings, Privacy & security, Microphone: access should be on, for desktop apps too.
- **The right device.** Settings, System, Sound, Input: speak and see whether the level moves.
- **Online speech recognition.** Settings, Privacy & security, Speech. On a work PC the administrator may have turned it off.
- **The language.** Press `Win + Space` and choose the one you speak. Russian is supported, Ukrainian is not on Microsoft's list.

If there are no commas in the text, that is a setting: the gear in the voice typing window has Automatic punctuation.

## How to dictate without internet

- [Install Liqlip](https://github.com/prodbyEDDY/liqlip/releases/latest). It is free and needs no administrator rights.
- Turn dictation on and download a model. The first one is [39 MB](page:tinyasr) and knows English, Russian and Ukrainian.
- Put the cursor in any field, hold the right `Alt` and talk.

From then on the network is not needed, and your voice does not leave the PC.

## Win + H next to Liqlip

| | Win + H | Liqlip |
|---|---|---|
| Price | Free | Free |
| Has to be installed | No | Yes, plus a model from 33 MB |
| Works offline | No | Yes |
| Speech is recognized | Online | On your PC |
| Your own words and names | Not mentioned | Vocabulary and replacements |
| Ukrainian | No | Yes |

**Stay with Win + H if** it works for you and you dictate now and then. There is nothing to install. Other offline apps are in [our comparison](page:free-dictation-windows).

## Questions

### Does Win + H work without internet?

No. Microsoft says voice typing uses online speech recognition and needs a connection.

### Does offline dictation need a powerful PC?

No. The smallest model in Liqlip uses about 0.6 of one processor core and about 90 MB of memory, with no graphics card. We measured that on a Core i7-14700KF, so an old laptop will be busier.

### Can I use both?

Yes. Win + H and the right Alt do not get in each other's way.
