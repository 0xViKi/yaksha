"""The guardian logo as the tray symbol. 16, 20 and 24 pixels are drawn by hand on their own grid;
32 and up use the real logo's shapes, with the water under it. Shapes of the closed state come from the
browser extension's toolbar icon (apps/browser-extension/src/guardian.ts)."""
import re
SETS={
"dark":dict(plate="#42DFFF",core="#A78BFA",idle="#8D9AB0",bolt="#42DFFF",open="#34D399",note="#FBBF24",alert="#F4506A",calm="#EAF0F8"),
"light":dict(plate="#00809E",core="#6D48D7",idle="#6B788E",bolt="#00677F",open="#08805A",note="#B86A00",alert="#C01F3E",calm="#1B2432"),
}
SETS["tile"]=SETS["dark"]
SIZES={16:6,20:8,24:9,32:12,48:18,64:24}   # size: the notification dot
# left halves; the right half is the mirror image. A centre piece is written out whole.
HAND={
16:dict(face=[(1,8),(7,9),(7,15),(4,15),(1,11.5)],
  horn=dict(primary=[(2,1),(5,4),(5.6,7.6),(1,6.6),(0.4,4)],open=[(0,0),(4.6,4),(5.4,7.6),(1,6.6)],shut=[(1,4.6),(5,5.6),(6.4,7.9),(1,7)]),
  blade=dict(primary=[(8,.5),(10,4),(9,7.5),(7,7.5),(6,4)],open=[(8,0),(10.5,3.5),(8,7.5),(5.5,3.5)],shut=[(8,3.4),(9.6,5.6),(8,8),(6.4,5.6)]),
  socket=[(2,9),(6,9.8),(6,14),(3.4,14)],eye=[(2.4,10),(5,10.4),(5,13),(3.6,13)],lid=(2,7,11,13),
  bang=[(6,0),(10,0),(9,9),(7,9)],dot=(7,11,9,13)),
20:dict(face=[(1,10),(9,11),(9,19),(5,19),(3,16),(1,13.5)],
  horn=dict(primary=[(2,1),(6,5),(7,9.4),(1.6,8.4),(0.6,5)],open=[(0,0),(5.6,5),(6.8,9.4),(1.4,8.4)],shut=[(1,6),(6,7),(8,10),(1.6,8.8)]),
  blade=dict(primary=[(10,.5),(12.4,5),(11.3,9.4),(8.7,9.4),(7.6,5)],open=[(10,0),(13,4.6),(10,9.4),(7,4.6)],shut=[(10,4.5),(12,7.2),(10,10),(8,7.2)]),
  socket=[(2,11.4),(8.4,12.8),(8,17.2),(4.4,17.2)],eye=[(3,12.8),(7.3,13.9),(7,16),(5,16)],lid=(3,8,14,16),
  bang=[(7.5,0),(12.5,0),(11,11),(9,11)],dot=(9,13,11,16)),
24:dict(face=[(1,12),(11,13),(11,23),(6,23),(4,19.5),(1,16)],
  horn=dict(primary=[(3,1),(7.6,6),(8.6,11.3),(2.4,10.2),(1,6)],open=[(0,0),(7,6),(8.4,11.3),(2,10.2)],shut=[(1,7.4),(7,8.4),(9.8,12),(2,10.6)]),
  blade=dict(primary=[(12,.5),(15,6),(13.6,11.4),(10.4,11.4),(9,6)],open=[(12,0),(15.8,5.6),(12,11.4),(8.2,5.6)],shut=[(12,5.4),(14.4,8.8),(12,12),(9.6,8.8)]),
  socket=[(2.4,13.8),(10.2,15.2),(9.6,21),(5.6,21)],eye=[(3.8,15.4),(9,16.6),(8.5,19.8),(6.2,19.8)],lid=(3,10,17,19),
  bang=[(9,0),(15,0),(13.5,13),(10.5,13)],dot=(10.5,16,13.5,19)),
}
def P(f,*shapes,rule=""): 
    d="".join("M"+"L".join(f"{round(x,2):g} {round(y,2):g}" for x,y in z)+"Z" for z in shapes); return f'<path fill="{f}"{rule} d="{d}"/>'
# ---- the real logo, 200 units wide
def R(s): return [[tuple(map(float,q)) for q in re.findall(r"([\d.-]+) ([\d.-]+)",z)] for z in s.split("Z") if z.strip()]
FACE=R("94 131 46 131 38 112 24 92 28 76 86 84 94 91.4Z")
EYE=R("40 90 88 103 81 119 55 114Z")
CROWN=dict(primary=(R("70 77 36 69 26 38 38 10 49 36 66 50Z27 76 8 52 10 30 22 48Z"),R("100 0 119 36 113 63 100 79 87 63 81 36Z")),
 shut=(R("86 76 38 70 30 48 60 54Z"),R("100 36 113 56 100 80 87 56Z")),
 open=(R("86 78 66 62 48 12 74 36Z72 79 36 76 12 60 4 30 42 68Z"),R("100 -10 124 28 100 66 76 28Z")))
