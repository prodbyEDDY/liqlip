# Test media

Two seconds of a 440 Hz tone (and a black 32 × 32 picture) in the formats people have, made with
ffmpeg: `ffmpeg -f lavfi -i sine=frequency=440:duration=2 -f lavfi -i color=black:size=32x32:rate=2:duration=2 …`.
`mute.mp4` has no sound track. Read by `src/transcribe/mod.rs`.
