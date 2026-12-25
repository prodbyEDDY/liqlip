---
title: Open source Spokenly alternative for Windows: Liqlip
description: Liqlip and Spokenly both dictate with local models for free. Liqlip is open source, starts with a 40 MB model and adds clipboard history and screenshots.
name: Spokenly alternative
h1: An open source alternative to Spokenly for Windows
---

Both apps let you dictate on Windows with local models for free, so price alone will not decide it. Choose Liqlip if you want open source code, a 40 MB model instead of one of several hundred, and a clipboard manager with screenshots in the same app. Choose Spokenly if you also dictate on a phone or on Linux.

## Side by side

| | Liqlip | Spokenly |
|---|---|---|
| Price | Free, nothing to buy | Free with local models. Local+ is $39 once, Pro is $12 a month paid yearly |
| Word limit | None | None on local models |
| Local models | More than 80: TinyASR, Parakeet, GigaAM, Whisper, SenseVoice and others | Whisper and Parakeet |
| Smallest model for English | Under 40 MB | Not stated |
| Cloud transcription | None, on purpose | Yes: in Pro, or with your own API keys |
| AI clean-up | Claude, with your own key | In Pro, or with your own keys |
| Source code | Open, GPL-3.0 | Not stated |
| Clipboard history and screenshots | Built in | No |
| Systems | Windows 10 and 11, macOS 14+ from the next release | Windows, Mac, Linux, iOS, Android |

Spokenly's figures come from its [pricing page](https://spokenly.app/pricing), read on 24 December 2026.

## Small models are the difference

Parakeet is an excellent model and Liqlip has it too. It is also a download of about 670 MB, and in our test it held about 1 GB of memory while running.

Liqlip offers [TinyASR](page:tinyasr) first: 39 MB on disk, about 90 MB in memory, and the text appears while you talk. On a laptop with 8 GB of RAM, a browser and an editor open, you notice that. In Russian it made as many mistakes as Parakeet Ultra in our test. In English the big model was better, 4.9 % against 6.4 %.

## One app instead of three

Dictated text lands in the same history as everything you copy. You can find yesterday's dictation by a word from it, paste it again, or put it next to a screenshot. The shelf opens with `Alt + V`, screenshots with `PrtSc`.

## Where Spokenly is better

- **More systems.** It runs on Linux, iPhone and Android too, and can send dictation from a phone to a computer.
- **Cloud models.** If you want them, they are there. Liqlip has none.
- **File transcription.** Spokenly turns recordings into text. Liqlip only does live dictation.

## Questions

### Is Spokenly free?

Yes, with local models and with your own API keys. You pay for managed cloud models and hosted AI clean-up in Pro, and for extras in Local+.

### Is Liqlip open source?

Yes, under GPL-3.0. The whole app is [on GitHub](https://github.com/prodbyEDDY/liqlip).

### Can I use Parakeet in Liqlip?

Yes. Parakeet V2, V3 and Ultra are in the model list, and they can run on any DirectX 12 graphics card.
