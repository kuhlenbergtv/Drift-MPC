#!/usr/bin/env python3
"""Pad Magic (ex-DRIFT, rebranded Dec 12 2026) Analog-Lab-style approval faces. Original AC3 art only.
Layout measured from Analog Lab V home reference (proportions only):
 top bar ~8%, sidebar ~14%, bottom macro strip, TYPES circles, banks tiles.
1280x628, rendered 4x, Lanczos down. No Arturia branding/assets/icons.
Digital matte knobs; cyan value arc is the reference's signature (named exception).
"""
from PIL import Image, ImageDraw, ImageFont, ImageFilter
import math, os, random
S=4; W,H=1280,628
OUT=os.path.expanduser('~/workspace/drift-analog-lab-ui/faces'); os.makedirs(OUT,exist_ok=True)
BG=(36,36,38); SIDE=(27,27,29); PANEL=(46,46,49); PANEL2=(40,40,43); LINE=(62,62,66)
CY=(41,183,216); CYD=(18,110,135); TX=(238,238,240); MU=(155,155,160); DIM=(110,110,116)
def F(n,w='Regular'):
    return ImageFont.truetype(f'/usr/share/fonts/opentype/inter/Inter-{w}.otf',int(n*S))
def rr(d,b,r,**k): d.rounded_rectangle([x*S for x in b],radius=r*S,**k)
def tx(d,xy,s,f,c=TX,anchor='la',spacing=None):
    d.text((xy[0]*S,xy[1]*S),s,font=f,fill=c,anchor=anchor)
def lerp(a,b,t): return tuple(int(a[i]+(b[i]-a[i])*t) for i in range(3))

def knob(size,val=0.5,accent=CY):
    """Matte digital knob, size in face px, returns 4x RGBA with shadow+arc."""
    pad=10; n=(size+pad*2)*S; img=Image.new('RGBA',(n,n),(0,0,0,0)); d=ImageDraw.Draw(img)
    c=n/2; r=size*S/2
    # shadow
    sh=Image.new('RGBA',(n,n),(0,0,0,0)); sd=ImageDraw.Draw(sh)
    sd.ellipse([c-r,c-r+5*S,c+r,c+r+5*S],fill=(0,0,0,170)); img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(4*S))); d=ImageDraw.Draw(img)
    # body radial-ish: concentric with light offset
    for i in range(int(r),0,-2):
        t=i/r; col=lerp((74,75,82),(24,24,27),t**0.75)
        d.ellipse([c-i-3*S*(1-t),c-i-5*S*(1-t),c+i-3*S*(1-t),c+i-5*S*(1-t)],fill=col+(255,))
    d.ellipse([c-r,c-r,c+r,c+r],outline=(12,12,14,255),width=2*S)
    d.arc([c-r+2*S,c-r+2*S,c+r-2*S,c+r-2*S],180,320,fill=(150,155,165,160),width=2*S)
    # inner cap
    r2=r*0.78
    for i in range(int(r2),0,-2):
        t=i/r2; col=lerp((58,59,66),(30,30,34),t)
        d.ellipse([c-i,c-i-3*S*(1-t),c+i,c+i-3*S*(1-t)],fill=col+(255,))
    # value arc outside (reference signature), -135..+135
    a0=135; a1=135+270*max(0,min(1,val))
    box=[c-r-6*S,c-r-6*S,c+r+6*S,c+r+6*S]
    d.arc(box,a0,405,fill=(70,70,76,255),width=3*S)
    if val>0.01: d.arc(box,a0,a1,fill=accent+(255,),width=3*S)
    # pointer
    ang=math.radians(135+270*val)
    x1=c+math.cos(ang)*r*0.38; y1=c+math.sin(ang)*r*0.38
    x2=c+math.cos(ang)*r*0.72; y2=c+math.sin(ang)*r*0.72
    d.line([x1,y1+2*S,x2,y2+2*S],fill=(0,0,0,160),width=4*S)
    d.line([x1,y1,x2,y2],fill=(240,245,248,255),width=3*S)
    return img

def place_knob(img,d,cx,cy,size,val,label,value=None,lf=11):
    k=knob(size,val); img.alpha_composite(k,(int((cx-size/2-10)*S),int((cy-size/2-10)*S)))
    tx(d,(cx,cy+size/2+12),label,F(lf,'Medium'),MU,'ma')
    if value: tx(d,(cx,cy+size/2+28),value,F(10),DIM,'ma')

CATS=[("Analog",(214,64,64)),("String Machine",(232,126,45)),("Ambient",(52,152,219)),("Choir",(155,89,182)),
      ("Glass",(26,188,196)),("Dark",(70,70,90)),("Trap",(220,170,30)),("Dirty South",(46,180,110))]
