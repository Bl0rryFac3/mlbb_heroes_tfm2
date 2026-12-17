"""Use the same numbers and color tokens in each region."""
import json,re
from pathlib import Path
from collections import Counter
root=Path(__file__).resolve().parents[1]
p=root/'text/champion.i18n'
db=json.loads(p.read_text())
cards=(root/'source/novaria/cards.txt').read_text().strip().splitlines()
table={cards[k].split('|')[0]: (cards[k].split('|')[1:],cards[k+1:k+6]) for k in range(0,len(cards),6)}
values=dict(ad='100% AD',basic='62',slow='20%',tiers='8',meteor='72',pulse='8–19 + 12% AP',six='6',two='2s',maxslow='50%',boom='52–85 + 45% AP',four='4%',cap='60',fast='+80%',end='+30%',hold='5s',range='132',shot='62–106 + 55% AP',five='5%',step='25',gain='15%',limit='120%',wave='145',brief='0.75s')
recasts={'en':'Star Shatter','fr':'Fracas stellaire','ja':'スターブレイク','ko':'별의 파열','ru':'Раскол звезды','vi':'Phá Tinh','zh-hans':'碎星','zh-hant':'碎星'}
def paint(m):
 values['mult']={'en':'2.5×','fr':'2.5','ja':'2.5倍','ko':'2.5배'}.get(lang,'2.5')
 k=m[1];v=recasts[lang] if k=='recast' else values[k]
 if v.endswith('s'):v=v[:-1]+{'ko':'초','ja':'秒','zh-hant':'秒','zh-hans':'秒','vi':' giây','ru':' с','fr':' s'}.get(lang,'s')
 if lang in ['ru','fr','vi']:v=v.replace('.',',')
 col='ffb900ff'
 if k=='ad':col='ff9028ff'
 if k in ('pulse','shot','boom','four','five'):col='a974ffff'
 if k in ('slow','maxslow'):col='ef5350ff'
 if k=='recast':col='5ad0e6ff'
 icon='ad' if k=='ad' else 'ap' if k in ('pulse','shot','boom') else ''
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
 data['description']['mlbb_novaria']=desc
 data['skill_name']['mlbb_novaria']=dict(zip(['attack','passive','skill1','skill2','ult'],titles))
p.write_text(json.dumps(db,ensure_ascii=False,indent=2)+'\n')
