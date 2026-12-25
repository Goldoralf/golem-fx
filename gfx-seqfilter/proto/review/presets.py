import json,re,sys
t=open('/home/raph/code/golem-fx/gfx-seqfilter/README.md').read()
sec=t.split('## 6. Factory presets')[1]
js=sec.split('```json')[1].split('```')[0]
P=json.loads(js)
g=json.load(open('/home/raph/code/golem-fx/presets/genres.json'))
fam=g['families']
def subs(x):
    for k in ('subgenres','sub','subs'):
        if k in x: return [s if isinstance(s,str) else s['id'] for s in x[k]]
    return []
F={x['id']:set(subs(x)) for x in fam} if isinstance(fam,list) else {k:set(v if isinstance(v,list) else subs(v)) for k,v in fam.items()}
tags=set('vintage modern subtle extreme lo-fi wide dark bright warm aggressive dreamy tight'.split())
d={}
for p in P:
    e=[]
    if len(p['name'])>40: e.append('name>40')
    if len(p['desc'])>120: e.append('desc %d'%len(p['desc']))
    for ge in p['genres']:
        if ge not in F: e.append('genre '+ge)
    allsub=set().union(*[F.get(ge,set()) for ge in p['genres']])
    for s in p.get('subgenres',[]):
        if s not in allsub: e.append('sub '+s+(' (exists elsewhere: '+','.join(k for k in F if s in F[k])+')'))
    for tg in p.get('tags',[]):
        if tg not in tags: e.append('tag '+tg)
    if len(p.get('notes',''))>200: e.append('notes')
    for r in p['refs']:
        if len(r['why'])>80: e.append('why %d'%len(r['why']))
    if p.get('default'): d.setdefault((p['type'],p['inst']),[]).append(p['id'])
    if 'sync' in p['params'] and p.get('sync')!=p['params']['sync']: e.append('sync field')
    print(p['id'],e)
print(d, len(P))
