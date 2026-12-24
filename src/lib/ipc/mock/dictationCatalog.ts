// Mock speech-model catalog (dictation settings UI): 46 believable entries so the model list is
// built and measured at its real size. Sizes, ratings and notes are for the preview only — the
// real catalog is `src-tauri/src/dictation/engine/catalog.rs`.
import type { SttFamily, SttModel } from "../types";

const EU25 = ["en", "ru", "de", "fr", "es", "it", "pt", "pl", "uk", "nl", "cs", "sk", "sl", "hr", "bg", "ro", "hu", "el", "da", "sv", "fi", "et", "lv", "lt", "mt"];
const WHISPER = ["en", "ru", "de", "fr", "es", "it", "pt", "pl", "uk", "nl", "tr", "ja", "ko", "zh", "ar", "hi"];

/** Flags: s — streaming, g — runs on the video card, p — punctuation, r — recommended. */
type Entry = [
  id: string,
  name: string,
  family: SttFamily,
  languages: string[],
  count: number,
  mb: number,
  flags: string,
  accuracy: number,
  speed: number,
  license: string,
  source: string,
  noteEn: string,
  noteRu: string,
];

const ENTRIES: Entry[] = [
  ["parakeet-ultra", "Parakeet Ultra", "parakeet", EU25, 25, 1310, "gpr", 5, 5, "CC-BY-4.0", "nvidia/parakeet-ultra", "The best all-rounder: fast, precise, with punctuation.", "Лучшая на каждый день: быстрая, точная, сама ставит знаки."],
  ["parakeet-tdt-0.6b-v3", "Parakeet V3", "parakeet", EU25, 25, 670, "gpr", 5, 5, "CC-BY-4.0", "nvidia/parakeet-tdt-0.6b-v3", "Twice as small as Ultra and almost as accurate.", "Вдвое меньше Ultra и почти такая же точная."],
  ["gigaam-v3-e2e-rnnt", "GigaAM v3", "gigaam", ["ru"], 1, 262, "gpr", 5, 5, "MIT", "ai-sage/GigaAM-v3", "The most accurate for Russian, with punctuation.", "Самая точная для русского языка, со знаками препинания."],
  ["whisper-large-v3-turbo", "Whisper Large V3 Turbo", "whisper", WHISPER, 99, 1040, "gpr", 5, 3, "MIT", "openai/whisper-large-v3-turbo", "Almost any language in the world.", "Почти любой язык мира."],
  ["tinyasr-en-ru-uk", "TinyASR Russian, English, Ukrainian", "tinyasr", ["ru", "en", "uk"], 3, 37, "spr", 4, 5, "GPL-3.0-or-later", "TelegramMessenger/TinyASR", "The lightest one: 40 MB. Words appear as you speak, with punctuation. Russian, English and Ukrainian, even in turns.", "Самая лёгкая: 40 МБ. Слова появляются на лету, со знаками препинания. Русский, английский, украинский, можно вперемешку."],
  ["parakeet-tdt-0.6b-v2", "Parakeet V2", "parakeet", ["en"], 1, 660, "gp", 5, 5, "CC-BY-4.0", "nvidia/parakeet-tdt-0.6b-v2", "English only, very accurate.", "Только английский, очень точная."],
  ["parakeet-ctc-0.6b", "Parakeet CTC 0.6B", "parakeet", ["en"], 1, 640, "g", 4, 5, "CC-BY-4.0", "nvidia/parakeet-ctc-0.6b", "A simpler decoder: a little faster, no punctuation.", "Проще устроена: чуть быстрее, без знаков препинания."],
  ["parakeet-tdt-ctc-110m", "Parakeet 110M", "parakeet", ["en"], 1, 126, "p", 3, 5, "CC-BY-4.0", "nvidia/parakeet-tdt_ctc-110m", "Tiny and quick, for older laptops.", "Маленькая и шустрая, для старых ноутбуков."],
  ["parakeet-ja-0.6b", "Parakeet Japanese", "parakeet", ["ja"], 1, 640, "gp", 4, 5, "CC-BY-4.0", "nvidia/parakeet-tdt_ctc-0.6b-ja", "Japanese, with punctuation.", "Японский язык, со знаками препинания."],
  ["parakeet-unified-en", "Parakeet Unified Streaming", "parakeet", ["en"], 1, 650, "sgp", 4, 5, "CC-BY-4.0", "nvidia/parakeet-unified-en-0.6b", "Words appear as you speak, English.", "Слова появляются сразу, английский язык."],
  ["gigaam-v3-ctc", "GigaAM v3 CTC", "gigaam", ["ru"], 1, 225, "g", 5, 5, "MIT", "ai-sage/GigaAM-v3-ctc", "Russian at top speed, lower case without punctuation.", "Русский на максимальной скорости, без заглавных и знаков."],
  ["gigaam-v2-rnnt", "GigaAM v2", "gigaam", ["ru"], 1, 240, "g", 4, 5, "MIT", "ai-sage/GigaAM-v2", "The previous GigaAM for Russian.", "Предыдущая GigaAM для русского языка."],
  ["gigaam-v2-ctc", "GigaAM v2 CTC", "gigaam", ["ru"], 1, 226, "g", 4, 5, "MIT", "ai-sage/GigaAM-v2-ctc", "The lightest GigaAM.", "Самая лёгкая GigaAM."],
  ["gigaam-multilingual", "GigaAM Multilingual", "gigaam", ["ru", "kk", "uz", "ky", "en"], 5, 480, "gp", 4, 4, "MIT", "ai-sage/GigaAM-Multilingual", "Russian and the languages of Central Asia.", "Русский и языки Средней Азии."],
  ["nemotron-streaming-en", "Nemotron Streaming", "nemotron", ["en"], 1, 640, "sp", 4, 4, "NVIDIA Open Model", "nvidia/nemotron-speech-streaming-en-0.6b", "Live text with punctuation, English.", "Живой текст со знаками препинания, английский."],
  ["nemotron-streaming-multi", "Nemotron 3.5 Streaming", "nemotron", ["en", "ru", "de", "fr", "es", "it", "pt", "ja", "ko", "zh"], 40, 690, "spr", 4, 4, "NVIDIA Open Model", "nvidia/nemotron-3.5-asr-streaming", "Words appear while you speak, in 40 languages.", "Слова появляются, пока вы говорите. 40 языков."],
  ["whisper-large-v3", "Whisper Large V3", "whisper", WHISPER, 99, 1780, "gp", 5, 1, "MIT", "openai/whisper-large-v3", "The largest Whisper: accurate and slow.", "Самая большая Whisper: точная и медленная."],
  ["whisper-large-v2", "Whisper Large V2", "whisper", WHISPER, 99, 1780, "gp", 4, 1, "MIT", "openai/whisper-large-v2", "Sometimes steadier than V3 on noisy speech.", "На шумной речи бывает устойчивее, чем V3."],
  ["whisper-medium", "Whisper Medium", "whisper", WHISPER, 99, 946, "gp", 4, 2, "MIT", "openai/whisper-medium", "A compromise between size and accuracy.", "Компромисс между размером и точностью."],
  ["whisper-medium-en", "Whisper Medium English", "whisper", ["en"], 1, 946, "gp", 4, 2, "MIT", "openai/whisper-medium.en", "Medium, tuned for English.", "Medium, настроенная на английский."],
  ["whisper-small", "Whisper Small", "whisper", WHISPER, 99, 375, "p", 3, 3, "MIT", "openai/whisper-small", "Many languages in a modest size.", "Много языков при скромном размере."],
  ["whisper-small-en", "Whisper Small English", "whisper", ["en"], 1, 375, "p", 3, 3, "MIT", "openai/whisper-small.en", "Small, tuned for English.", "Small, настроенная на английский."],
  ["whisper-base", "Whisper Base", "whisper", WHISPER, 99, 160, "p", 2, 4, "MIT", "openai/whisper-base", "For short phrases on weak computers.", "Для коротких фраз на слабых компьютерах."],
  ["whisper-tiny", "Whisper Tiny", "whisper", WHISPER, 99, 103, "p", 1, 5, "MIT", "openai/whisper-tiny", "The smallest one: to try things out.", "Самая маленькая: просто попробовать."],
  ["distil-large-v3.5", "Distil-Whisper Large V3.5", "whisper", ["en"], 1, 990, "gp", 4, 3, "MIT", "distil-whisper/distil-large-v3.5", "Faster than Large, English only.", "Быстрее Large, только английский."],
  ["whisper-podlodka-turbo", "Whisper Podlodka Turbo", "whisper", ["ru"], 1, 1040, "gp", 5, 3, "Apache-2.0", "bond005/whisper-podlodka-turbo", "Whisper tuned on Russian podcasts.", "Whisper, дообученная на русских подкастах."],
  ["canary-1b-v2", "Canary 1B V2", "canary", EU25, 25, 1030, "gp", 5, 3, "CC-BY-4.0", "nvidia/canary-1b-v2", "Accurate, waits for the whole phrase.", "Точная, ждёт фразу целиком."],
  ["canary-180m-flash", "Canary 180M Flash", "canary", ["en", "es", "de", "fr"], 4, 207, "p", 4, 4, "CC-BY-4.0", "nvidia/canary-180m-flash", "Four languages, small and quick.", "Четыре языка, маленькая и быстрая."],
  ["sensevoice-small", "SenseVoice Small", "sensevoice", ["zh", "en", "ja", "ko", "yue"], 5, 239, "p", 4, 5, "FunASR", "FunAudioLLM/SenseVoiceSmall", "The languages of East Asia, very fast.", "Языки Восточной Азии, очень быстрая."],
  ["sensevoice-2025", "SenseVoice 2025", "sensevoice", ["zh", "en", "ja", "ko", "yue"], 5, 241, "p", 4, 5, "FunASR", "FunAudioLLM/SenseVoice-2025", "An updated SenseVoice, better Cantonese.", "Обновлённая SenseVoice, лучше понимает кантонский."],
  ["moonshine-tiny", "Moonshine Tiny", "moonshine", ["en"], 1, 45, "p", 2, 5, "MIT", "UsefulSensors/moonshine-tiny", "Instant answers, 45 MB.", "Мгновенный ответ, всего 45 МБ."],
  ["moonshine-base", "Moonshine Base", "moonshine", ["en"], 1, 130, "p", 3, 5, "MIT", "UsefulSensors/moonshine-base", "Short English phrases without delay.", "Короткие английские фразы без задержки."],
  ["moonshine-medium-stream", "Moonshine Medium Streaming", "moonshine", ["en"], 1, 280, "sp", 4, 4, "MIT", "UsefulSensors/moonshine-medium-streaming", "Live English text in a small size.", "Живой английский текст при малом размере."],
  ["zipformer-ru", "Zipformer Russian", "zipformer", ["ru"], 1, 68, "", 3, 5, "Apache-2.0", "k2-fsa/zipformer-ru-2025", "Very light Russian, no punctuation.", "Очень лёгкая, русский без знаков препинания."],
  ["zipformer-ru-stream", "Zipformer Russian Streaming", "zipformer", ["ru"], 1, 72, "s", 3, 5, "Apache-2.0", "k2-fsa/streaming-zipformer-ru-vosk", "Live Russian text on any computer.", "Живой русский текст на любом компьютере."],
  ["zipformer-en-stream", "Zipformer English Streaming", "zipformer", ["en"], 1, 70, "s", 3, 5, "Apache-2.0", "k2-fsa/streaming-zipformer-en", "Live English text on any computer.", "Живой английский текст на любом компьютере."],
  ["zipformer-gigaspeech", "Zipformer GigaSpeech", "zipformer", ["en"], 1, 72, "", 3, 5, "Apache-2.0", "k2-fsa/zipformer-gigaspeech", "Trained on podcasts and videos.", "Обучена на подкастах и видео."],
  ["zipformer-multi-stream", "Zipformer 8 Languages", "zipformer", ["en", "ru", "zh", "ja", "ar", "th", "vi", "id"], 8, 250, "s", 3, 4, "Apache-2.0", "k2-fsa/streaming-zipformer-8-lang", "Live text in eight languages.", "Живой текст на восьми языках."],
  ["fastconformer-ru", "FastConformer Russian", "fastconformer", ["ru"], 1, 130, "p", 4, 5, "CC-BY-4.0", "nvidia/stt_ru_fastconformer_hybrid_large_pc", "Light Russian with punctuation.", "Лёгкая модель для русского, ставит знаки."],
  ["fastconformer-uk", "FastConformer Ukrainian", "fastconformer", ["uk"], 1, 130, "p", 4, 5, "CC-BY-4.0", "nvidia/stt_uk_fastconformer_hybrid_large_pc", "Ukrainian with punctuation.", "Украинский язык, со знаками препинания."],
  ["fastconformer-en-stream", "FastConformer Streaming 80 ms", "fastconformer", ["en"], 1, 132, "s", 3, 5, "CC-BY-4.0", "nvidia/stt_en_fastconformer_streaming_80ms", "The lowest latency of all streaming models.", "Самая маленькая задержка среди потоковых."],
  ["qwen3-asr-0.6b", "Qwen3-ASR 0.6B", "qwen", ["zh", "en", "ru", "ja", "ko", "de", "fr", "es"], 30, 980, "p", 5, 2, "Apache-2.0", "Qwen/Qwen3-ASR-0.6B", "Handles names, accents and mixed languages.", "Хорошо понимает имена, акценты и смесь языков."],
  ["qwen3-asr-1.7b", "Qwen3-ASR 1.7B", "qwen", ["zh", "en", "ru", "ja", "ko", "de", "fr", "es"], 30, 2450, "p", 5, 1, "Apache-2.0", "Qwen/Qwen3-ASR-1.7B", "The biggest and most demanding one.", "Самая большая и требовательная."],
  ["cohere-transcribe", "Cohere Transcribe", "cohere", ["en", "fr", "de", "es", "it", "pt", "ja", "ko", "zh", "ar"], 14, 2100, "p", 5, 1, "Apache-2.0", "CohereLabs/cohere-transcribe", "Top accuracy, needs a powerful processor.", "Высшая точность, нужен мощный процессор."],
  ["omnilingual-300m", "Omnilingual 300M", "other", ["en", "ru", "tt", "ba", "ka", "hy", "az", "be"], 1600, 348, "", 3, 3, "Apache-2.0", "facebook/omniASR-CTC-300M", "1,600 languages, rare ones included.", "1600 языков, включая самые редкие."],
  ["paraformer-zh", "Paraformer Chinese", "other", ["zh", "en"], 2, 227, "", 4, 5, "FunASR", "funasr/paraformer-zh", "Chinese with English words.", "Китайский с английскими словами."],
];

export function mockCatalog(): SttModel[] {
  return ENTRIES.map(([id, name, family, languages, languageCount, mb, flags, accuracy, speed, license, source, noteEn, noteRu]) => ({
    id,
    name,
    family,
    languages,
    languageCount,
    sizeBytes: mb * 1024 * 1024,
    streaming: flags.includes("s"),
    punctuation: flags.includes("p"),
    gpu: flags.includes("g"),
    recommended: flags.includes("r"),
    accuracy,
    speed,
    license,
    sourceUrl: `https://huggingface.co/${source}`,
    noteEn,
    noteRu,
    state: "none",
    receivedBytes: 0,
    bytesPerSec: 0,
    error: null,
    reused: false,
  }));
}