POOLS=["Obsidian Stack","Velvet Analog","Venetian Strings","Granular Haze","Houston Fog","Delta Church"]

def tile(img,x,y,w,h,seed,c1,c2):
    t=Image.new('RGB',(w*S,h*S),c1); d=ImageDraw.Draw(t,'RGBA'); rnd=random.Random(seed)
    for i in range(h*S):
        d.line([(0,i),(w*S,i)],fill=lerp(c1,c2,i/(h*S)))
    for k in range(26):
        yy=rnd.uniform(0.15,0.95)*h*S; amp=rnd.uniform(4,26)*S/4; ph=rnd.uniform(0,6)
        pts=[(i,yy+math.sin(i/(w*S)*6+ph)*amp) for i in range(0,w*S,8)]
        d.line(pts,fill=(255,255,255,rnd.randint(18,80)),width=max(1,int(S*0.7)))
    glow=Image.new('RGBA',(w*S,h*S),(0,0,0,0)); gd=ImageDraw.Draw(glow)
    gd.ellipse([w*S*0.55,-h*S*0.4,w*S*1.15,h*S*0.7],fill=(255,255,255,70))
    t=Image.alpha_composite(t.convert('RGBA'),glow.filter(ImageFilter.GaussianBlur(18*S)))
    mask=Image.new('L',(w*S,h*S),0); ImageDraw.Draw(mask).rounded_rectangle([0,0,w*S,h*S],radius=6*S,fill=255)
    img.paste(t,(x*S,y*S),mask)

OUT=os.path.join(os.path.dirname(__file__),'..','vst','art'); os.makedirs(OUT,exist_ok=True)
def base(active):
    img=Image.new('RGBA',(W*S,H*S),BG+(255,)); d=ImageDraw.Draw(img)
    for i in range(0,H*S,4): d.line([(0,i),(W*S,i)],fill=lerp((39,39,42),(32,32,35),i/(H*S)))
    d=ImageDraw.Draw(img); d.rectangle([0,0,W*S,54*S],fill=(30,30,32)); d.line([(0,54*S),(W*S,54*S)],fill=LINE,width=S)
    logo=Image.open(os.path.expanduser('~/workspace/ac3-logo-repo/ac3-technologies-mark-512.png')).convert('RGBA')
    logo.thumbnail((34*S,34*S),Image.LANCZOS); img.alpha_composite(logo,(18*S,10*S)); d=ImageDraw.Draw(img)
    tx(d,(60,15),"PAD MAGIC",F(21,'Bold'),CY); tx(d,(205,21),"AC3",F(11,'SemiBold'),MU)
    rr(d,(455,9,825,45),6,fill=(22,22,24),outline=LINE,width=S)
    tx(d,(1010,18),"TRANSPOSE",F(10,'SemiBold'),MU,'ma')
    rr(d,(1070,11,1195,43),6,fill=(22,22,24),outline=LINE,width=S)
    d.rectangle([0,54*S,176*S,H*S],fill=SIDE); d.line([(176*S,54*S),(176*S,H*S)],fill=LINE,width=S)
    y=74
    for i,n in enumerate(["Home","Browser","Tone","FX"]):
        if i==active: d.rectangle([0,y*S,176*S,(y+38)*S],fill=(42,42,46)); d.rectangle([0,y*S,3*S,(y+38)*S],fill=CY)
        tx(d,(28,y+10),n,F(14,'Medium' if i==active else 'Regular'),TX if i==active else MU); y+=42
    tx(d,(20,262),"MY LIBRARY",F(10,'SemiBold'),DIM); y=288
    for n,c in CATS:
        d.ellipse([22*S,(y+4)*S,30*S,(y+12)*S],fill=c); tx(d,(40,y),n,F(12),MU); y+=27
    tx(d,(20,522),"256 presets",F(11),DIM); tx(d,(20,542),"8 categories",F(11),DIM)
    return img,d

HOME_KNOBS=[]
def bottom(img,d):
    y0=492; d.rectangle([176*S,y0*S,W*S,H*S],fill=(43,43,47)); d.line([(176*S,y0*S),(W*S,y0*S)],fill=LINE,width=S)
    groups=[("INSTRUMENT",[("Brightness","macro_bright"),("Shape","macro_shape"),("Time","macro_time"),("Magic","macro_drift")]),
            ("EFFECTS",[("Chorus","chorus_mix"),("Phaser","mod2_mix"),("Delay","delay_mix"),("Reverb","reverb_mix")]),
            ("MASTER",[("Master","output_db")])]
    x=250; HOME_KNOBS.clear()
    for gi,(g,ks) in enumerate(groups):
        tx(d,(x+(len(ks)-1)*58,502),g,F(10,'SemiBold'),DIM,'ma')
        for n,k in ks: tx(d,(x,597),n,F(11,'Medium'),MU,'ma'); HOME_KNOBS.append((x,556,k)); x+=116
        if gi<2: d.line([((x-34)*S,510*S),((x-34)*S,610*S)],fill=LINE,width=S); x+=18

