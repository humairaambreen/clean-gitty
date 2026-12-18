#!/bin/bash
# usage: take.sh <scratch> <take-name>  -> records, finds the sync flash, extracts 2x frames into <scratch>/fr_<take>
S=$1; N=$2; D=$S/demo
rm -f $S/$N.mov; "$(dirname "$0")/record.sh" $D $S/$N.mov 54
OFFS=$(ffmpeg -v error -i $S/$N.mov -t 12 -vf "fps=30,scale=4:2" -f rawvideo -pix_fmt rgb24 - | python3 -c "
import sys
d=sys.stdin.buffer.read(); fs=24
for i in range(len(d)//fs):
    f=d[i*fs:(i+1)*fs]; r=sum(f[0::3])/8; g=sum(f[1::3])/8; b=sum(f[2::3])/8
    if r>120 and b>80 and g<90: print(i/30); break")
echo "flash at $OFFS"; rm -rf $S/fr_$N; mkdir $S/fr_$N
ffmpeg -v error -ss $OFFS -i $S/$N.mov -t 52 -vf "fps=30,scale=3200:1800:flags=lanczos,unsharp=5:5:0.5:5:5:0" -q:v 2 $S/fr_$N/%05d.jpg
