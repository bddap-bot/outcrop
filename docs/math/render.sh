#!/usr/bin/env bash
# Draws the pictures in docs/math.md: slices through the field (slice/) and build-ups, the viewer stopped after each
# stage. OUTCROP names the viewer binary when it is not in the cargo target directory.
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/../../target}
cargo build --release --manifest-path slice/Cargo.toml
slice=$CARGO_TARGET_DIR/release/slice
bin=$(realpath "${OUTCROP:-$CARGO_TARGET_DIR/release/outcrop}")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# cut <name> <pixel in metres> <kind> <seed> <stage> <plane...>
cut() {
  local name=$1 px=$2 kind=$3 seed=$4 stage=$5
  shift 5
  PX=$px AT=${at:-0,0} "$slice" "$kind" "$seed" "$stage" "$tmp/$name.png" "$@"
}

# row <out> <width of each> <label> <name> [<label> <name>...]
row() {
  local out=$1 width=$2 i=0
  shift 2
  local parts=()
  while [ $# -gt 0 ]; do
    magick "$tmp/$2.png" -resize "${width}x" -background '#1c1c1c' -fill '#e8e8e8' -font DejaVu-Sans -pointsize 20 \
      -gravity north -splice 0x34 -annotate +0+6 "$1" -bordercolor '#1c1c1c' -border 4 "$tmp/part$i.png"
    parts+=("$tmp/part$i.png")
    i=$((i + 1))
    shift 2
  done
  magick "${parts[@]}" +append -quality 86 "$out"
}

# build <kind> <seed> <cell>: the formation after each of its four stages, from the default camera.
build() {
  for stage in 1 2 3 4; do
    "$bin" render --kind "$1" --seed "$2" --stage "$stage" --voxel "$3" --w 480 --h 300 --out "$tmp/$1-$stage.png"
  done
  row "$1-build.jpg" 480 "1 mass" "$1-1" "2 strata" "$1-2" "3 structure" "$1-3" "4 weathering" "$1-4"
}

cut butte-1 0.03 butte 15 1 v long 12 -0.5 11
cut butte-3 0.03 butte 15 3 v long 12 -0.5 11
cut butte-4 0.03 butte 15 4 v long 12 -0.5 11
row butte.jpg 600 "mass: cap over a stepped skirt" butte-1 "+ blocks cut on joints" butte-3 "+ flutes, grain, talus" butte-4

cut cuesta-2 0.02 cuesta 0 2 v dip 9 -0.5 7
cut cuesta-3 0.02 cuesta 0 3 v dip 9 -0.5 7
cut cuesta-4 0.02 cuesta 0 4 v dip 9 -0.5 7
row cuesta.jpg 600 "mass cut along a bed, soft beds recessed" cuesta-2 "+ blocks and cracks" cuesta-3 "+ grain and talus" cuesta-4

cut tor-1 0.015 tor 42 1 v long 6 -0.5 8
cut tor-3 0.015 tor 42 3 v long 6 -0.5 8
cut tor-4 0.015 tor 42 4 v long 6 -0.5 8
row tor.jpg 600 "slabs of rounded blocks" tor-1 "+ joints open, chips, fractures" tor-3 "+ grain and a swell" tor-4

cut hoodoos-1 0.025 hoodoos 77 1 v long 12.5 -0.5 7
cut hoodoos-3 0.025 hoodoos 77 3 v long 12.5 -0.5 7
row hoodoos.jpg 900 "the fin" hoodoos-1 "+ spires, wall, slots" hoodoos-3
cut hoodoos-a2 0.01 hoodoos 77 2 v across 2 -0.5 7
cut hoodoos-a3 0.01 hoodoos 77 3 v across 2 -0.5 7
cut hoodoos-p3 0.02 hoodoos 77 3 h 3 7
row hoodoos-across.jpg 300 "across: beds draw it in" hoodoos-a2 "+ spire and rills" hoodoos-a3 "plan at 3 m" hoodoos-p3

cut arch-1 0.02 arch 1 1 v long 8 -0.5 9
cut arch-2 0.02 arch 1 2 v long 8 -0.5 9
cut arch-3 0.02 arch 1 3 v long 8 -0.5 9
row arch.jpg 600 "lobes minus an oval" arch-1 "+ soft beds worn back" arch-2 "+ cavities and scoops" arch-3

cut karst-1 0.02 karst 89 1 v long 8 -0.5 10
cut karst-3 0.02 karst 89 3 v long 8 -0.5 10
cut karst-4 0.02 karst 89 4 v long 8 -0.5 10
row karst.jpg 600 "domes" karst-1 "+ blades cut by clefts" karst-3 "+ flutes" karst-4
cut karst-p3 0.01 karst 89 3 h 2 4.5
cut karst-p4 0.01 karst 89 4 h 2 4.5
row karst-plan.jpg 600 "plan at 2 m: blades and clefts" karst-p3 "+ flutes" karst-p4

cut dome-1 0.03 dome 27 1 v long 12 -0.5 5
cut dome-2 0.03 dome 27 2 v long 12 -0.5 5
row dome.jpg 900 "an ellipsoid" dome-1 "+ sixteen sheets, stripped" dome-2
cut dome-z1 0.005 dome 27 1 v long 1.5 0.5 3.5 0 7
cut dome-z2 0.005 dome 27 2 v long 1.5 0.5 3.5 0 7
cut dome-z4 0.005 dome 27 4 v long 1.5 0.5 3.5 0 7
row dome-sheets.jpg 450 "the flank" dome-z1 "+ sheets" dome-z2 "+ joints, pits, grain" dome-z4

cut columns-p1 0.01 columns 6 1 h 4 4 -1.33 0.06
cut columns-p3 0.01 columns 6 3 h 4 4 -1.33 0.06
row columns-plan.jpg 600 "plan at 4 m, behind the face" columns-p1 "+ columns: cells and cracks" columns-p3
at=4.43,4.05 cut columns-a1 0.025 columns 6 1 v 42 7 -0.5 13
at=4.43,4.05 cut columns-a3 0.025 columns 6 3 v 42 7 -0.5 13
at=4.43,4.05 cut columns-a4 0.025 columns 6 4 v 42 7 -0.5 13
row columns.jpg 450 "across the face: the flow" columns-a1 "+ columns, joints, entablature" columns-a3 "+ talus" columns-a4

build butte 15 0.15
build cuesta 0 0.15
build tor 42 0.15
build hoodoos 77 0.15
build arch 1 0.15
build karst 89 0.15
build dome 27 0.15
build columns 6 0.25
