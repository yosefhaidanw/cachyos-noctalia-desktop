import tomllib, subprocess, sys, collections
d = tomllib.load(open("catalog.toml","rb"))
apps = d["app"]; cats = {c["id"] for c in d["category"]}
inst = set(open("installed.txt").read().split())
off = set(open("archofficial.txt").read().split())
flat = {l.split("\t")[0] for l in open("flathub.txt")}
sync = set(subprocess.run(["pacman","-Slq"],capture_output=True,text=True).stdout.split())
ids = [a["id"] for a in apps]
print("apps:", len(apps), "dups:", [i for i,c in collections.Counter(ids).items() if c>1])
print("per-cat:", collections.Counter(a["category"] for a in apps))
aur_all=set()
for a in apps:
    pass
    assert a["category"] in cats, a["id"]
    p = a.get("packages",{})
    pac = p.get("pacman",[]); aur = p.get("aur",[]); fp = p.get("flatpak")
    for x in pac:
        if x not in sync: print("MISSING repo pkg", a["id"], x)
    aur_all.update(aur)
    if fp and fp not in flat: print("MISSING flatpak", a["id"], fp)
    if pac:
        allin = all(x in off for x in pac); exp = "official" if allin else "cachyos"
        r = p.get("repo")
        if (r=="cachyos") != (not allin): print("REPO hint", a["id"], r, "-> nonofficial:", [x for x in pac if x not in off])
    prim = pac if pac else aur
    if prim:
        st = [x in inst for x in prim]
        calc = all(st)
        if calc != a.get("installed_on_reference", False): print("INSTALLED mismatch", a["id"], a.get("installed_on_reference"), dict(zip(prim,st)))
    for k in ("requires","conflicts"):
        for r in a.get(k,[]):
            if r not in ids: print("BAD ref", a["id"], k, r)
for pr in d["preset"]:
    for x in pr.get("apps",[]):
        if x not in ids: print("BAD preset ref", pr["id"], x)
open("aur_used.txt","w").write("\n".join(sorted(aur_all)))
