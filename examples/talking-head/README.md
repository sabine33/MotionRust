# Rigged Talking Head

A speaking character built entirely in MotionScript — no external art, no
pre-rendered frames.

## Render

```bash
# single preview frame
cargo run --release -- frame examples/talking-head/talking_head.yaml --time 3.0 --output /tmp/head.png

# full 20s video with the muxed voiceover
cargo run --release -- render examples/talking-head/talking_head.yaml \
  --timeline main --output artifacts/talking-head --mp4
```

`--mp4` is included by default (the `h264`/`video` features bundle the pure-Rust H.264 encoder; AV1 is opt-in via `--features av1`).

## Coordinate system

The `head` group sits at `(360, 300)` — the centre of the face. Every feature is
authored in that group's local space, where **y grows down**:

| local y | feature |
|---:|---|
| −190 | top of hair |
| −150 | eyebrows |
| −50 | eyes |
| +20 | nose tip |
| +92…+142 | mouth (upper lip / cavity / lower lip) |
| +165 | chin |

The character instance uses `scale: 1.0` deliberately: rig **meshes** are scaled
by the instance, while composition **objects** are not. Mixing those two scales
puts the mouth in a different space from the eyes, so keep both at 1.0 and
author real pixel sizes.

## How the mouth moves

1. `voiceover.wav` is decoded to mono PCM and analysed into a per-frame track
   (`mouth_open`, `mouth_wide`, `mouth_round`, `energy`) — see `src/lipsync.rs`.
2. `lip_sync:` on the character instance samples that track every frame and
   overrides the rig's expression channels.
3. Each mouth mesh declares `deform:` offsets per channel, so the derived
   `mouth_open` value pushes its lower vertices apart.

Nothing about the mouth is keyframed by hand: change the audio and the
performance follows.

## Structure

| Feature | Where |
|---|---|
| Parent-child hierarchy (head carries every feature) | `head` group + `parent: head` |
| Skinned mesh mouth driven by expression channels | `lip_upper`, `mouth_cavity`, `lip_lower` |
| Automatic lip-sync from the voiceover | `characters[].lip_sync` |
| Audio-reactive eyebrows (`audio.energy`) | `brow_l`, `brow_r` |
| Per-object rim light + ambient fade | `face` effects |
| Real bezier face/hair silhouettes | `face`, `hair_back` paths |
| Timed subtitle lines | `sub1`…`sub4` opacity expressions |

## Tuning

- `lip_sync.gain` — overall mouth movement strength (default `1.0`).
- `lip_sync.offset_seconds` — nudge the mouth earlier/later against the audio.
- `lip_sync.duration_seconds` — how much audio to analyse (`0` = whole file).
- `mesh.deform[].offsets` — `[vertex_index, dx, dy]` per unit of channel value.
