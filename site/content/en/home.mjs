export default {
  title: "Liqlip: free offline voice dictation for Windows and Mac",
  description: "Free, open source alternative to Wispr Flow for Windows and Mac. Speech is recognized on your computer by a 40 MB model. No account, no word limit, no cloud.",
  h1: "Say it. It's written.",
  lead: "Free voice dictation for Windows and Mac. It runs on your computer, with no cloud and no subscription.",
  download: "Download for Windows",
  mac: "Download for Mac",
  dmg: { arm: "For Apple silicon", intel: "For Intel" },
  contact: "Contact the developers",
  chat: {
    name: "Kate",
    lines: [
      ["in", "So, are we going on Saturday?"],
      ["me", "Yes, we leave at nine. I'll bring the thermos and sandwiches."],
      ["in", "Great! What about the rain?"],
      ["me", "They promise sun, but take a jacket."],
    ],
    field: "Message",
  },
  how: "Hold the right <kbd data-mac='⌥'>Alt</kbd>, talk, let go. The text lands in any app, right at the cursor.",
  model: {
    h2: "40 MB instead of 668",
    lead: "That is the whole TinyASR model. In Russian it makes no more mistakes than a model 17 times its size, and an ordinary processor is enough.",
    more: "How we measured",
  },
  film: {
    name: "Dictation in Liqlip",
    alt: "A 20-second film: the Liqlip dictation capsule floats on water at sunset, the voice sends waves across it, and words appear in the capsule",
    sound: "With sound",
    mute: "Without sound",
  },
  clip: {
    h2: "Everything you copied",
    lead: "<kbd data-mac='⌥'>Alt</kbd> <kbd>V</kbd> opens your clipboard history. Start typing and it's found.",
    alt: "The Liqlip shelf over a letter: clipboard history with text, pictures, colors and files",
  },
  shots: {
    h2: "Screenshots, done on the spot",
    lead: "<kbd data-mac='⌥ ⇧ 4'>PrtSc</kbd> freezes the screen. Select, draw an arrow, press Enter.",
    alt: "A screenshot in Liqlip: a chart is selected, a red arrow points at it, the toolbar is below",
  },
  privacy: {
    h2: "Your voice never leaves your computer",
    lead: "There is nowhere to send it: Liqlip has no server and no accounts. The only thing we count is installs: one mark, with no ID. The code is open.",
    more: "Read the code",
  },
  compare: {
    h2: "What talking costs",
    lead: "Prices from the makers' sites, December 2026.",
    more: "Detailed comparisons:",
  },
  faq: {
    h2: "Questions",
    items: [
      ["Is there a free alternative to Wispr Flow for Windows and Mac?", "Yes. Liqlip is free and open source, has no word limit, and recognizes speech on your computer instead of in the cloud. It runs on Windows 10 and 11, and on macOS 14 and later."],
      ["Is Liqlip really free?", "Yes. No paid plan, no trial and no account. The only thing that can cost money is optional: clean-up by Claude with your own Anthropic key."],
      ["Does it work without the internet?", "Yes. After the model is downloaded, dictation, the clipboard and screenshots work offline."],
      ["Which languages can I dictate in?", "The first model covers Russian, English and Ukrainian. Other TinyASR models cover most European and many Asian languages, and Whisper models cover 99."],
      ["How much memory does it take?", "The TinyASR weights take 40 to 46 MB, and live dictation as a whole about 90 MB. Parakeet Ultra took about 1 GB in the same test."],
      ["Is there a Mac version?", "Yes, for macOS 14 and later, on Apple silicon and Intel. It has the same dictation, clipboard history and screenshots. It is new, so expect rough edges."],
    ],
  },
  end: "Say something",
};
