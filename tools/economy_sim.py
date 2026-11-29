"""Референсная симуляция экономики для GDD.md (реальные монеты, бот «жадный»: покупает актив высшего доступного тира). Запуск: python3 economy_sim.py"""
import math, random, statistics as st
TIERS = {
 1: dict(lo=1500,    hi=9000,    noi=0.0220, ltv=0.00, spr=0.000, tax=0.05, sigma=0.004),
 2: dict(lo=35e3,    hi=90e3,    noi=0.0085, ltv=0.60, spr=0.035, tax=0.10, sigma=0.004),
 3: dict(lo=400e3,   hi=1.0e6,   noi=0.0085, ltv=0.60, spr=0.030, tax=0.15, sigma=0.004),
 4: dict(lo=6e6,     hi=15e6,    noi=0.0080, ltv=0.55, spr=0.030, tax=0.18, sigma=0.004),
 5: dict(lo=90e6,    hi=250e6,   noi=0.0075, ltv=0.50, spr=0.025, tax=0.20, sigma=0.004),
 6: dict(lo=1.5e9,   hi=4e9,     noi=0.0070, ltv=0.50, spr=0.025, tax=0.22, sigma=0.004),
 7: dict(lo=25e9,    hi=60e9,    noi=0.0065, ltv=0.45, spr=0.020, tax=0.24, sigma=0.004),
 8: dict(lo=400e9,   hi=1.5e12,  noi=0.0060, ltv=0.40, spr=0.020, tax=0.25, sigma=0.004),
}
UNLOCK_NW = {1:0,2:15e3,3:150e3,4:1.5e6,5:20e6,6:300e6,7:5e9,8:80e9}
FEE=0.03
DSR=0.70
def sal_tax(g):
    br=[(2000,.10),(5000,.20),(15000,.30),(1e18,.38)];t=0;p=0
    for lim,r in br:
        if g>p: t+=(min(g,lim)-p)*r
        p=lim
    return t
def run(seed, child_cost=350, salary=3200, living=2200, cash=2000, act=0.35, ticks=9000, events=True, verbose=False, unlock=UNLOCK_NW, win_n=3):
    rnd=random.Random(seed)
    infl=0.03; base=0.05; R=1.0
    crisis=0; child=False
    snap={}; liq=0; bankrupt=False; card=0.0; assets=[]; escaped=None; cons=0; first={}; win=None; peak_pass=0
    sal=salary
    for t in range(1,ticks+1):
        infl=max(0,min(.12, infl+0.08*(0.03-infl)+rnd.gauss(0,0.004)))
        base=max(.02,min(.12, base+0.025*(0.03+infl-base)+rnd.gauss(0,0.002)))
        pm=infl/12; d=1/(1+pm)
        R*= (1+0.9*pm)*d
        sal*= (1+0.9*pm)*d if escaped is None else 1
        cm=1.0
        if events:
            if crisis>0:
                crisis-=1
                cm=0.85+0.15*(1-crisis/18)
            elif rnd.random()<0.005:
                crisis=18
                for a in assets: a['val']*=0.80
        passive=0; cashflow=0
        for a in assets:
            a['val']*=(1+0.95*pm+rnd.gauss(0,TIERS[a['tier']]['sigma']))*d
            vac=0.0 if rnd.random()<0.03 else 1.0
            noi=a['noi0']*R*vac*cm*(1.10 if escaped else 1.0)
            intr=0; prin=0
            if a['loan']>0:
                intr=a['loan']*a['rate']/12
                prin=0.0
                a['loan']=a['loan']*d
                if a['loan']<1: a['loan']=0
            tx=TIERS[a['tier']]['tax']*max(0,noi-intr)
            net=noi-intr-tx
            passive+=net; cashflow+=net-prin
        lv=living+(child_cost if child else 0)
        if events:
            if not child and rnd.random()<0.004 and t<400: child=True
            if rnd.random()<0.015: cash-=1.0*lv   # emergency
        s=sal if escaped is None else 0
        cash+= s-sal_tax(s) - lv + cashflow
        if card>0:
            cash-=card*0.024
            pay=min(card,max(0,cash-lv)*0.5)
            card-=pay; cash-=pay
        dep=max(0,base-0.04)/12
        cash*= d*(1+dep) if cash>0 else 1
        if cash<0:
            card+=-cash; cash=0
        lim=3*lv
        while card>lim and assets:
            o=min(assets,key=lambda a:(a['tier'],a['val']))
            cash+=o['val']*0.85-o['loan']; assets.remove(o); liq+=1
            pay=min(card,max(0,cash)); card-=pay; cash-=pay
            if cash<0: card+=-cash; cash=0
        if card>lim and not assets: bankrupt=True; break
        if escaped is None:
            cons = cons+1 if passive>=lv else 0
            if cons>=3: escaped=t; cash+=6*lv
        nw=cash-card+sum(a['val']-a['loan'] for a in assets)
        unl=[i for i in TIERS if (i==1 or nw>=unlock[i]) and (i<=3 or escaped is not None)]
        if rnd.random()<act:
            slots=6+2*max(unl)
            for i in sorted(unl,reverse=True):
                p=TIERS[i]
                n_have=sum(1 for a in assets if a['tier']==i)
                if i==8 and n_have>=win_n: continue
                price=math.exp(rnd.uniform(math.log(p['lo']),math.log(p['hi'])))*rnd.uniform(0.92,1.10)
                ltv=p['ltv']; reserve=lv*2; fee=FEE*price
                eq=price*(1-ltv)+fee
                if cash-reserve<eq:
                    if ltv==0: continue
                    l2=1-(cash-reserve-fee)/price
                    if l2>ltv: continue
                    ltv=l2; eq=price*(1-ltv)+fee
                if len(assets)>=slots:
                    old=[a for a in assets if a['tier']<i and t-a['bought']>=12]
                    if not old: continue
                    o=min(old,key=lambda a:(a['tier'],a['val']))
                    cash+=o['val']*(1-FEE)-o['loan']; assets.remove(o)
                    if cash-reserve<eq: continue
                rate=base+p['spr']; loan=price*ltv; r=rate/12
                pm0=loan*r
                inc=(sal-sal_tax(sal) if escaped is None else 0)+sum(a["noi0"]*R for a in assets)*(1.10 if escaped else 1.0)
                if sum(a['loan']*a['rate']/12 for a in assets)+pm0>DSR*inc: continue
                pmt=loan*r
                cash-=eq
                assets.append(dict(tier=i,val=price,loan=loan,noi0=price*p['noi']/R,rate=rate,pmt=pmt,bought=t))
                first.setdefault(i,t); snap.setdefault(i,(nw,passive,lv,cash))
                break
        n8=sum(1 for a in assets if a['tier']==8)
        if n8>=win_n and win is None: win=t; break
        if verbose and t%100==0: print(t,round(nw),round(passive),round(lv),len(assets),escaped)
    return dict(liq=liq,bankrupt=bankrupt,snap=snap,esc=escaped,first=first,win=win,nw=nw,pass_=passive,infl=infl)
def summary(n=40,**kw):
    r=[run(s,**kw) for s in range(1,n+1)]
    out={}
    out['esc']=[x['esc'] or 99999 for x in r]
    for k in range(2,9): out[f'T{k}']=[x['first'].get(k,99999) for x in r]
    out['win']=[x['win'] or 99999 for x in r]
    return {k:(round(st.median(v)),min(v),max(v), round(sorted(v)[int(len(v)*0.1)]),round(sorted(v)[int(len(v)*0.9)])) for k,v in out.items()}
if __name__=="__main__":
    for k,v in summary().items(): print(k,v)
