---
title: Transcribe audio and video to text offline on Windows and Mac
description: Turn MP4, MP3, M4A or OGG files into text or SRT subtitles on your own PC or Mac. No upload, no minute limit. How to do it in Liqlip and when to take Vibe.
name: Audio and video to text
h1: Audio and video to text, without uploading
---

Liqlip turns recordings into text on your own computer: free, without a minute limit and without sending the file anywhere. Drop in a video, a lecture or a voice message, and take the text or SRT subtitles.

![The Transcribe files page in Liqlip with the text of a finished recording](media:transcribe)

## How to do it

- [Install Liqlip](https://github.com/prodbyEDDY/liqlip/releases/latest).
- The first speech model downloads by itself. It is [39 MB](page:tinyasr) and is enough for clear speech in English, Russian or Ukrainian. For a noisy recording or another language, take a larger one in Settings.
- Open Settings, then Transcribe files, and drop your files there. Several at once is fine.
- Copy the text, save it with timecodes or take the SRT file.

After the model is downloaded, the internet is no longer needed.

## Which files it reads

- **Video:** MP4, MOV, MKV, WebM, 3GP. Only the first audio track is used.
- **Audio:** MP3, M4A, OGG and Opus, FLAC, WAV, AIFF.
- **Older formats:** WMA, WMV and AVI on Windows, with the codecs Windows has.

## Liqlip or Vibe

[Vibe](https://github.com/thewh1teagle/vibe) is another free, open source app that works offline, and transcribing files is all it is about.

| | Liqlip | Vibe |
|---|---|---|
| Price | Free | Free |
| Open source | GPL-3.0 | MIT |
| Systems | Windows, macOS | Windows, macOS, Linux |
| Tells speakers apart | No | Yes |
| Takes a link to a video | No | Yes |
| Saves | Text, SRT | Text, SRT, VTT, DOCX, PDF and more |
| Also has | Dictation, clipboard history, screenshots, screen recording on Windows | Recording from the microphone and the system |

**Take Vibe if** you transcribe interviews and need to know who said what. **Take Liqlip if** you need a transcript now and then, and dictation every day.

Facts about Vibe are from [a review of 22 November 2026](https://kod.ru/vibe-rasshifrovka-audio-offline).

## Questions

### Is there a limit on length?

No. The file is read piece by piece, so a long video does not fill the memory. How long it takes depends on your processor and the model.

### How do I turn a Telegram or WhatsApp voice message into text?

Save it as a file and drop it on the page. Telegram voice messages are OGG files, and Liqlip reads them.

### Are the texts kept?

Only until you quit Liqlip, unless you save them. A transcript of a call does not end up in your clipboard history by itself.

### Does it tell speakers apart?

No. If you need that, take Vibe.
