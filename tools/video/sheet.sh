#!/bin/bash
# usage: sheet.sh <stills_dir> <out.png> v1 v2 ...  (3 columns)
D=$1; OUT=$2; shift 2; L=(); F=""; i=0; ids=()
for v in "$@"; do L+=(-i "$D/still_$v.png"); F+="[$i]scale=640:360[s$i];"; ids+=($i); i=$((i+1)); done
rows=""; n=0; r=0
while [ $n -lt $i ]; do
  row=""; c=0; while [ $c -lt 3 ] && [ $n -lt $i ]; do row+="[s$n]"; n=$((n+1)); c=$((c+1)); done
  while [ $c -lt 3 ]; do row+="[pad]"; c=$((c+1)); done
  r=$((r+1)); rows+="$row"; echo "$row $c" >/dev/null
done
# simple approach: tile filter
ffmpeg -v error -y "${L[@]}" -filter_complex "${F}$(for k in $(seq 0 $((i-1))); do printf "[s$k]"; done)xstack=inputs=$i:layout=$(python3 -c "
n=$i
print('|'.join(f'{(k%3)*640}_{(k//3)*360}' for k in range(n)))")" -frames:v 1 "$OUT"