def home():
    img,d=base(0); tx(d,(208,76),"Welcome to Pad Magic",F(28,'SemiBold'))
    rr(d,(760,76,1248,112),6,fill=(26,26,28),outline=LINE,width=S); tx(d,(208,132),"TYPES",F(11,'SemiBold'),MU)
    for i,(n,c) in enumerate(CATS):
        cx=268+i*128; cy=196; r=42
        sh=Image.new('RGBA',(W*S,H*S),(0,0,0,0)); ImageDraw.Draw(sh).ellipse([(cx-r)*S,(cy-r+5)*S,(cx+r)*S,(cy+r+5)*S],fill=(0,0,0,140))
        img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(5*S))); d=ImageDraw.Draw(img)
        for j in range(r,0,-1):
            col=lerp(tuple(min(255,v+45) for v in c),tuple(int(v*.72) for v in c),j/r)
            d.ellipse([(cx-j)*S,(cy-j)*S,(cx+j)*S,(cy+j)*S],fill=col)
        pts=[]
        for k in range(41):
            xx=cx-24+k*1.2; amp=[6,14,22,10,18,8,20,12][i]; yy=cy+math.sin(k/40*math.pi*(2+i%3))*amp*math.sin(k/40*math.pi); pts.append((xx*S,yy*S))
        d.line(pts,fill=(255,255,255),width=2*S)
        if n=="String Machine": tx(d,(cx,248),"String",F(12,'Medium'),MU,'ma'); tx(d,(cx,264),"Machine",F(12,'Medium'),MU,'ma')
        else: tx(d,(cx,248),n,F(12,'Medium'),MU,'ma')
    d.line([(208*S,292*S),(1248*S,292*S)],fill=LINE,width=S); tx(d,(208,308),"SOUND BANKS",F(11,'SemiBold'),MU)
    cols=[((35,30,70),(120,60,160)),((70,35,30),(200,120,60)),((20,60,70),(40,180,190)),((50,50,60),(150,160,190)),((25,35,55),(60,110,180)),((60,45,20),(210,170,70))]
    for i,p in enumerate(POOLS):
        x=208+i*178; tile(img,x,334,162,96,i+7,*cols[i]); d=ImageDraw.Draw(img)
        tx(d,(x+2,440),p,F(12,'Medium'),MU); tx(d,(x+2,458),"16 presets",F(10),DIM)
    bottom(img,d); return img

def browser():
    img,d=base(1); tx(d,(208,74),"Browser",F(26,'SemiBold')); tx(d,(330,84),"256 presets",F(13),DIM)
    tx(d,(208,170),"NAME",F(10,'SemiBold'),DIM)
    rr(d,(944,170,1248,540),8,fill=PANEL2,outline=LINE,width=S)
    tile(img,964,190,264,130,7,(35,30,70),(120,60,160)); d=ImageDraw.Draw(img)
    tx(d,(964,398),"Original AC3 pad.",F(12),MU); tx(d,(964,418),"16-instrument rendered pool,",F(12),MU); tx(d,(964,438),"layered ensemble engine.",F(12),MU)
    d.rectangle([176*S,562*S,W*S,H*S],fill=(43,43,47)); d.line([(176*S,562*S),(W*S,562*S)],fill=LINE,width=S)
    return img

PAGE_KNOBS={}
def knob_page(active,title,sections):
    img,d=base(active); tx(d,(208,74),title,F(26,'SemiBold')); y=126; out=[]
    for name,ks in sections:
        rr(d,(208,y,1248,y+150),8,fill=PANEL2,outline=LINE,width=S); tx(d,(228,y+14),name,F(11,'SemiBold'),CY)
        step=min(1000/max(len(ks),1),172)
        for i,(label,k) in enumerate(ks):
            cx=int(228+step*(i+0.5)); tx(d,(cx,y+108),label,F(11,'Medium'),MU,'ma'); out.append((cx,y+68,k))
        y+=164
    PAGE_KNOBS[title]=out; return img

