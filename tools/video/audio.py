#!/usr/bin/env python3
"""usage: audio.py <vo_dir> <out.wav> -- places each line at starts.json, adds a synth drone bed that ducks under the voice."""
import json, os, subprocess, sys
vo, out = sys.argv[1], sys.argv[2]
here = os.path.dirname(os.path.abspath(__file__))
starts = json.load(open(os.path.join(here, "starts.json")))
TOTAL = 72.0
inputs, parts = [], []
for i, (k, t) in enumerate(starts.items()):
    inputs += ["-i", os.path.join(vo, f"{k}.final.wav")]
    parts.append(f"[{i}:a]loudnorm=I=-18:TP=-2:LRA=7,adelay={int(t*1000)}|{int(t*1000)},apad=whole_dur={TOTAL}[v{i}]")
n = len(starts)
voice = "".join(f"[v{i}]" for i in range(n)) + f"amix=inputs={n}:normalize=0,volume=1.0,asplit=2[voice][voice2]"
# bed: detuned sine pads, slow swell, a soft sweep riser over the logo reveal, a gentle pulse
bed_src = []
for j, f in enumerate([55.0, 55.4, 82.41, 110.0, 110.5, 164.81, 220.0]):
    g = [0.5, 0.5, 0.35, 0.22, 0.22, 0.12, 0.05][j]
    inputs += ["-f", "lavfi", "-t", str(TOTAL), "-i", f"sine=f={f}:r=44100"]
    bed_src.append(f"[{n+j}:a]volume={g}[b{j}]")
nb = 7
inputs += ["-f", "lavfi", "-t", "5", "-i", "aevalsrc='0.5*sin(2*PI*(40*t+30*t*t))*min(1,t/3)*max(0,(5-t)/1.5)':s=44100"]
riser = f"[{n+nb}:a]lowpass=f=1800,adelay=5500|5500,apad=whole_dur={TOTAL},volume=0.12[riser]"
bedmix = "".join(f"[b{j}]" for j in range(nb)) + f"amix=inputs={nb}:normalize=0,lowpass=f=700,tremolo=f=0.18:d=0.35,afade=t=in:d=3,afade=t=out:st={TOTAL-5}:d=5,volume=0.09[pad]"
flt = ";".join(parts + [voice] + bed_src + [bedmix, riser,
    "[pad][riser]amix=inputs=2:normalize=0[bed0]",
    "[bed0]aecho=0.8:0.8:900|1700:0.35|0.2[bed1]",
    "[bed1][voice]sidechaincompress=threshold=0.02:ratio=6:attack=40:release=700[ducked]",
    "[ducked][voice2]amix=inputs=2:normalize=0,loudnorm=I=-15:TP=-1.5:LRA=11,aformat=channel_layouts=stereo[final]"])
subprocess.run(["ffmpeg", "-y", "-loglevel", "error", *inputs, "-filter_complex", flt, "-map", "[final]", "-t", str(TOTAL), "-ar", "44100", out], check=True)
print("ok")
