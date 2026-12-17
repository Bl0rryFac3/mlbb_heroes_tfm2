"""Use the same numbers and color tokens in each region."""
import json,re
from pathlib import Path
from collections import Counter
root=Path(__file__).resolve().parents[1]
p=root/'text/champion.i18n'
db=json.loads(p.read_text())
cards=(root/'source/hylos/cards.txt').read_text().strip().splitlines()
table={cards[k].split('|')[0]: (cards[k].split('|')[1:],cards[k+1:k+6]) for k in range(0,len(cards),6)}
values=dict(ad='100% AD',speed='50%',staff='140–217 + 70% AP',stun='0.8s',ring='30–52 + 20% AP',slow='3%',attack='4%',amp='5%',duration='2.5s',price='10–21',floor='25%',road='20%',entry='50%',haste='35%',heal='3%',half='50%')
def paint(m):
 k=m[1];v=values.get(k,k)
 if v.endswith('s'):
  v=v[:-1]+{'ko':'초','ja':'秒','zh-hant':'秒','zh-hans':'秒','vi':' giây','ru':' с','fr':' s'}.get(lang,'s')
 if lang in ['ru','fr','vi']:v=v.replace('.',',')
 col='ffb900ff'
 if k in ('heal','half','price','floor','50','1'):col='76df9cff'
 if k in ('staff','ring','amp'):col='a974ffff'
 if k=='ad':col='ff9028ff'
 if k in ('slow','attack','stun','entry','road'):col='ef5350ff'
 icon='ad' if k=='ad' else 'ap' if k in ('staff','ring') else ''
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
 data['description']['mlbb_hylos']=desc
 data['skill_name']['mlbb_hylos']=dict(zip(['attack','passive','skill1','skill2','ult'],titles))
p.write_text(json.dumps(db,ensure_ascii=False,indent=2)+'\n')
