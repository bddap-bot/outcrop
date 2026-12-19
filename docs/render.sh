#!/usr/bin/env bash
# OUTCROP names the viewer binary when it is not in ../target/release. Columns are meshed at a coarser cell: a flow's
# hillside fills bounds whose grid, extrapolated from coarser cells, would need over 15 GB at 6 cm.
set -euo pipefail
bin=$(realpath "${OUTCROP:-$(dirname "$0")/../target/release/outcrop}")
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

shot() {
  local name=$1
  shift
  "$bin" render --voxel "${voxel:-0.06}" --w 1600 --h 1000 --ss 2 --out "$tmp/$name.png" "$@"
}
voxel=0.1 shot columns --kind columns --seed 6
shot arch --kind arch --seed 1
shot hoodoos --kind hoodoos --seed 77
shot crown --kind hoodoos --seed 11
shot karst --kind karst --seed 89
shot butte --kind butte --seed 4
shot cuesta --kind cuesta --seed 9
shot tor --kind tor --seed 42
i=0
for s in 18 26 28; do
  shot "dome$i" --kind dome --seed "$s"
  i=$((i + 1))
done
for k in columns arch hoodoos crown karst; do
  magick "$tmp/$k.png" -quality 90 "$k.jpg"
done
magick \( "$tmp/columns.png" "$tmp/arch.png" +append \) \( "$tmp/hoodoos.png" "$tmp/karst.png" +append \) -append -resize 2400x -quality 88 modes.jpg
magick \( "$tmp/butte.png" "$tmp/cuesta.png" "$tmp/tor.png" +append \) -resize 2400x -quality 88 jointed.jpg
magick "$tmp"/dome[0-2].png +append -resize 2400x -quality 88 dome.jpg

mkdir -p stills
while read -r k args; do
  v=0.06
  if [ "$k" = columns ]; then v=0.1; fi
  # shellcheck disable=SC2086
  "$bin" render --kind "$k" $args --voxel "$v" --w 3840 --h 2160 --ss 2 --out "$tmp/still-$k.png" </dev/null
  magick "$tmp/still-$k.png" -quality 90 "stills/$k.jpg"
done <<'SHOTS'
butte --seed 15 --sun-az 80 --sun-el 22 --cloud 0.6
cuesta --seed 9 --sun-az -70 --sun-el 14 --cloud 0.85
tor --seed 42 --az 0 --zoom 0.75 --fov 40 --sun-az 60 --sun-el 16 --cloud 0.4
columns --seed 6 --sun-az 70 --sun-el 14 --haze 0.0012 --cloud 0.8
arch --seed 1 --sun-az 50 --sun-el 16 --haze 0.0005 --cloud 0.6
hoodoos --seed 77 --sun-az 75 --sun-el 22 --cloud 0.6
karst --seed 89 --fov 45 --zoom 0.8 --sun-az 70 --sun-el 20 --cloud 0.9
dome --seed 27 --sun-az 100 --sun-el 10 --cloud 0.5 --haze 0.0012
SHOTS
magick montage $(for k in butte cuesta tor columns arch hoodoos karst dome; do echo "$tmp/still-$k.png"; done) \
  -tile 2x -geometry 1200x675+4+4 -background '#1c1c1c' -quality 88 setting.jpg

magick "$tmp/hoodoos.png" hoodoos-photo.jpg +append -resize 2400x -quality 88 spires.jpg

magick "$tmp/columns.png" valley-photo.jpg +append -resize 2400x -quality 88 valley.jpg

voxel=0.1 shot colonnade --kind columns --seed 88 --zoom 0.45
magick "$tmp/colonnade.png" columns-photo.jpg +append -resize 2400x -quality 88 colonnade.jpg

shot dome-sheets --kind dome --seed 18 --az 125 --zoom 0.45
magick "$tmp/dome-sheets.png" dome-photo.jpg +append -resize 2400x -quality 88 sheets.jpg

shot talus-butte --kind butte --seed 15
shot talus-tor --kind tor --seed 75
magick "$tmp/talus-butte.png" butte-photo.jpg +append -resize 2400x -quality 88 butte.jpg
magick \( "$tmp/talus-butte.png" butte-photo.jpg +append \) \( "$tmp/talus-tor.png" tor-ground-photo.jpg +append \) -append -resize 2400x -quality 88 talus.jpg

shot lip-butte --kind butte --seed 15 --eye -10.0,4.0,1.5 --look -3.71,7.9,3.92
shot lip-cuesta --kind cuesta --seed 9 --eye 5.5,3.2,5.5 --look 0,4.3,1.0
magick "$tmp/lip-butte.png" "$tmp/lip-cuesta.png" lip-photo.jpg +append -resize 2400x -quality 88 lips.jpg

close=(--kind butte --seed 15 --eye 4.44,6.6,4.79 --look 2.59,6.44,3.62 --sun-az -60 --sun-el 32)
shot detail-off "${close[@]}" --detail 0
shot detail-on "${close[@]}" --detail 1
magick "$tmp/detail-off.png" "$tmp/detail-on.png" +append -resize 2400x -quality 90 detail.jpg

layers=none
for add in "" dust lichen moss streaks veins; do
  if [ -n "$add" ]; then
    if [ "$layers" = none ]; then layers=$add; else layers=$layers,$add; fi
  fi
  shot "layers-${add:-bare}" --kind dome --seed 17 --w 1200 --h 800 --layers "$layers"
done
magick \( "$tmp"/layers-{bare,dust,lichen}.png +append \) \( "$tmp"/layers-{moss,streaks,veins}.png +append \) -append -resize 2400x -quality 88 materials.jpg

for s in 1 2 3 4; do
  shot "stage$s" --kind hoodoos --seed 77 --stage "$s"
done
magick "$tmp"/stage[1-4].png +append -resize 2400x -quality 88 stages.jpg

mkdir "$tmp/seeds"
# Two tiles at once keep the cores busy through each render's serial stretches.
seq 0 35 | xargs -P 2 -I{} bash -c 'v=0.08; if [ $(({} % 8)) = 3 ]; then v=0.12; fi
  "$0" render --seed {} --voxel "$v" --w 800 --h 500 --ss 2 --out "$1/{}.png"' "$bin" "$tmp/seeds"
magick montage -background '#1c1c1c' -font DejaVu-Sans -fill '#ddd' -pointsize 22 -label 'seed %t' \
  $(for s in $(seq 0 35); do echo "$tmp/seeds/$s.png"; done) -tile 8x -geometry 640x400+4+4 -quality 88 seeds.jpg