def tone():
    return knob_page(2,"Tone",[
      ("FILTER + ENVELOPE",[("Cutoff","cutoff"),("Resonance","resonance"),("Filter Env","filter_env"),("Attack","attack"),("Decay","decay"),("Sustain","sustain"),("Release","release"),("Tone","tone")]),
      ("ENSEMBLE + LFO",[("Detune","detune"),("Ens Mix","ensemble_mix"),("Ens Rate","ensemble_rate"),("LFO Rate","lfo_rate"),("LFO Filter","lfo_filter"),("LFO Pan","lfo_pan")]),
      ("PERFORMANCE",[("Vel Bright","vel_bright"),("Key Track","key_track"),("Glide","glide"),("Layer Mix","layer_mix"),("Sub Level","sub_level")])])
def fx():
    img=knob_page(3,"FX",[
      ("CHORUS + PHASER",[("Chorus","chorus_mix"),("Ch Rate","chorus_rate"),("Phaser","mod2_mix"),("Ph Rate","mod2_rate"),("Drive","drive")]),
      ("DELAY + REVERB",[("Delay","delay_mix"),("Feedback","delay_fb"),("Reverb","reverb_mix"),("Size","reverb_size"),("Decay","reverb_decay"),("Shimmer","shimmer")]),
      ("OUTPUT",[("Width","width"),("Mono Below","mono_below"),("Master","output_db")])])
    d=ImageDraw.Draw(img); tx(d,(760,468),"DELAY TIME",F(10,'SemiBold'),DIM); tx(d,(850,535),"MOVEMENT",F(10,'SemiBold'),DIM); tx(d,(760,535),"POWER",F(10,'SemiBold'),DIM)
    return img

def save(im,name):
    im.resize((im.width//S,im.height//S),Image.LANCZOS).save(os.path.join(OUT,name))
for name,fn in [("bg_main.png",home),("bg_browser.png",browser),("bg_tone.png",tone),("bg_fx.png",fx)]:
    save(fn().convert('RGB'),name); print(name)
# knob strip 65 frames, Gen1-safe
frames=[]
for i in range(65): frames.append(knob(58,i/64).resize((78,78),Image.LANCZOS))
strip=Image.new('RGBA',(78,78*65),(0,0,0,0))
for i,f in enumerate(frames): strip.alpha_composite(f,(0,i*78))
strip.save(os.path.join(OUT,'knob_pm.png'))
Image.new('RGBA',(64,64),(0,0,0,0)).save(os.path.join(OUT,'clear.png'))
def pill(name,w,h,fill,text='',outline=LINE):
    im=Image.new('RGBA',(w*S,h*S),(0,0,0,0)); d=ImageDraw.Draw(im); rr(d,(1,1,w-1,h-1),7,fill=fill,outline=outline,width=S)
    if text: tx(d,(w/2,h/2-8),text,F(13,'SemiBold'),TX,'ma')
    save(im,name)
pill('ab_off.png',50,32,PANEL,'A/B'); pill('ab_on.png',50,32,CYD,'A/B')
pill('power_off.png',64,28,(60,35,35),'OFF'); pill('power_on.png',64,28,CYD,'ON')
pill('seg_off.png',128,34,PANEL); pill('seg_on.png',128,34,CYD)
pill('row_off.png',720,36,(40,40,43)); pill('row_on.png',720,36,(24,74,92))
pill('load.png',264,40,CYD,'Load Preset')
# live selection overlays (full page transparent)
for i in range(8):
    im=Image.new('RGBA',(W*S,H*S),(0,0,0,0)); d=ImageDraw.Draw(im); cx=268+i*128
    d.ellipse([(cx-47)*S,149*S,(cx+47)*S,243*S],outline=CY+(255,),width=2*S)
    y=288+i*27; rr(d,(8,y-3,168,y+22),5,outline=CY,width=S); save(im,f'cat_ring_{i}.png')
for i in range(7):
    im=Image.new('RGBA',(W*S,H*S),(0,0,0,0)); d=ImageDraw.Draw(im)
    if i: x=208+(i-1)*178; rr(d,(x-3,331,x+165,433),8,outline=CY,width=2*S)
    save(im,f'pool_ring_{i}.png')
# thumbnail centre crop of approved home composite
ap=Image.open(os.path.expanduser('~/workspace/drift-analog-lab-ui/faces/01-home.png')).convert('RGB')
ap.crop((0,170,1280,170+521)).resize((270,110),Image.LANCZOS).save(os.path.join(OUT,'tile.png'))
import json; json.dump({'home':HOME_KNOBS,'pages':PAGE_KNOBS},open(os.path.join(OUT,'coords.json'),'w'),indent=1)
print(HOME_KNOBS,PAGE_KNOBS)
