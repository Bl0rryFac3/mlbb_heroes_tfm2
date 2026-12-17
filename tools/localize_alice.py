"""Use the same numbers and color tokens in each region."""
import json,re
from pathlib import Path
from collections import Counter
root=Path(__file__).resolve().parents[1]
p=root/'text/champion.i18n'
db=json.loads(p.read_text())
cards=(root/'source/alice/cards.txt').read_text().strip().splitlines()
table={cards[k].split('|')[0]: (cards[k].split('|')[1:],cards[k+1:k+6]) for k in range(0,len(cards),6)}
values=dict(ad='100% AD',four='4s',speed='+8%',half='0.5s',pulse='10–21 + 18% AP',percent='0.5–1.6%',heal='9–20',extra='3%',cap='32–65',orb='52–96 + 45% AP',sweep='82–170 + 65% AP',slow='70%',one='1s',triple='3×',delay='1.5s',penalty='50%',guard='50%',land='140–294 + 110% AP',hp='15%')
recasts={'en':'Scarlet Shadow','fr':'Ombre écarlate','ja':'紅の影','ko':'핏빛 그림자','ru':'Алая тень','vi':'Huyết Ảnh','zh-hans':'猩红之影','zh-hant':'猩紅之影'}
def paint(m):
 k=m[1];v=recasts[lang] if k=='recast' else values[k]
 if k in ('four','half','one','delay'):v=v[:-1]+{'ko':'초','ja':'秒','zh-hant':'秒','zh-hans':'秒','vi':' giây','ru':' с','fr':' s'}.get(lang,'s')
 if lang in ['ru','fr','vi']:v=v.replace('.',',')
 col='ffb900ff'
 if k=='ad':col='ff9028ff'
 if k in ('pulse','sweep','land','hp','orb','percent'):col='a974ffff'
 if k in ('slow','penalty'):col='ef5350ff'
 if k in ('heal','extra'):col='76df9cff'
 if k=='triple':v={'zh-hant':'3倍','zh-hans':'3倍','ja':'3倍','ko':'3배','vi':'3 lần','fr':'3 fois'}.get(lang,v)
 if k=='recast':col='5ad0e6ff'
 icon='ad' if k=='ad' else 'ap' if k in ('pulse','sweep','orb','land') else ''
 prefix=f'<i#asset/base/ui/banpick/champion_stat_icon:{icon}_0>' if icon else ''
 return prefix+f'<#{col}>{v}<>'
for lang,data in db.items():
 names,lines=table[lang]
 hero,*titles=names
 assert len(titles)==5 and len(lines)==5
 desc={'name':hero}
 for j,(slot,line) in enumerate(zip(['attack','passive','skill','skill2','ult'],lines)):
  assert Counter(re.findall(r'{(\w+)}',line))==Counter(re.findall(r'{(\w+)}',table['en'][1][j])),(lang,slot)
  v=(f'<#5ad0e6ff>{titles[j]}<> — ' if j else '')+re.sub(r'{(\w+)}',paint,line)
  assert v.count('<#')==v.count('<>') and '{' not in v and '}' not in v
  desc[slot]=v
 data['description']['mlbb_alice']=desc
 data['skill_name']['mlbb_alice']=dict(zip(['attack','passive','skill1','skill2','ult'],titles))
p.write_text(json.dumps(db,ensure_ascii=False,indent=2)+'\n')
