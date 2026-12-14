# How much is a hole worth?

[Watch the narrated first half](../docs/explainer-part1.mp4) · [Read the script and shot list](script.md)

## Render

Run from the root with a fresh output directory. Each block quote in the script becomes one voice clip. Its length sets the shot duration, with a quarter second of lead and a short hold at the end.

```sh
python3 video/cut.py en_US-ljspeech-medium.onnx cut
```

The result is `cut/explainer-part1.mp4` at 1280 × 720 and 24 frames per second. The numbered sound and picture clips in the same directory are in script order.

Build dependencies and credits

- Python 3.14 with Pillow 12.3, fontconfig 2.18, DejaVu Sans and Serif 2.37 (Bitstream Vera licence with public domain additions), FFmpeg 9.0 with libx264 and AAC.
- Piper 1.8 with the English single speaker voice `en_US-ljspeech-medium` and its adjacent `.onnx.json` file. The voice was trained from scratch on the [public domain LJ Speech recordings](https://keithito.com/LJ-Speech-Dataset/). Model SHA-256 `6f52a751e2349abe7a76735eb09dc1875298c77ea2342ffd2fef79ff81b87f22`.
- Original diagrams, script, synthesized narration and rock renders under the [project licence](../LICENSE). No photographs or music.

The diagrams use the smooth minimum from `src/shape.rs` and simplified sections through the geometry. The rotating blocks and the four cells illustrate the construction. The landscapes come from `docs/stills/`, the four stages from `docs/stages.jpg` and the detail comparison from `docs/detail.jpg`. To update those inputs after a change to the generator, regenerate the pictures with `docs/render.sh` before cutting again. The chart uses the [measured generation times](../README.md#speed) for arch and columns, seed 3 at 15 cm. Its labels include total time beyond the three timed passes.
