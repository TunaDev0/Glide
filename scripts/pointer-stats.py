"""Summarize pointer diagnostics from the last Glide run. No device names or coordinates."""
import math
import re
import sys
from pathlib import Path
from collections import defaultdict

path = Path(sys.argv[1]) if len(sys.argv)>1 else Path.home() / "Library/Application Support/com.Glide.Glide/logs/glide.log"
lines = path.read_text(errors="replace").splitlines()
start = max((i for i,line in enumerate(lines) if " start os=" in line), default=0)
rtts = defaultdict(list)
rx, tx = [], []
print(lines[start] if lines and " start os=" in lines[start] else "Partial log")
for line in lines[start:]:
    fields = {k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",line)}
    if "pointer link" in line:
        rtts[fields["conn"]].append(fields["rtt_us"])
    elif "pointer rx" in line:
        rx.append(fields)
    elif "pointer tx" in line:
        tx.append(fields)
    elif "rx=enter_request" in line or "rx=enter_grant" in line:
        print(line.split()[0], "handoff conn", fields["conn"])
for conn, data in sorted(rtts.items()):
    data.sort()
    print(f"conn={conn} RTT n={len(data)}", *(f"p{p}={data[math.ceil(p*len(data)/100)-1]/1000:.3f}ms" for p in (50,95,100)), "over 16.67ms",sum(v>16667 for v in data))
for key, data in (("rx",rx),("tx",tx)):
    if not data:
        continue
    frames=sum(d["frames"] for d in data)
    merged=sum(d["merged"] for d in data)
    print(f"{key} batches={len(data)} frames={frames} merged={merged} share={100*merged/(frames+merged):.1f}%")
    for field in data[0]:
        if field.startswith("max_"):
            print(field, max(d[field] for d in data))
