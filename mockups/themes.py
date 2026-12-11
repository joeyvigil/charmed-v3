"""Builds web/src/themes.json (profile themes) from the Omarchy themes on this computer plus some well-known palettes.
Every text colour is checked: at least 4.5:1 contrast against what it sits on."""
import json,os,re,tomllib,glob
H=os.path.expanduser
def rgb(h): h=h.lstrip('#'); return [int(h[i:i+2],16) for i in (0,2,4)]
def hx(c): return '#'+''.join(f'{round(x):02x}' for x in c)
def lum(h):
    v=[x/255/12.92 if x/255<=.03928 else ((x/255+.055)/1.055)**2.4 for x in rgb(h)]; return .2126*v[0]+.7152*v[1]+.0722*v[2]
def cr(a,b): a,b=sorted((lum(a),lum(b)),reverse=True); return (a+.05)/(b+.05)
def mix(a,b,t): return hx([x+(y-x)*t for x,y in zip(rgb(a),rgb(b))])
def push(c,bg,want):
    to='#000000' if lum(bg)>.18 else '#ffffff'; t=0
    while cr(mix(c,to,t),bg)<want and t<1: t+=.04
    return mix(c,to,min(t,1))
def on(c,*pref):
    for p in pref:
        if cr(p,c)>=4.5: return p
    return max(('#000000','#ffffff'),key=lambda p:cr(p,c))
def make(name,bg,fg,accent,cols):
    fg=push(fg,bg,7); band=accent if cr(accent,bg)>=1.4 else push(accent,bg,1.6)
    sp=[]
    for c in cols:
        c=c if cr(c,bg)>=1.6 else push(c,bg,1.8)
        if c.lower() not in [x[0] for x in sp]: sp.append([c.lower(),on(c,bg,fg)])
    return dict(name=name,mode='Light' if lum(bg)>.4 else 'Dark',bg=bg.lower(),fg=fg,soft=push(mix(fg,bg,.35),bg,4.6),band=band.lower(),onBand=on(band,bg,fg),spines=sp)
T=[make('Charmed','#ffffff','#2d1b2e','#ff86a8',['#ff4f81','#f2b33d','#2f7f86','#8fc46a','#4a3a7a','#ff9d7a','#7d3148'])]
NAMES={'snow_black':'Snow Black','thegreek':'The Greek','nagai-poolside':'Poolside','rose-pine':'Rosé Pine Dawn','retro-82':'Retro 82','biscuit-de-mar-dark':'Biscuit de Mar','blueridge-dark':'Blue Ridge','all-hallows-eve':"All Hallows' Eve",'flexoki-light':'Flexoki'}
SKIP={'lumon'}  # named after the company in Severance
KEYS=['red','yellow','blue','green','magenta','orange','cyan']
for d in sorted(glob.glob(H('~/.local/share/omarchy/themes/*/')))+sorted(glob.glob(H('~/.config/omarchy/themes/*/'))):
    n=os.path.basename(d[:-1])
    if n in SKIP: continue
    f=next((d+x for x in ('colors.toml','alacritty.toml') if os.path.exists(d+x)),None)
    if not f: print('no colours:',n); continue
    c=tomllib.load(open(f,'rb'))
    if 'colors' in c: a=c['colors']; q=a['normal']; c={**q,'background':a['primary']['background'],'foreground':a['primary']['foreground'],'accent':q['blue'],'orange':a.get('bright',{}).get('yellow')}
    for i,k in enumerate(['red','green','yellow','blue','magenta','cyan'],1): c.setdefault(k,c.get(f'color{i}'))
    c.setdefault('orange',c.get('color11'))
    c={k:'#'+v[-6:] for k,v in c.items() if isinstance(v,str) and re.fullmatch(r'(#|0x)[0-9a-fA-F]{6}',v)}
    T.append(make(NAMES.get(n,n.replace('-',' ').title()),c['background'],c['foreground'],c.get('accent') or c['blue'],[c[k] for k in KEYS if c.get(k)]))
for n,bg,fg,a,s in [
 ('Osaka Jade','#111c18','#c1c497','#509475','ff5345 e5c736 509475 549e6a d2689c 2dd5b7'),
 ('Gruvbox Light','#fbf1c7','#3c3836','#d79921','cc241d d79921 458588 98971a b16286 d65d0e 689d6a'),
 ('Solarized Light','#fdf6e3','#586e75','#268bd2','dc322f b58900 268bd2 859900 d33682 cb4b16 2aa198'),
 ('Solarized Dark','#002b36','#93a1a1','#2aa198','dc322f b58900 268bd2 859900 d33682 cb4b16 2aa198'),
 ('Everforest Light','#fdf6e3','#5c6a72','#8da101','f85552 dfa000 3a94c5 8da101 df69ba f57d26 35a77c'),
 ('Tokyo Night Day','#e1e2e7','#3760bf','#2e7de9','f52a65 8c6c3e 2e7de9 587539 9854f1 b15c00 007197'),
 ('Ayu Light','#fcfcfc','#5c6166','#ffaa33','f07171 f2ae49 399ee6 86b300 a37acc fa8d3e 4cbf99'),
 ('One Light','#fafafa','#383a42','#4078f2','e45649 c18401 4078f2 50a14f a626a4 986801 0184bc'),
 ('Kanagawa Lotus','#f2ecbc','#545464','#b35b79','c84053 77713f 4d699b 6f894e b35b79 cc6d00 597b75'),
 ('Dracula','#282a36','#f8f8f2','#bd93f9','ff5555 f1fa8c bd93f9 50fa7b ff79c6 ffb86c 8be9fd'),
 ('One Dark','#282c34','#abb2bf','#61afef','e06c75 e5c07b 61afef 98c379 c678dd d19a66 56b6c2'),
 ("Synthwave '84",'#262335','#ffffff','#ff7edb','fe4450 fede5d 03edf9 72f1b8 ff7edb f97e72 b893ce'),
 ('Monokai','#272822','#f8f8f2','#a6e22e','f92672 e6db74 66d9ef a6e22e ae81ff fd971f a1efe4')]:
    T.append(make(n,bg,fg,a,['#'+x for x in s.split()]))
T=T[:1]+sorted(T[1:],key=lambda t:t['name'].lower())
for t in T:
    assert min(cr(t['fg'],t['bg']),cr(t['soft'],t['bg']),cr(t['onBand'],t['band']),*[cr(*x) for x in t['spines']])>=4.5 and len(t['spines'])>=2,t
assert len({t['name'] for t in T})==len(T)
json.dump(T,open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'../web/src/themes.json'),'w'),indent=1,ensure_ascii=False)
print(len(T),'themes,',sum(t['mode']=='Light' for t in T),'light;',', '.join(t['name'] for t in T))
