---
title: TinyASR: a 40 MB speech recognition model on Windows
description: TinyASR recognizes speech live on a CPU from a 39 MB download. Accuracy, memory and speed next to Parakeet Ultra, and how to use it for dictation on Windows.
name: The 40 MB model
h1: TinyASR: speech recognition in 40 MB
---

TinyASR is a family of very small open source speech models that write text while you speak. Liqlip uses it as the first model for dictation on Windows. The one for Russian, English and Ukrainian is a 39 MB download, needs no graphics card, and in our test made as few mistakes in Russian as a model 17 times its size.

## Next to a big model

Both ran inside Liqlip on the same processor.

| | TinyASR en-ru-uk | Parakeet Ultra int8 |
|---|---|---|
| Download | 39 MB | 668 MB |
| Memory | About 90 MB | About 1 GB |
| Wrong words, Russian | 6.4 % | 6.4 % |
| Wrong words, English | 6.4 % | 4.9 % |
| 321 seconds of recordings, start to finish | 12.3 s | 16.9 s |
| Processor during live dictation | About 0.6 of a core | About 5.5 cores |
| How often live text updates | Every 0.13 to 0.17 s | 19 to 31 times in 14 to 19 s |
| Text ready when you finish with a pause | 28 to 60 ms | 0 to 197 ms |
| Text ready when you let go right after a word | 71 to 142 ms | 395 to 623 ms |

How we measured: 24 December 2026, Core i7-14700KF, Windows 11, 4 threads, 30 recordings from the FLEURS test set, 15 in Russian and 15 in English. That is a small sample, good for a comparison and not for a record. In live mode TinyASR got 5.1 % of Russian and 7.4 % of English words wrong. The full notes are [in the repository](https://github.com/prodbyEDDY/liqlip/blob/main/docs/dictation.md) (in Russian).

## What the authors measured

On the whole FLEURS test set the authors of TinyASR publish these error rates. Lower is better.

| Language | TinyASR | Google ML Kit | Apple Speech | Apple Dictation |
|---|---|---|---|---|
| Russian | 5.1 % | 11.6 % | no data | 10.8 % |
| English | 7.8 % | 11.6 % | 7.4 % | 12.1 % |
| Ukrainian | 6.5 % | no data | no data | 12.9 % |
| Spanish | 5.7 % | 7.4 % | 4.9 % | 7.6 % |
| French | 8.8 % | 19.2 % | 7.1 % | 16.3 % |
| German | 7.7 % | 13.6 % | 6.8 % | 13.7 % |
| Polish | 7.0 % | 11.9 % | no data | 12.8 % |
| Turkish | 7.5 % | 10.8 % | no data | 12.7 % |

Source: [the TinyASR repository](https://github.com/dkaraush/tinyasr), read on 24 December 2026.

## 40 MB on disk or in memory?

Both, nearly. The files are 39 MB (the app shows 37, because Windows counts in units of 1,024). The authors give 40 to 46 MB of memory for a loaded model, since the weights stay compressed to 4 bits. Live dictation also needs voice detection, language detection and room for the audio. With all of that we measured about 90 MB.

## What it is good at, and what it is not

- **Good:** messages, notes, prompts, comments, documents. Punctuation and capitals are there. English terms inside Russian speech come out right, such as GitHub or Docker.
- **Good:** old and light laptops. On a processor without AVX2 it stays just as live.
- **Weaker:** the first word may take half a second to show up, and a very short word can be missed.
- **Weaker:** English dictation where every word counts. Parakeet Ultra is more accurate, and it is one click away.

## How to use it on Windows

- [Download Liqlip](https://github.com/prodbyEDDY/liqlip/releases/latest) and run the installer. No administrator rights are needed.
- In the first-run steps turn on dictation and press Download next to TinyASR.
- Put the cursor in any text field, hold the right `Alt` and talk.

## Questions

### Which languages does TinyASR know?

Its authors list 75 languages and script variants. Liqlip has 37 TinyASR models: Spanish with Portuguese, Italian and English, French with German, Polish with Czech and Slovak, Turkish, Arabic, Chinese, Japanese, Korean, Hindi and more. Each is 33 to 45 MB.

### Who made TinyASR?

The library is by a developer at Telegram, and the models are published under the TelegramMessenger account on Hugging Face. The code and the models are under GPL-3.0. Liqlip is a separate project and has no tie to Telegram.

### Is a 40 MB model better than Whisper?

It is smaller and faster, and shows text while you speak. Whisper Large v3 knows more languages but takes 1.8 GB and is slower than speech on our processor.
