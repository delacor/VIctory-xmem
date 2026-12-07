import json
import os
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import tempfile

root=Path.cwd()
fixture=(root/"tools/dr27-empty-causal/fixture.rs").read_text()
scratch=Path(tempfile.mkdtemp(prefix="empty-causal-"))
env=dict(os.environ,VICTORY_D3D12_WARP="1",CARGO_TARGET_DIR=str(scratch/"target"))
pins={"baseline":"8c4e6633098326b94873f86140974306824b0cce","candidate":subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip()}
bins={}
for arm,pin in pins.items():
    tree=scratch/arm
    subprocess.run(["git","worktree","add","--detach",str(tree),pin],check=True)
    with (tree/"crates/victory-gpu/src/host.rs").open("a",encoding="utf-8") as f:
        f.write(fixture)
    result=subprocess.run(["cargo","test","--locked","-p","victory-gpu","--release","--lib","--no-run","--message-format=json"],cwd=tree,env=env,stdout=subprocess.PIPE,text=True,check=True)
    exe=next(a["executable"] for a in map(json.loads,result.stdout.splitlines()) if a.get("reason")=="compiler-artifact" and a.get("executable") and a.get("profile",{}).get("test") and a["target"]["name"]=="victory_gpu")
    bins[arm]=scratch/(arm+".exe")
    shutil.copyfile(exe,bins[arm])

def measure(arm):
    p=subprocess.run([str(bins[arm]),"pr_dr27_empty_causal","--ignored","--nocapture","--test-threads=1"],cwd=scratch/arm,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=180)
    if p.returncode:
        print(p.stdout,flush=True)
        p.check_returncode()
    rows={}
    for case,profile,*values in re.findall(r"DR27_EMPTY_CAUSAL (\w+) (true|false) (\d+) (\d+) (\d+) (\d+) (\d+)",p.stdout):
        rows.setdefault((case,profile),[]).append(list(map(int,values)))
    assert set(rows)=={(case,profile) for case in ("single","active","mixed","empty") for profile in ("true","false")}
    assert all(len(v)==4 for v in rows.values())
    return {f"{case}/{profile}":[statistics.median(c) for c in zip(*v)] for (case,profile),v in rows.items()}

measure("baseline");measure("candidate")
gates={case:[] for case in ("single","active","mixed","empty")}
for block in range(8):
    arms=["baseline","candidate","candidate","baseline"] if block%2==0 else ["candidate","baseline","baseline","candidate"]
    measured=[]
    for slot,arm in enumerate(arms):
        values=measure(arm)
        measured.append((arm,values))
        print("DR27_EMPTY_BLOCK",json.dumps(dict(block=block,slot=slot,arm=arm,values=values)),flush=True)
    for left,right in (measured[:2],measured[2:]):
        pair=dict((left,right))
        assert set(pair)=={"baseline","candidate"}
        for case in gates:
            b=pair["baseline"][case+"/false"][0]
            c=pair["candidate"][case+"/false"][0]
            gates[case].append(100*(c-b)/b)
    # Independent baseline A/A control; no subtraction or regression waiver.
    for slot in range(2):
        print("DR27_EMPTY_AA",json.dumps(dict(block=block,slot=slot,values=measure("baseline"))),flush=True)

assert all(len(p)==16 for p in gates.values())
medians={case:statistics.median(p) for case,p in gates.items()}
print("DR28_EMPTY_STRICT_GATES",json.dumps(medians),flush=True)
assert all(p<=0 for p in medians.values()),medians
