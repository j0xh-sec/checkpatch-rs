#!/usr/bin/env python3
"""Map option declarations and report sites in the pinned Perl version. Review on every update."""
from collections import defaultdict
import argparse
import json
from pathlib import Path
import re
from compare import BLOBS, CASES, PIN, PROG, run, verify

def inventory(root):
    verify(root)
    perl = (root/PROG).read_text(encoding="utf8")
    lines = perl.splitlines()
    opts = {}
    declarations = False
    for no, line in enumerate(lines,1):
        if line.startswith("GetOptions("):
            declarations = True
        if line.startswith(") or $help"):
            declarations = False
        if declarations:
            m = re.match(r"\s*'([^']+)'\s*=>\s*\\(.+?),?\s*(?:#.*)?$",line)
            if m:
                opts[m[1]] = {"line":no,"perl_target":m[2]}
    rc, listed, err, _ = run(root,None,next(c for c in CASES if c[0]=="list"))
    if rc or err:
        raise SystemExit("Reference listing failed")
    public = {v.decode():int(n) for n,v in re.findall(rb'^(\d+)\t([A-Z0-9_]+)$',listed,re.M)}
    active, disabled = defaultdict(list), defaultdict(list)
    dynamic = {3575:["WARN","CHK"],3678:["ERROR","CHK"],3867:["WARN","CHK"],
               3967:["WARN","CHK"],4924:["WARN","CHK"],5453:["ERROR","CHK"],
               7061:["WARN","ERROR"],7476:["WARN","CHK"]}
    msg_assignments = {m[1]:n for n,l in enumerate(lines,1)
                       if (m:=re.search(r'\$msg_type\s*=\s*"([A-Z0-9_]+)"',l))}
    pattern = re.compile(r"""(\bWARN|\bERROR|\bCHK|&\{\$msg_level\})\(\s*(?:["']([A-Z0-9_]+)["']|(\$msg_type))""")
    for m in pattern.finditer(perl):
        no = perl.count("\n",0,m.start())+1
        if lines[no-1].lstrip().startswith("#"):
            disabled[m[2]].append(no)
            continue
        targets = [m[2]] if m[2] else list(msg_assignments)
        for name in targets:
            entry = {"line":no,"levels":dynamic[no] if m[1].startswith("&") else [m[1]]}
            if m[3]:
                entry["type_assignment"] = msg_assignments[name]
            active[name].append(entry)
    names = set(active) | set(public) | set(disabled)
    messages={}
    for key in sorted(names):
        kind = ("listing_only" if not active.get(key) else "unlisted" if key not in public
                else "debug" if key.startswith("TEST_") else "listed")
        messages[key]=dict(kind=kind,list_index=public.get(key),sites=active.get(key,[]),
                           commented_lines=disabled.get(key,[]))
    sites={s["line"] for t in messages.values() for s in t["sites"]}
    counts=dict(option_declarations=len(opts),listed=len(public),active_names=len(active),
                report_sites=len(sites),union_names=len(names))
    if tuple(counts.values())!=(40,232,229,332,234):
        raise SystemExit("Review the inventory extractor against this source before proceeding.")
    return dict(commit=PIN,blob=BLOBS[PROG],source=f"https://github.com/torvalds/linux/blob/{PIN}/{PROG}",
                counts=counts,options=opts,messages=messages)

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--linux",type=Path,required=True)
    print(json.dumps(inventory(parser.parse_args().linux),indent=2))
