#!/usr/bin/env bash
# Exports one formation's levels of detail, then draws its full mesh beside its lightest level from the distance that
# level is meant for (lod.jpg). What it prints, each level's triangles and bytes included, is kept in lod.log under the
# command and the commit.
# OUTCROP names the viewer binary when it is not in ../target/release.
set -euo pipefail
bin=$(realpath "${OUTCROP:-$(dirname "$0")/../target/release/outcrop}")
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
rock=(--kind butte --seed 3)
levels=4
w=1600
h=1000
fov=35
{
  echo "\$ ${OUTCROP:+OUTCROP=$OUTCROP }docs/lod.sh"
  echo "commit $(git rev-parse --short HEAD)$(git diff --quiet HEAD -- ../src ../Cargo.toml ../Cargo.lock || echo ' with uncommitted changes to the source')"
} >lod.log
"$bin" gen "${rock[@]}" --lods "$levels" --glb "$tmp/rock.glb" | tee -a lod.log
read -r full_tris full_bytes < <(awk '/^level 0:/ { print $6, $8 }' lod.log)
read -r cell tris bytes < <(awk '/^level/ { c = $3; t = $6; b = $8 } END { print c, t, b }' lod.log)
# A level is meant for where its cell spans four pixels or fewer of a frame h pixels tall.
from=$(awk -v c="$cell" -v h="$h" -v f="$fov" 'BEGIN { a = f * 3.14159265 / 360; printf "%.0f", c * h * cos(a) / (8 * sin(a)) }')
echo "the lightest level, a $cell m cell, is meant from $from m off the formation's axis, in a frame $h pixels tall over $fov°" | tee -a lod.log
for k in 0 $((levels - 1)); do
  "$bin" render "${rock[@]}" --lod "$k" --from "$from" --w "$w" --h "$h" --fov "$fov" --out "$tmp/$k.png" | sed "s|$tmp/||" | tee -a lod.log
done
commas() { sed ':a;s/\B[0-9]\{3\}\>/,&/;ta' <<<"$1"; }
panel() {
  magick "$tmp/$1.png" -gravity center -crop 320x160+0+0 +repage -filter point -resize 400% \
    -background white -font DejaVu-Sans -pointsize 36 label:"$2" -gravity center -append "$tmp/$1.jpg"
}
panel 0 "full mesh: $(commas "$full_tris") triangles, $(awk -v b="$full_bytes" 'BEGIN { printf "%.1f MB", b / 1e6 }')"
panel $((levels - 1)) "lightest level: $(commas "$tris") triangles, $(awk -v b="$bytes" 'BEGIN { printf "%.1f MB", b / 1e6 }')"
magick "$tmp/0.jpg" "$tmp/$((levels - 1)).jpg" -bordercolor white -border 12 +append -quality 90 lod.jpg
