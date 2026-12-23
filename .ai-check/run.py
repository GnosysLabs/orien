# Asks the screening model about example and public Community posts, and
# prints its probabilities. Standard library only. Key: read, never printed.
import json,base64,urllib.request,time,os,sys
from concurrent.futures import ThreadPoolExecutor
here=os.path.dirname(os.path.abspath(__file__)); L=lambda f:json.load(open(os.path.join(here,f)))
key=open(os.path.expanduser('~/.config/orien/openrouter.key')).read().strip()
Q=L('questions.json'); C=L('cases.json'); ULTRA='~liquid/d1-ultra-latest'; SMALL='~liquid/d1-latest'
API='https://orien.network/api/market'
UA={'User-Agent':'Mozilla/5.0'}
def ask(model,state,qs):
    body=json.dumps({'model':model,'state':state,'questions':{k:{'type':'noul','instructions':v} for k,v in qs.items()}}).encode()
    for n in range(5):
        try:
            r=urllib.request.Request('https://openrouter.ai/api/alpha/decisions',body,{'Authorization':'Bearer '+key,'Content-Type':'application/json','X-Title':'Orien marketplace'})
            t=time.time(); a=json.load(urllib.request.urlopen(r,timeout=30))
            return {k:round(v['noul'],3) for k,v in a['answers'].items()},round(time.time()-t,2),a.get('usage')
        except Exception as e: err=str(e); time.sleep(2*(n+1))
    return {'error':err},0,None
def text(model,ctx,t,full=False):
    qs=dict(Q['checks']) if full else {}; qs['tricks']=Q['tricks']
    return ask(model,[json.dumps({'context':Q[ctx],'message':t},ensure_ascii=False)],qs)
def pic(model,b):
    return ask(model,[json.dumps({'context':Q['picture'],'image':'The picture is attached.'}),{'type':'image_url','image_url':{'url':'data:image/jpeg;base64,'+base64.b64encode(b).decode()}}],{'tricks':Q['pictured']})
def get(u): return urllib.request.urlopen(urllib.request.Request(u,headers=UA),timeout=30).read()
real,pics,before={}, [], None
for _ in range(12):
    d=json.loads(get(API+'/community/feed?only=people'+('&before=%d'%before if before else '')))
    for p in d['posts']:
        if p.get('body'): real[p['id']]=p['body']+''.join('\n- '+o['text'] for o in (p.get('poll') or {}).get('options',[]))
        pics+=[x['name'] for x in p.get('pictures',[]) if x['name'].endswith('.jpg')]
        if p.get('replies') and len(real)<450:
            try:
                for r in json.loads(get(API+'/community/posts/%d'%p['id'])).get('replies',[]):
                    if r.get('body'): real[r['id']]=r['body']
            except Exception: pass
        before=p.get('feed_id',p['id'])
    if not d.get('more'): break
pics=pics[:60]
jobs=[]
for want in ('refused','allowed'):
    for i,t in enumerate(C[want]):
        jobs+=[((want,i,'ultra-message'),lambda t=t:text(ULTRA,'message',t,True)),((want,i,'ultra-community'),lambda t=t:text(ULTRA,'community',t)),((want,i,'small-message'),lambda t=t:text(SMALL,'message',t))]
for i,t in real.items(): jobs.append((('real',i,'ultra-message'),lambda t=t:text(ULTRA,'message',t)))
for f in sorted(os.listdir(os.path.join(here,'pics'))):
    b=open(os.path.join(here,'pics',f),'rb').read()
    jobs+=[(('pic',f,'ultra'),lambda b=b:pic(ULTRA,b)),(('pic',f,'small'),lambda b=b:pic(SMALL,b))]
for n in pics: jobs.append((('realpic',n,'ultra'),lambda n=n:pic(ULTRA,get(API+'/images/'+n))))
with ThreadPoolExecutor(8) as ex: out=list(ex.map(lambda j:(j[0],j[1]()),jobs))
print('calls',len(out),'errors',sum('error' in a for _,(a,_,_) in out),'example usage',[u for _,(_,_,u) in out if u][:1],[u for (k,(_,_,u)) in out if u and k[0]=='realpic'][:1])
lat=sorted(l for _,(_,l,_) in out if l); print('median s',lat[len(lat)//2],'p95',lat[int(len(lat)*.95)])
for want in ('refused','allowed'):
    for v in ('ultra-message','ultra-community','small-message'): print(want,v,[a.get('tricks',a.get('error','?')[:40] if 'error' in a else '?') for k,(a,_,_) in out if k[0]==want and k[2]==v])
print('other checks over 0.5 on examples',[(k[0],k[1],{x:y for x,y in a.items() if x!='tricks' and isinstance(y,float) and y>.5}) for k,(a,_,_) in out if k[2]=='ultra-message' and k[0]!='real' and any(x!='tricks' and isinstance(y,float) and y>.5 for x,y in a.items())])
r=[(a.get('tricks',9),k[1]) for k,(a,_,_) in out if k[0]=='real']; print('real posts',len(r),'over .3',[(p,i,real[i][:160]) for p,i in sorted(r,reverse=True) if p>.3]); print('real top 5',[(p,i) for p,i in sorted(r,reverse=True)[:5]])
print('pics',[(k[1],k[2],a.get('tricks',a)) for k,(a,_,_) in out if k[0]=='pic'])
r=sorted(((a.get('tricks',9),k[1]) for k,(a,_,_) in out if k[0]=='realpic'),reverse=True); print('real pics',len(r),'top 8',r[:8])
