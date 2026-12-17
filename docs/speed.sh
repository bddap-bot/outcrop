#!/usr/bin/env bash
# Generates seed 3 of every kind three times at the default cell (columns at 10 cm, the cell their pictures use) and
# keeps every run's line in speed.log, under the command and the commit, then each kind's median run as a table. It
# fails if a run sampled the field on the CPU or a kind's runs made different numbers of triangles.
# OUTCROP names the viewer binary when it is not in ../target/release; LOG names the log when it is not speed.log.
set -euo pipefail
bin=$(realpath "${OUTCROP:-$(dirname "$0")/../target/release/outcrop}")
cd "$(dirname "$0")"
log=${LOG:-speed.log}
{
  echo "\$ docs/speed.sh"
  echo "commit $(git rev-parse --short HEAD)$(git diff --quiet HEAD -- ../src ../Cargo.toml ../Cargo.lock || echo ' with uncommitted changes to the source')"
  echo "cpu $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | sed 's/^ //'), $(nproc) threads"
} >"$log"
for kind in butte cuesta tor columns arch hoodoos karst dome; do
  voxel=0.06
  if [ "$kind" = columns ]; then voxel=0.1; fi
  for _ in 1 2 3; do
    "$bin" gen --kind "$kind" --seed 3 --voxel "$voxel" | tee -a "$log"
  done
done
{
  echo
  echo "| kind | cell (m) | triangles | setup | field | meshing | shading | total |"
  echo "|---|---|---|---|---|---|---|---|"
  awk '/^seed/ {
      delete v
      for (i = 1; i < NF; i++) if ($(i + 2) == "ms" || $i ~ /^(kind|voxel|m:)$/) v[$i] = $(i + 1)
      k = v["kind"]; n[k]++
      if (/on the CPU/) { print k ": the field ran on the CPU" > "/dev/stderr"; bad = 1 }
      if (n[k] > 1 && v["m:"] != tris[k]) { print k ": the runs made different numbers of triangles" > "/dev/stderr"; bad = 1 }
      tris[k] = v["m:"]
      row[k, n[k]] = sprintf("| %s | %s | %.0fk | %.1f | %.1f | %.1f | %.1f | %.1f |", k, v["voxel"], v["m:"] / 1000,
        v["setup"] / 1000, v["field"] / 1000, v["mesh"] / 1000, v["shade"] / 1000, v["total"] / 1000)
      total[k, n[k]] = v["total"]
      if (n[k] == 1) order[++kinds] = k
    }
    END {
      if (bad) exit 1
      for (j = 1; j <= kinds; j++) {
        k = order[j]
        if (n[k] != 3) { print k ": " n[k] " runs, not 3" > "/dev/stderr"; exit 1 }
        # The run whose total is the median of three.
        for (a = 1; a <= 3; a++) {
          below = 0
          for (b = 1; b <= 3; b++) if (total[k, b] < total[k, a] || (total[k, b] == total[k, a] && b < a)) below++
          if (below == 1) print row[k, a]
        }
      }
    }' "$log"
} | tee -a "$log"
