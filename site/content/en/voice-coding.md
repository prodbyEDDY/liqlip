---
title: Dictate prompts to Claude Code and Cursor, locally and free
description: How to speak prompts into Claude Code, Cursor or any terminal on Windows with local speech recognition. How it differs from the built-in /voice of Claude Code.
name: Dictating prompts
h1: Speak your prompts to Claude Code and Cursor
---

A detailed prompt is quicker to say than to type. Liqlip puts what you say into any field at the cursor: a terminal with Claude Code, the chat in Cursor, a comment in VS Code. Speech is recognized on your PC, for free.

## How to set it up

- [Install Liqlip](https://github.com/prodbyEDDY/liqlip/releases/latest). Dictation is on, and the [39 MB model](page:tinyasr) downloads by itself.
- Click into the prompt field, hold the right `Alt` and talk. Let go, and the text is there.
- To send without the keyboard, turn on Voice commands in Settings. Then a short pause and "press enter" at the end send the prompt.

If a terminal needs another paste shortcut, such as `Ctrl + Shift + V`, set it for that app in Settings.

## So that it knows your terms

- **Vocabulary.** Add names of libraries, services and your own projects.
- **Replacements.** What you say on the left, what should be written on the right.
- **A list from an AI chat.** Save the sample file, ask a chat to fill it with the terms of your project and import it.
- **AI cleanup, if you want it.** With your own key for Claude, OpenAI, Gemini, DeepSeek or OpenRouter it returns product names to their proper spelling. Then the text, but not the audio, goes to that service.
- **Changes by voice.** Select a part of the prompt, hold the right `Ctrl` and say what to change. It uses the same key.

## Claude Code already has /voice. Why Liqlip?

You may not need it. The facts about `/voice` are from [its documentation](https://code.claude.com/docs/en/voice-dictation).

| | /voice in Claude Code | Liqlip |
|---|---|---|
| Where it works | Claude Code | Any app |
| Speech is recognized | On Anthropic's servers | On your PC |
| Needs | A Claude.ai account | Nothing |
| Claude Code over SSH | No | Yes, the text is pasted into your terminal window |
| Knows coding terms | Tuned for them, plus the project and branch names | Your vocabulary |
| Languages | 20 | 3 in the first model, up to 99 with others |

**Take /voice if** you only talk to Claude Code and the cloud is fine: it is ready to go and knows the words of your project. **Take Liqlip if** you switch between several tools, work over SSH or don't want to send your voice anywhere.

## Questions

### Can I mix languages in one prompt?

Yes. The first model writes English terms inside Russian speech, for example GitHub or Docker, and picks the language for every phrase.

### Will it send an unfinished prompt?

No. Unless you say "press enter" at the very end, with voice commands on, the text only appears in the field, and you can edit it before sending.

### Does it work in a terminal opened as administrator?

Not directly: Windows does not let an ordinary app type there. Liqlip leaves the text on the clipboard, and you paste it yourself.
