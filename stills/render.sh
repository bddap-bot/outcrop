#!/usr/bin/env bash
# Renders the stills: stills/render.sh [shot ...] (all of them by default). Exports each scene from the crate, fetches
# the plants and people, path-traces each still in batches of samples on the CPU and denoises their mean. Every batch is
# kept as it finishes, so a run stopped part way picks up where it stopped. WORK (default stills/work) holds the
# scenes, assets and batches; the pictures land in WORK/out, full size as PNG and 2560 px wide as JPEG.
# SCALE renders smaller for a look at the composition, MAP bakes smaller maps (texels a side) for it, and
# BATCHES overrides how many batches each still takes.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(dirname "$here")
work=$(realpath -m "${WORK:-$here/work}")
scale=${SCALE:-1}
map=${MAP:-full}
mkdir -p "$work/scenes" "$work/assets" "$work/batches" "$work/out"

in_shell() { nix-shell "$here/shell.nix" --run "$1"; }
query() { in_shell "cd '$here' && python3 -c \"import shots; $1\""; }

# What is cached (scenes, batches) is kept under a key of everything that shapes it, so a change starts it afresh.
crate=$(cat "$repo"/src/*.rs "$repo"/src/*.wgsl "$repo"/src/kinds/*.rs | sha256sum | cut -c1-12)

mapfile -t names < <(if [ $# -gt 0 ]; then printf '%s\n' "$@"; else query 'print(*shots.SHOTS, sep=chr(10))'; fi)

(cd "$repo" && nix-shell --run 'cargo build --release')
bin=${CARGO_TARGET_DIR:-$repo/target}/release/outcrop

for name in "${names[@]}"; do
  scene=$(query "print(shots.SHOTS['$name']['formation'])")
  if [ ! -f "$work/scenes/$scene-$crate-$map/scene.json" ]; then
    args=$(query "print(shots.SCENES['$scene'])")
    (cd "$repo" && nix-shell --run "$bin scene $args ${MAP:+--map $MAP} --out '$work/scenes/$scene-$crate-$map'")
  fi
done
in_shell "python3 -I '$here/assets.py' '$work/assets'"

for name in "${names[@]}"; do
  scene=$(query "print(shots.SHOTS['$name']['formation'])")
  batches=${BATCHES:-$(query "print(shots.SHOTS['$name'].get('batches', 4))")}
  key=$( (echo "$crate"; query "print(repr(shots.SHOTS['$name']), shots.SCENES['$scene'])"; cat "$here"/build.py "$here"/props.py) | sha256sum | cut -c1-12)
  dir="$work/batches/$name@$scale-$map-$key"
  mkdir -p "$dir"
  for ((k = 0; k < batches; k++)); do
    [ -f "$dir/$k.exr" ] && continue
    in_shell "blender -b --factory-startup --python-exit-code 1 -P '$here/build.py' -- '$name' '$work/scenes/$scene-$crate-$map' '$work/assets' $k '$dir/part.exr' --scale $scale" >"$dir/$k.log" 2>&1
    mv "$dir/part.exr" "$dir/$k.exr"
  done
  files=$(for ((k = 0; k < batches; k++)); do printf "'%s' " "$dir/$k.exr"; done)
  in_shell "python3 '$here/finish.py' '$dir/mean.hdr' $files && blender -b --factory-startup --python-exit-code 1 -P '$here/display.py' -- '$name' '$dir/mean.hdr' '$work/out/$name.png' >/dev/null"
  in_shell "magick '$work/out/$name.png' -resize '2560x>' -quality 92 '$work/out/$name.jpg'"
  echo "$name: $batches batches -> $work/out/$name.png"
done
