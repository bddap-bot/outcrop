#!/usr/bin/env bash
# OUTCROP names the viewer binary when it is not in ../target/release.
set -euo pipefail
bin=$(realpath "${OUTCROP:-$(dirname "$0")/../target/release/outcrop}")
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

shot() {
  local name=$1
  shift
  "$bin" render --voxel 0.06 --w 1600 --h 1000 --ss 2 --out "$tmp/$name.png" "$@"
}
shot columns --kind columns --seed 6 --zoom 0.8
shot arch --kind arch --seed 6 --zoom 0.8
shot hoodoos --kind hoodoos --seed 2 --zoom 0.8
shot karst --kind karst --seed 6 --zoom 0.95
shot butte --kind butte --seed 3 --zoom 0.8
shot cuesta --kind cuesta --seed 2 --zoom 0.8
shot tor --kind tor --seed 2 --zoom 0.8
for k in columns arch hoodoos karst; do
  magick "$tmp/$k.png" -quality 90 "$k.jpg"
done
magick \( "$tmp/columns.png" "$tmp/arch.png" +append \) \( "$tmp/hoodoos.png" "$tmp/karst.png" +append \) -append -resize 2400x -quality 88 modes.jpg
magick \( "$tmp/butte.png" "$tmp/cuesta.png" "$tmp/tor.png" +append \) -resize 2400x -quality 88 jointed.jpg

close=(--kind butte --seed 3 --eye 4.6,3.0,2.6 --look 0,2.8,0 --sun-az -60 --sun-el 32)
shot detail-off "${close[@]}" --detail 0
shot detail-on "${close[@]}" --detail 1
magick "$tmp/detail-off.png" "$tmp/detail-on.png" +append -resize 2400x -quality 90 detail.jpg

for s in 1 2 3 4; do
  shot "stage$s" --kind hoodoos --seed 2 --zoom 0.8 --stage "$s"
done
magick "$tmp"/stage[1-4].png +append -resize 2400x -quality 88 stages.jpg
