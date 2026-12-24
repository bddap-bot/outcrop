# How much is a hole worth?

[Watch the whole film](https://github.com/bddap-bot/outcrop/releases/download/explainer/outcrop-explainer.mp4) · [Watch the narrated first half](https://github.com/bddap-bot/outcrop/releases/download/explainer/explainer-part1.mp4) · [Watch the second half](https://github.com/bddap-bot/outcrop/releases/download/explainer/explainer-part2.mp4) · [Read the script and shot list](script.md)

## Render

Run from the root with an output directory. The cut goes in three steps, each kept in that directory and skipped when it is already there. First the voice: each block quote in the script becomes one clip, and the sentences' start times in `sentences.json`. The narrator says it a breath at a time, stopping at each colon, semicolon and dash as a person does, with a longer pause before a sentence that brings a new picture than before one that holds the last; each new picture dissolves in over that pause. `SAY` in `video/cut.py` is how the narrator reads what the script writes: words it gets wrong, single letters, and decimals read digit by digit after the point. `VOICE` sets the narrator: Kokoro's `bm_george`, or VelvetVoice's `anna` with `VOICE = "velvet", "anna"`. The script is written to be heard, in the field's own terms. Then the pictures: every build-up step in `SHOTS` is rendered by the viewer (`render --stage s --terms n`, with `--layers` and `--detail` for the surface, from the camera the shot names, held fixed across its steps), and every slice by the [slice tool](../docs/math/slice). Last the film: one panel per sentence, each new panel dissolving in over the last in the pause before its sentence, so the pictures stay with the narration whatever its pace. The pictures cross-dissolve, and from the same camera a build-up step reads as its term coming on; the words fade out before the new ones fade in. A moving diagram that consecutive panels share runs on across them rather than starting again. A shot lasts as long as its clip, with a quarter second of lead and a short hold, and dissolves into the next over the silence either side of the cut. The last shot runs on for five and a half seconds after its last word, its picture growing to fill the frame, for the second half to open out of.

Each panel is a picture in the top left two thirds of the frame, its name and math beside it, and under both the lines of code that add it. `SHOTS` names those lines by anchors, text found on exactly one line of a source file, each taken with the block or continued expression that line opens; the cut reads them from the source when it runs, with their line numbers, so the film shows the code the generator runs. `check()` in `video/cut.py` finds every anchor and lays out every panel; it fails when a change to the source moves a line off its anchor or a panel's code will not fit. The caption on each family's bound is read from `docs/bounds.tsv`, the generator's own table of kind, bound, whether it is proven or measured, and the steepest gradient measured near the surface, tab-separated; until that table exists the caption says the bounds are unmeasured.

```sh
cargo build --release && cargo build --release --manifest-path docs/math/slice/Cargo.toml --target-dir "${CARGO_TARGET_DIR:-target}"
python3 video/cut.py kokoro-v1.0.onnx voices-v1.0.bin cut
```

With VelvetVoice, the one argument before the output directory is a directory for its downloaded weights. `OUTCROP` and `SLICE` name the two programs when they are not in `target/release`. `DRAFT=1` renders at half size and writes contact sheets, one frame per sentence beside it, and `draft.mp4`, the film at half size; with it `SHOTS=5,16` drafts only those shots, each dissolving into the next only where it follows on.

The result is `cut/explainer-part1.mp4` at 3840 × 2160 and 30 frames per second. Each shot is composed and encoded by a process of its own, `JOBS` of them at once (4 by default), into a file named for everything it is cut from, so a run stopped part way resumes and a change cuts the shots again. The diagrams and captions are laid out on a 1280 × 720 page and drawn at the film's size, and each shot's length stays on the 1/24 s grid the narration was first cut to.

Build dependencies and credits

- Python 3.14 with Pillow 12.3, fontconfig 2.18, DejaVu Sans and Serif 2.37 (Bitstream Vera licence with public domain additions), FFmpeg 9.0 with libx264 and AAC.
- [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) v1.0 under the Apache 2.0 licence, voice `bm_george` at 0.95 speed, run through kokoro-onnx 0.4.7 (MIT) with onnxruntime 1.32 and NumPy 2.5. The model and voice files are `kokoro-v1.0.onnx` (SHA-256 `7d5df8ecf7d4b1878015a32686053fd0eebe2bc377234608764cc0ef3636a6c5`) and `voices-v1.0.bin` (SHA-256 `bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d`) from the [kokoro-onnx model release](https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0). Pronunciation comes from eSpeak NG, a build tool only; `SAY` respells the words it gets wrong.
- For the VelvetVoice narrator: [VelvetVoice](https://github.com/ysharma3501/VelvetVoice) at commit `905dd332` (code under Apache 2.0), preset voice `anna`, run with PyTorch on the CPU. Its small bundle `tts_backbone/velvet_small.pt` (SHA-256 `3c78da91e0905255b636d37ebad48955c543c8d163fd673e9404294e344c209c`) comes from [YatharthS/VelvetVoice](https://huggingface.co/YatharthS/VelvetVoice) at revision `6f00ac82` under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). It packs Kyutai's [Pocket TTS](https://huggingface.co/kyutai/pocket-tts) weights (CC BY 4.0) and the [LavaSR](https://huggingface.co/YatharthS/LavaSR) enhancer (Apache 2.0), and decodes through [MioCodec](https://github.com/Aratako/MioCodec) (MIT). It needs the same `cuesta` respelling. Narration made with it carries this attribution.
- Original diagrams, script, synthesized narration, music and rock renders under the [project licence](../LICENSE). No photographs.

The diagrams use the smooth minimum from `src/shape.rs` and simplified sections through a block's corner and a step. The block test is drawn on a plane of the mesher's own grid, level with the arch's opening, as the viewer's `plane` command writes it: the field as the mesher sampled it, which nodes lie in blocks it sampled in full, and each block's least corner value against the reach that skips it, over a slice of the field at that height. The counts come from the viewer's `samples` run, and the triangles and normals from `render --pass`. The step's diagram is drawn by hand; the mesher puts the vertex of a cell holding both of a step's corners between them, at their mean height. Every rock is rendered by the cut itself; only the push into the arch comes from `docs/stills/`, which `docs/render.sh` regenerates after a change to the generator.

## Second half

`video/part2.py` cuts the second half: nine slow camera moves over complete formations, a new one every 20 seconds (two chords of the music below), each dissolving into the next over 2 seconds. The viewer's `fly` command renders a move as raw RGB frames piped to FFmpeg, with no image files: the camera turns about the formation's axis from `--az` to `--to-az`, its distance from the rock goes from `--zoom` to `--to-zoom` times the default shot's, and the eye rises from `--eye-height` to `--to-eye-height` metres. The sun stays where it was in the move's first view.

```sh
cargo build --release
python3 video/part2.py cut2
```

The script makes the music with `music.py` and keeps each move's clip in the output directory, named for its settings, so a run after an edit to the moves renders only those that changed; after a change to the viewer, delete the clips. The result is `cut2/explainer-part2.mp4` at 3840 × 2160 and 30 frames per second, its video held to 4 Mb/s. `DRAFT=1` renders at 960 × 540 and writes `draft.mp4` and a contact sheet of each move's first, middle and last frame.

## The whole film

`video/join.py` joins the two halves, `cut/explainer-part1.mp4` and `cut2/explainer-part2.mp4`, into one film at 3840 × 2160 and 30 frames per second, the size and rate both halves are made at. The music comes in under the first half's last sentence, rising from silence over the first half's last 9.6 seconds, and the second half's picture dissolves out of the first half's closing picture over its last three and a half seconds. The second half's opening seconds, its fade from black among them, play under that picture, so its moves stay on the music's chords. The first half's mono narration is put on both channels. Nothing in either half is rendered or cut again.

```sh
python3 video/join.py outcrop-explainer.mp4
```

Two more arguments name other halves, such as the ones downloaded from the release; the two must be the same size, and the first must end on the last shot.

The film runs 21 minutes 34 seconds and comes to 397 MB; the first half alone is 18 minutes 47 seconds and 184 MB at 4K, the second 2 minutes 57 seconds and 84 MB. The first half and the film are over the 100 MB the repository's host accepts, so the three are attached together to the [explainer release](https://github.com/bddap-bot/outcrop/releases/tag/explainer), and the scripts here make them again.

## Music

`video/music.py` makes the track for the second half: detuned sine pads in D, a new chord every ten seconds, each fading into the next, with a sparse high line over them, softened by a low-pass at 2.4 kHz and a soft echo. It runs 2 minutes 57 seconds, at −20 LUFS with peaks near −9 dBFS. It is under the [project licence](../LICENSE); it uses no samples or recordings, only FFmpeg's sine source.

```sh
python3 video/music.py music.flac
```