def body(S,state,C,mask):
    X=S/2; out=[]; holes=[]
    col=dict(primary="plate",locked="idle",open="plate",alert="calm")[state]
    kind=dict(primary="primary",locked="shut",open="open",alert="primary")[state]
    eye=C[dict(primary="core",locked="bolt",open="open",alert="alert")[state]]
    mir=lambda z:[(S-x,y) for x,y in z]; both=lambda zs:[w for z in zs for w in(z,mir(z))]
    if S in HAND:
        h=HAND[S]; out+=[P(C[col],*both([h["face"]]))]
        crown=[*both([h["horn"][kind]]),h["blade"][kind]]
        horns,blade=crown[:2],crown[2]; eyes=both([h["eye"]]); sockets=both([h["socket"]])
        a,b,t,z=h["lid"]; g=1; lid=[(a,t-.0),(b,t),(b,z),(a,z)]; lidhole=[(a-2,t-g),(b+g,t-g),(b+g,z+g),(a-2,z+g)]
        x0,y0,x1,y1=h["dot"]; bang=h["bang"]; dot=[(x0,y0),(x1,y0),(x1,y1),(x0,y1)]; w=2
    else:
        k=S/200; lift={"open":10}.get(state,0); top=(S-k*(131+44))/2+{"locked":-12*k,"open":-6*k}.get(state,2*k)
        f=lambda zs:[[(x*k,round((y+lift)*k+top,2)) for x,y in z] for z in zs]
        out+=[P(C[col],*both(f(FACE)))]
        horns,blade=both(f(CROWN[kind][0])),f(CROWN[kind][1])[0]
        eyes=both(f(EYE)); sockets=eyes; w=max(1.6,S/22)
        # water: bars on whole pixels
        y=round((131+lift)*k+top+S/24); bh=max(2,round(S/20)); gap=max(1,round(S/32)); rows=[(8,120,134,192),(36,76,92,168)]+([(66,128)] if S>=48 else [])
        bars=[]
        for i,r in enumerate(rows):
            yy=y+i*(bh+gap)
            for a,b in zip(r[::2],r[1::2]): bars.append([(round(a*k)+bh*.5,yy),(round(b*k),yy),(round(b*k)-bh*.5,yy+bh),(round(a*k),yy+bh)])
        out+=[P(C[col],*bars)]
        ly=(103+lift)*k+top; t,z=round(ly),round(ly)+max(2,round(S/18)); a,b=round(44*k),round(88*k); g=max(1,S/40)
        lid=[(a,t),(b,t),(b-1,z),(a+2,z)]; lidhole=[(a-6*k-g,t-g),(b+g,t-g),(b+g-1,z+g),(a-g,z+g)]
        v=lambda x,y:(x*k,y*k+top)
        bang=[v(82,0),v(118,0),v(109,88),v(91,88)]; dd=round(9*k*2)/2; cy=(112)*k+top; dot=[(X-dd,cy-dd),(X+dd,cy-dd),(X+dd,cy+dd),(X-dd,cy+dd)]
    if state=="locked":
        holes=both([lidhole]); hw=0
        out+=[P(C["bolt"],*horns,blade)]; top_=[P(eye,*both([lid]))]
    elif state=="alert":
        out+=[P(C[col],*horns)]; holes=[bang,dot]+([] if S in HAND else sockets); top_=[P(eye,bang,dot,*eyes)]
    else:
        out+=[P(C[col],*horns,blade) if state=="primary" else P(C[col],*horns)]; holes=sockets
        top_=[P(eye,*eyes)]+([P(eye,blade)] if state=="open" else [])
    hs="".join("M"+"L".join(f"{round(x,2):g} {round(y,2):g}" for x,y in z)+"Z" for z in holes)
    sw=dict(locked=0,alert=w).get(state,0 if S in HAND else w)
    m=f'<mask id="{mask}" maskUnits="userSpaceOnUse" x="0" y="0" width="{S}" height="{S}"><path fill="#fff" d="M0 0H{S}V{S}H0Z"/><path fill="#000" stroke="#000" stroke-width="{sw:g}" d="{hs}"/></mask>'
    if state=="locked" and S in HAND: return f'{m}<g transform="translate(0 {-round(S/16)})"><g mask="url(#{mask})">{"".join(out)}</g>{"".join(top_)}</g>'
    return m+f'<g mask="url(#{mask})">{"".join(out)}</g>'+"".join(top_)
def icon(S,state,theme="dark",badge=False,uid="a",attrs=""):
    C=SETS[theme]; inner=body(S,state,C,uid+"e")
    if badge:
        q=SIZES[S]; n=max(1,round(S/16)); r=q/2; c=S-r
        rest=f'<path fill="#000" d="M{S/2+.5} {c-r*(1 if state=="locked" else .6):g}H{c}V{S}H{S/2+.5}Z"/>' if S in HAND else ''   # no slivers beside the dot
        inner=f'<mask id="{uid}" maskUnits="userSpaceOnUse" x="0" y="0" width="{S}" height="{S}"><path fill="#fff" d="M0 0H{S}V{S}H0Z"/><circle cx="{c}" cy="{c}" r="{r+n}" fill="#000"/>{rest}</mask><g mask="url(#{uid})">{inner}</g><circle cx="{c}" cy="{c}" r="{r}" fill="{C["note"]}"/>'
    if theme=="tile":
        k=S/8; inner=f'<path fill="#090D14" d="M0 0H{S-k:g}L{S} {k:g}V{S}H{k:g}L0 {S-k:g}Z"/>'+inner
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {S} {S}" width="{S}" height="{S}" {attrs}>{inner}</svg>'
STATES=[("primary",0),("locked",0),("open",0),("primary",1),("alert",0),("locked",1),("open",1)]
