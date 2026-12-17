"""Use the same numbers and color tokens in each region."""
import json,re
from pathlib import Path
from collections import Counter
root=Path(__file__).resolve().parents[1]
p=root/'text/champion.i18n'
db=json.loads(p.read_text())
cards=(root/'source/helcurt/cards.txt').read_text().strip().splitlines()
table={cards[k].split('|')[0]: (cards[k].split('|')[1:],cards[k+1:k+6]) for k in range(0,len(cards),6)}
values=dict(ad='100% AD',prowl='15%',pause='3s',heal='30% AD',grace='0.75s',burst='50%',duration='4s',window='3s',fog='2s',fogcd='10s',blink='60–115 + 70% AD',slow='60%',rate='3×',fear='0.6s',cap='5',reload='1.5s',dart='64–130 + 50% bonus AD',camp='70%',night='3s',haste='40%')
bonus={'en':'bonus AD','zh-hans':'额外物理攻击','zh-hant':'額外物理攻擊','ko':'추가 공격력','ja':'追加物理攻撃','fr':'AD supplémentaires','ru':'доп. физ. атаки','vi':'công vật lý cộng thêm'}
def paint(m):
 k=m[1];v=values.get(k,k)
 if v.endswith('s'):
  v=v[:-1]+{'ko':'초','ja':'秒','zh-hant':'秒','zh-hans':'秒','vi':' giây','ru':' с','fr':' s'}.get(lang,'s')
 if lang in ['ru','fr','vi']:v=v.replace('.',',')
 if k=='dart':v=v.replace('bonus AD',bonus[lang])
 col='ffb900ff'
 if k=='heal':col='76df9cff'
 if k in ('ad','blink','dart','camp'):col='ff9028ff'
 if k in ('slow','fear'):col='ef5350ff'
 icon='ad' if k in ('ad','blink','dart') else ''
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
 data['description']['mlbb_helcurt']=desc
 data['skill_name']['mlbb_helcurt']=dict(zip(['attack','passive','skill1','skill2','ult'],titles))
p.write_text(json.dumps(db,ensure_ascii=False,indent=2)+'\n')
