---
title: Liqlip vs Handy: two free, offline dictation apps
description: Handy and Liqlip are both free, open source and recognize speech on your computer. How they differ in live text, model size, languages, clipboard and Linux.
name: Liqlip and Handy
h1: Liqlip or Handy: which free dictation app to take
---

Handy and Liqlip have the same core: free, open source, no account, and your voice stays on your computer. Take Handy if you use Linux or want a tool that only does dictation. Take Liqlip if you want live text in Russian, Ukrainian or English from a 39 MB model, or clipboard history and screenshots in the same app. We make Liqlip.

## Side by side

| | Liqlip | Handy |
|---|---|---|
| Price | Free | Free |
| Source code | Open, GPL-3.0 | Open, MIT |
| Systems | Windows 10 and 11, macOS 14+ | Windows, Mac, Linux |
| Where speech is recognized | On your computer | On your computer |
| Text while you speak | Yes, with streaming models | Yes, with streaming models |
| Smallest model with live text | 39 MB: Russian, English, Ukrainian | About 31 MB: English only |
| Audio and video files to text | Yes, with SRT subtitles | Yes |
| AI clean-up | With your own key: Claude, OpenAI, Gemini, DeepSeek or OpenRouter | With a cloud provider or a local model |
| Clipboard history with search | Built in | No |
| Screenshots with annotation | Built in | No |
| Age | First release in November 2026 | Mature, with a large community |

Handy's column comes from its [repository](https://github.com/cjpais/Handy), its [model list](https://handy.computer/docs/models) and the [notes of version 0.10.3](https://github.com/cjpais/Handy/releases), read on 25 December 2026. We have not run the two side by side, so there are no speed or accuracy claims here.

## Live text on a small model

Both apps can show words while you speak, if the model can stream. The difference is what is on the list. Handy's small streaming models, Moonshine, know English. Liqlip starts with [TinyASR](page:tinyasr), which writes Russian, English and Ukrainian from one 39 MB file and takes about 90 MB of memory while you dictate. Other TinyASR models of the same size cover Spanish, French, German, Polish, Turkish, Chinese, Japanese and more.

If you prefer a big model, both apps have Parakeet and Whisper.

## One app or three

Handy says it plainly: one tool, one job. Liqlip keeps what you dictate in the same history as what you copy and what you capture, and one search finds all of it. If you already have a clipboard manager and a screenshot tool you like, that is no reason to switch.

## Where Handy is better

- **Linux.** Handy runs there, Liqlip does not.
- **Maturity.** Handy has been used by far more people and has fixes from many contributors. Liqlip is young.
- **Local AI clean-up.** Handy can send the text to a model on your own computer. Liqlip only works with cloud services, through your own key.
- **License.** MIT lets you reuse the code in a closed product, GPL-3.0 does not.

## Questions

### Is Liqlip a fork of Handy?

No. The two were written separately, although both use Tauri and Rust.

### Can I have both installed?

Yes. Give them different keys, otherwise both start to listen at once.

### Which one is better for Russian?

Both have GigaAM, a strong model for Russian. Liqlip also shows Russian text live from a 39 MB model that needs no graphics card.
