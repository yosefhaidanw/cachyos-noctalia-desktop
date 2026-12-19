#!/usr/bin/env python3
# Rewrite the [desktop_widgets] block of a Noctalia settings.toml (GUI overrides file) with the
# lock-screen layout for a 2560x1440 output "DP-3". Usage: gen-desktop-widgets.py ~/.local/state/noctalia/settings.toml
# Noctalia reloads the file live. Back the file up first.
import sys,re
path=sys.argv[1]
FONT="Inter Display"
W=[]  # (id,type,cx,cy,w,h,settings)
pill=dict(background=True,background_opacity=0.45,background_radius=32,background_padding=12,display="gauge",gauge_layout="horizontal",font_family=FONT)
W.append(("clock-date","clock",1280,300,900,64,dict(background=False,clock_style="digital",format="{:%A, %d %B}",color="primary",font_family=FONT,shadow=True)))
W.append(("clock-time","clock",1280,445,820,260,dict(background=False,clock_style="digital",format="{:%H:%M}",font_family=FONT,shadow=True)))
xs=[900,1124,1348,1572]
for (sid,stat),x in zip([("gauge-cpu-usage","cpu_usage"),("gauge-cpu-temp","cpu_temp"),("gauge-gpu-usage","gpu_usage"),("gauge-ram-pct","ram_pct")],xs):
    W.append((sid,"sysmon",x,640,200,64,dict(pill,stat=stat)))
W.append(("btn-mission-center","button",1728,640,64,64,dict(background=True,command="missioncenter",glyph="activity",label="",variant="default")))
W.append(("calendar","calendar",2340,1120,380,340,dict(background=True,background_opacity=0.45,background_radius=24,show_events=False,show_week_numbers=False,font_family=FONT)))
W.append(("media","media_player",420,1250,620,150,dict(background=True,background_opacity=0.45,background_radius=24,layout="horizontal",album_art_background=True,audio_visualizer=True,hide_when_no_media=True,font_family=FONT)))
def v(x):
    if isinstance(x,bool): return "true" if x else "false"
    if isinstance(x,(int,float)): return f"{float(x)}" if isinstance(x,float) or True else str(x)
    return '"'+str(x).replace('\\','\\\\').replace('"','\\"')+'"'
def sval(k,x):
    if isinstance(x,bool): return v(x)
    if isinstance(x,int) and k in ("background_radius","background_padding"): return f"{float(x)}"
    if isinstance(x,(int,float)): return f"{x}"
    return v(x)
out=["[desktop_widgets]","schema_version = 2","widget_order = ["]
out.append(",\n".join(f'    "{w[0]}@DP-3"' for w in W)); out.append("]","")if False else None
out[-1]=out[-1]; out.append("]"); out.append("")
out+=["    [desktop_widgets.grid]","    cell_size = 16","    major_interval = 4","    visible = true",""]
for (i,t,cx,cy,w,h,st) in sorted(W,key=lambda x:x[0]):
    k=f'desktop_widgets.widget."{i}@DP-3"'
    out+=[f"    [{k}]",f"    box_height = {float(h)}",f"    box_width = {float(w)}",f"    cx = {float(cx)}",f"    cy = {float(cy)}",'    output = "DP-3"',"    placement_height = 1440.0","    placement_width = 2560.0","    rotation = 0.0",f'    type = "{t}"',"",f"        [{k}.settings]"]
    for sk in sorted(st): out.append(f"        {sk} = {sval(sk,st[sk])}")
    out.append("")
block="\n".join(out)
s=open(path).read()
a=s.index("[desktop_widgets]\n")
m=re.compile(r"^\[(?!desktop_widgets)",re.M).search(s,a+1)
b=m.start() if m else len(s)
s=s[:a]+block+"\n"+s[b:]
open(path,"w").write(s)
