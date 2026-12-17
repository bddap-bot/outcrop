# How much is a hole worth?

[Watch the narrated first half](../docs/explainer-part1.mp4) · [Read the script and shot list](script.md)

`explainer-part1.mp4` does not follow this script yet: it spends most of its first half on distance fields in general. It is to be cut again to `script.md`, which builds each rock on screen one term at a time.

## Render

Run from the root with a fresh output directory. Each block quote in the script becomes one voice clip, spoken a sentence at a time with a short pause between sentences. Its length sets the shot duration, with a quarter second of lead and a short hold at the end. The main picture changes inside a shot are keyed to the sentences named in `CUES` in `video/cut.py`, so they stay with the narration whatever its pace. `VOICE` sets the narrator: Kokoro's `am_michael`, or VelvetVoice's `anna` with `VOICE = "velvet", "anna"`.

```sh
python3 video/cut.py kokoro-v1.0.onnx voices-v1.0.bin cut
```

With VelvetVoice, the one argument before the output directory is a directory for its downloaded weights:

```sh
python3 video/cut.py velvet-weights cut
```

The result is `cut/explainer-part1.mp4` at 1280 × 720 and 24 frames per second. The numbered sound and picture clips in the same directory are in script order.

Build dependencies and credits

- Python 3.14 with Pillow 12.3, fontconfig 2.18, DejaVu Sans and Serif 2.37 (Bitstream Vera licence with public domain additions), FFmpeg 9.0 with libx264 and AAC.
- [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) v1.0 under the Apache 2.0 licence, voice `am_michael`, run through kokoro-onnx 0.4.7 (MIT) with onnxruntime 1.32 and NumPy 2.5. The model and voice files are `kokoro-v1.0.onnx` (SHA-256 `7d5df8ecf7d4b1878015a32686053fd0eebe2bc377234608764cc0ef3636a6c5`) and `voices-v1.0.bin` (SHA-256 `bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d`) from the [kokoro-onnx model release](https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0). Pronunciation comes from eSpeak NG, a build tool only; `SAY` in `video/cut.py` respells the two words it gets wrong.
- For the VelvetVoice narrator: [VelvetVoice](https://github.com/ysharma3501/VelvetVoice) at commit `905dd332` (code under Apache 2.0), preset voice `anna`, run with PyTorch on the CPU. Its small bundle `tts_backbone/velvet_small.pt` (SHA-256 `3c78da91e0905255b636d37ebad48955c543c8d163fd673e9404294e344c209c`) comes from [YatharthS/VelvetVoice](https://huggingface.co/YatharthS/VelvetVoice) at revision `6f00ac82` under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). It packs Kyutai's [Pocket TTS](https://huggingface.co/kyutai/pocket-tts) weights (CC BY 4.0) and the [LavaSR](https://huggingface.co/YatharthS/LavaSR) enhancer (Apache 2.0), and decodes through [MioCodec](https://github.com/Aratako/MioCodec) (MIT). It needs the same `cuesta` respelling. Narration made with it carries this attribution.
- Original diagrams, script, synthesized narration, music and rock renders under the [project licence](../LICENSE). No photographs.

The diagrams use the smooth minimum from `src/shape.rs` and simplified sections through the geometry. The rotating blocks and the four cells illustrate the construction. The landscapes come from `docs/stills/`, the four stages from `docs/stages.jpg` and the detail comparison from `docs/detail.jpg`. To update those inputs after a change to the generator, regenerate the pictures with `docs/render.sh` before cutting again. The chart uses the [measured generation times](../README.md#speed) for arch and columns, seed 3 at 15 cm. Its labels include total time beyond the three timed passes.

## Music

`video/music.py` makes the track for the second half, which is not cut yet: detuned sine pads in D, a new chord every ten seconds, each fading into the next, with a sparse high line over them, softened by a low-pass at 2.4 kHz and a soft echo. It runs 2 minutes 57 seconds, at −20 LUFS with peaks near −9 dBFS. It is under the [project licence](../LICENSE); it uses no samples or recordings, only FFmpeg's sine source.

```sh
python3 video/music.py music.flac
```
