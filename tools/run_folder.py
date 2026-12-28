"""Plans every 3D model in a folder: python tools/run_folder.py FOLDER OUT"""
import collections, concurrent.futures as f, json, os, subprocess, sys, time

d, out = sys.argv[1:3]
os.makedirs(out, exist_ok=True)
exe = os.path.abspath("target/release/anymanual.exe" if os.name == "nt" else "target/release/anymanual")

def go(n):
    t, to = time.time(), os.path.join(out, n + ".json")
    try:
        r = subprocess.run([exe, os.path.join(d, n), "-o", to], capture_output=True, text=True, timeout=40)
    except subprocess.TimeoutExpired:
        return n, "timeout", "", 40, None
    plan = json.load(open(to, encoding="utf-8")) if r.returncode == 0 else None
    return n, r.returncode, r.stderr.strip(), time.time() - t, plan

with f.ThreadPoolExecutor(3) as p:
    runs = list(p.map(go, sorted(os.listdir(d))))
print(dict(collections.Counter("one piece" if "single piece" in r[2] else {0: "planned"}.get(r[1], r[1]) for r in runs)))
print("steps", sum(len(r[4]["steps"]) for r in runs if r[4]), "by hand", sum(s["by_hand"] for r in runs if r[4] for s in r[4]["steps"]))
for r in runs:
    if r[1] not in (0, 2) or r[1] == 2 and "single piece" not in r[2]:
        print("odd:", *r[:3])
for r in sorted((r for r in runs if r[4]), key=lambda r: -r[4]["parts"])[:8]:
    print(f"{r[3]:.1f}s {r[0]}: {r[4]['parts']} parts, {len(r[4]['steps'])} steps, {sum(s['by_hand'] for s in r[4]['steps'])} by hand")
