"""Use the same numbers and color tokens in each region."""
import json,re
from pathlib import Path
from collections import Counter
root=Path(__file__).resolve().parents[1]
p=root/'text/champion.i18n'
db=json.loads(p.read_text())
cards=(root/'source/thamuz/cards.txt').read_text().strip().splitlines()
table={cards[k].split('|')[0]: (cards[k].split('|')[1:],cards[k+1:k+6]) for k in range(0,len(cards),6)}
values=dict(ad='100% AD',chance='10–60%',step='10',delay='0.75s',lava='23–67 + 30% AD',speed='+25%',window='3s',slow='30%',one='1s',hit='34–67 + 45% AD',spin='9–20 + 15% B',half='0.5s',four='4',**{'return':'50%'},jump='66–121 + 55% B',mild='25%',two='2s',burst='82–159 + 50% AD',nine='9s',hp='130–262 + min(75, 25% X)',haste='+50%',pulse='10–21 + 10% B',heal='1.5%',lock='0.4s')
units={'en':('bonus AD','bonus HP'),'fr':('AD bonus','PV bonus'),'ru':('доп. атаки','доп. ОЗ'),'ja':('追加攻撃力','追加HP'),'ko':('추가 공격력','추가 체력'),'vi':('công vật lý cộng thêm','máu cộng thêm'),'zh-hans':('额外物攻','额外生命'),'zh-hant':('額外物攻','額外生命')}
def paint(m):
 k=m[1];v=values[k].replace(' B',' '+units[lang][0]).replace(' X',' '+units[lang][1])
 if v.endswith('s') and v[-2].isdigit():v=v[:-1]+{'ko':'초','ja':'秒','zh-hant':'秒','zh-hans':'秒','vi':' giây','ru':' с','fr':' s'}.get(lang,'s')
 if lang in ['ru','fr','vi']:v=v.replace('.',',')
 physical=k in ('ad','hit','jump','spin','burst','pulse','return')
 col='ff9028ff' if physical else 'ef5350ff' if k in ('slow','mild') else '76df9cff' if k in ('hp','heal') else 'ffb900ff'
 prefix='<i#asset/base/ui/banpick/champion_stat_icon:ad_0>' if physical and k!='return' else ''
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
 data['description']['mlbb_thamuz']=desc
 data['skill_name']['mlbb_thamuz']=dict(zip(['attack','passive','skill1','skill2','ult'],titles))
p.write_text(json.dumps(db,ensure_ascii=False,indent=2)+'\n')
