"""Draws the three background scenes. Colors are written as @name and filled in by the app."""
import math, random
W,H=2560,520
O='/home/user/vault-desk/ui/scenes/'
def ridge(base,parts,step=16,floor=H):
    return f'M0 {floor}'+''.join(f'L{x} {base-sum(a*math.sin(x/w+s) for a,w,s in parts):.1f}' for x in range(0,W+step,step))+f'V{floor}Z'
P=lambda d,c,o=1:f'<path d="{d}" fill="{c}"'+(f' opacity="{o}"' if o!=1 else '')+'/>'
R=lambda x,y,w,h,c,r=0:f'<rect x="{x:.0f}" y="{y:.0f}" width="{w:.0f}" height="{h:.0f}" fill="{c}"'+(f' rx="{r}"' if r else '')+'/>'
C=lambda x,y,r,c:f'<circle cx="{x:.0f}" cy="{y:.0f}" r="{r}" fill="{c}"/>'
def wave(x,y,n,c,w=5,l=24,a=6):
    d=f'M{x} {y}'+''.join(f'q{l/2} {-a if i%2 else a} {l} 0' for i in range(n))
    return f'<path d="{d}" fill="none" stroke="{c}" stroke-width="{w}" stroke-linecap="round"/>'
def out(n,b,w=W,h=H): open(O+n+'.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'+''.join(b)+'</svg>\n')
def pine(x,y,h,c): return P(f'M{x} {y-h}L{x+h*.27:.0f} {y-h*.52:.0f}H{x+h*.13:.0f}L{x+h*.36:.0f} {y-h*.1:.0f}H{x-h*.36:.0f}L{x-h*.13:.0f} {y-h*.52:.0f}H{x-h*.27:.0f}Z',c)+R(x-2,y-h*.12,4,h*.12+3,c)
def house(x,y,w,h,wall,roof,rnd):
    s=R(x,y-h,w,h,wall)+P(f'M{x-5} {y-h}L{x+w/2:.0f} {y-h-w*.42:.0f}L{x+w+5} {y-h}Z',roof)
    for i in range(max(1,int(w//18))):
        if rnd.random()<.75: s+=R(x+7+i*17,y-h+8,8,10,'@lit',2)
    return s
def cone(cx,top,half,c,cap):
    """A lone volcano with a ragged cap of snow."""
    base=430
    s=P(f'M{cx-half} {base}C{cx-half*.5:.0f} {base-40} {cx-half*.25:.0f} {top+60} {cx-34} {top}H{cx+34}C{cx+half*.25:.0f} {top+60} {cx+half*.5:.0f} {base-40} {cx+half} {base}Z',c)
    return s+P(f'M{cx-34} {top}H{cx+34}Q{cx+62} {top+44} {cx+92} {top+74}L{cx+58} {top+66}L{cx+34} {top+92}L{cx+4} {top+64}L{cx-30} {top+90}L{cx-56} {top+64}L{cx-92} {top+74}Q{cx-62} {top+44} {cx-34} {top}Z',cap)

# ---- a night train over the bay
r=random.Random(4); b=[cone(960,90,620,'@far','@cap'),cone(2240,190,420,'@far','@cap'),P(ridge(330,[(46,310,.4),(20,120,1)]),'@mid'),P(ridge(410,[(26,240,2),(12,90,0)]),'@near')]
for x in range(20,W,31):
    if r.random()<.62 and not 560<x<1500 and not 1900<x<2300: b.append(pine(x+r.randint(-8,8),446+r.randint(0,8),r.randint(26,44),'@tree'))
b.append(P(ridge(470,[(7,300,1),(4,110,2)]),'@ground'))
def village(x0,n):
    x=x0
    for i in range(n):
        w=r.choice([30,38,46]); h=r.randint(18,28); b.append(house(x,484,w,h,r.choice(['@a','@b','@a2']),r.choice(['@b2','@a','@b2']),r)); x+=w+r.randint(8,22)
village(60,7); village(1540,8); village(2330,4)
b.append(R(0,492,W,28,'@water'))
b.append(R(470,466,1010,7,'@deck',3))
for x in range(490,1480,66): b.append(R(x,470,9,34,'@deck')); 
for x in range(499,1440,66): b.append(f'<path d="M{x} 494Q{x+28} 456 {x+57} 494" fill="none" stroke="@deck" stroke-width="5"/>')
for i in range(6):
    x=800+i*88; nose=i==5
    b.append(P(f'M{x} 466V446Q{x} 441 {x+5} 441H{x+62 if nose else x+79}'+(f'Q{x+92} 444 {x+98} 466Z' if nose else f'Q{x+84} 441 {x+84} 446V466Z'),'@train')); b.append(R(x,457,92 if nose else 84,3,'@stripe'))
    for k in range(4 if nose else 5): b.append(R(x+8+k*15,445,10,8,'@lit',2))
for x,y,n in [(40,508,6),(330,514,4),(620,512,7),(1080,508,5),(1330,515,6),(1700,508,8),(2080,514,5),(2380,509,6)]: b.append(wave(x,y,n,'@wave',4,22,5))
out('train',b)

# ---- a lake with a gate in the water
r=random.Random(9); b=[P('M0 430L150 250L250 330L420 130L600 330L700 260L900 430Z','@far'),P('M1500 430L1700 210L1790 290L1960 110L2160 320L2260 240L2560 400V430Z','@far'),P('M420 130L486 203L452 196L424 222L396 190L364 197Z','@cap'),P('M1960 110L2028 181L1992 176L1964 204L1934 170L1902 181Z','@cap'),
 P(ridge(350,[(50,260,3),(20,100,1)]),'@mid'),P(ridge(424,[(18,210,.3),(9,70,2)]),'@near')]
for x in range(0,W,24):
    if r.random()<.8 and not 700<x<1130: b.append(pine(x+r.randint(-7,7),470+r.randint(-5,5),r.randint(24,48),r.choice(['@tree','@tree','@tree2'])))
b.append(P(ridge(474,[(5,260,1),(3,90,2)]),'@ground')); b.append(R(0,488,W,32,'@water'))
for gx,k in [(900,1.0),(2010,.72)]:
    g=lambda x,y,w,h,c,q=0:R(gx+x*k,502+y*k,w*k,h*k,c,q)
    b.append(P(f'M{gx-50*k:.0f} {502-66*k:.0f}Q{gx} {502-56*k:.0f} {gx+50*k:.0f} {502-66*k:.0f}L{gx+46*k:.0f} {502-55*k:.0f}Q{gx} {502-47*k:.0f} {gx-46*k:.0f} {502-55*k:.0f}Z','@b2')); b+= [g(-32,-52,8,54,'@b'),g(24,-52,8,54,'@b'),g(-40,-38,80,6,'@b'),g(-3,-52,6,15,'@b')]
    b.append(f'<g opacity=".35">{g(-32,4,8,10,"@b")}{g(24,4,8,10,"@b")}</g>')
for x,w in [(260,44),(1420,38),(1660,46)]: b.append(house(x,488,w,24,'@a','@b2',r))
for x in (330,1360,1500,1600,2300): b+= [R(x-1.5,466,3,22,'@deck'),C(x,464,5,'@lit'),C(x,464,10,'@glow')]
b.append(P('M1180 500H1240Q1234 511 1222 511H1198Q1186 511 1180 500Z','@a2')); b.append(R(1208,474,3,26,'@deck')); b.append(P('M1213 476L1234 496H1213Z','@train'))
for x,y,n in [(60,508,7),(520,514,5),(760,509,4),(1010,512,6),(1290,509,5),(1760,512,7),(2200,508,6),(2420,514,4)]: b.append(wave(x,y,n,'@wave',4,22,5))
out('lake',b)

# ---- a city on the bay
r=random.Random(12); b=[]
def blocks(lo,hi,ymin,ymax,cols,win,p,base=494,gap=(0,14)):
    x=lo
    while x<hi:
        w=r.randint(36,84); y=r.randint(ymin,ymax); c=r.choice(cols); b.append(R(x,y,w,base-y,c,3))
        k=r.random()
        if k<.2: b.append(R(x+w/2-1.5,y-18,3,18,c))
        elif k<.36: b.extend([R(x+8,y-11,16,8,c,2),R(x+10,y-4,2,5,c),R(x+20,y-4,2,5,c)])
        elif k<.5: b.append(P(f'M{x} {y}L{x+w} {y-14}V{y+4}H{x}Z',c))
        if win:
            for wx in range(x+8,x+w-10,14):
                for wy in range(y+9,min(base-14,y+150),15):
                    if r.random()<p: b.append(R(wx,wy,7,8,win,1.5))
        x+=w+r.randint(*gap)
blocks(0,W,150,330,['@far'],None,0)
blocks(-10,W,280,410,['@mid','@near'],'@dim',.3)
blocks(-10,1200,424,462,['@a','@b2','@a2','@near'],'@lit',.42); blocks(1310,W,424,462,['@a','@b2','@a2','@near'],'@lit',.42)
b.append('<g transform="translate(734 286.5) scale(.42)">'+P('M1236 494L1262 330H1268L1294 494H1282L1274 440H1256L1248 494Z','@b')+R(1250,404,30,7,'@b2',2)+R(1244,446,42,8,'@b2',2)+R(1262,290,6,44,'@b')+'</g>')
b.append(R(0,488,W,8,'@ground')); b.append(R(0,496,W,24,'@water'))
def palm(x,h):
    y=490-h; s=f'<path d="M{x} 490Q{x+5} {490-h/2:.0f} {x+2} {y}" fill="none" stroke="@tree" stroke-width="4"/>'
    for dx,dy in [(-22,-3),(-18,9),(22,-3),(18,9),(-9,-13),(11,-13)]: s+=f'<path d="M{x+2} {y}Q{x+2+dx*.6:.0f} {y+dy-7} {x+2+dx} {y+dy+3}" fill="none" stroke="@tree" stroke-width="5" stroke-linecap="round"/>'
    return s
for x in list(range(70,W,190)): b.append(palm(x+r.randint(-30,30),r.randint(34,48)))
for x in range(160,W,190): b+= [R(x-1.5,466,3,24,'@deck'),C(x,464,4.5,'@lit'),C(x,464,10,'@glow')]
for x,y,n in [(30,510,6),(360,514,5),(640,509,7),(980,513,5),(1240,509,6),(1600,514,6),(1900,509,5),(2260,512,8)]: b.append(wave(x,y,n,'@wave',4,22,5))
out('city',b)

# ---- the piece of sky beside the headline
b=[C(196,56,34,'@moon'),'<g fill="@crater">'+'<circle cx="184" cy="46" r="6"/><circle cx="206" cy="64" r="8"/><circle cx="190" cy="72" r="4"/></g>']
def cloud(x,y,k,c): return f'<path d="M{x} {y}h{120*k:.0f}a{13*k:.0f} {13*k:.0f} 0 0 0 0 -{26*k:.0f}h-{14*k:.0f}a{22*k:.0f} {22*k:.0f} 0 0 0 -{42*k:.0f} -{10*k:.0f}a{17*k:.0f} {17*k:.0f} 0 0 0 -{28*k:.0f} {10*k:.0f}h-{36*k:.0f}a{13*k:.0f} {13*k:.0f} 0 0 0 0 {26*k:.0f}Z" fill="{c}"/>'
b+= [cloud(206,96,.8,'@cloud'),cloud(36,58,.62,'@cloud2')]
def spark(x,y,s): return P(f'M{x} {y-s}Q{x} {y} {x+s} {y}Q{x} {y} {x} {y+s}Q{x} {y} {x-s} {y}Q{x} {y} {x} {y-s}Z','@star')
b+= [spark(140,24,9),spark(282,34,7),C(20,24,2.2,'@star'),C(96,86,2,'@star'),C(118,64,1.6,'@star'),C(250,14,2,'@star'),C(306,74,2.2,'@star')]
out('sky',b,320,110)
