from pathlib import Path
import json
p=Path('text/champion.i18n')
d=json.loads(p.read_text())
import re
def markup(s):
 icon='<i#asset/base/ui/banpick/champion_stat_icon:'
 ap=icon+'ap_0><#a974ffff>'
 s=re.sub(r'\{([^{}]+)\}',r'<#ffb900ff>\1<>',s)
 for key,t in zip('@$#%&^',[icon+'ad_0><#ff9028ff>100% AD','<#76df9cff>24 + 20% AP',ap+'65–120 + 40% AP',ap+'110–198 + 75% AP',ap+'50–94 + 35% AP','<#76df9cff>85–129 + 8% MAX HP + 35% AP']):
  # Handle only original placeholder symbols. Percentage signs in text are literal.
  if key=='%':s=s.replace('~',t+'<>')
  elif key=='#':s=s.replace('!',t+'<>')
  else:s=s.replace(key,t+'<>')
 return s
rows=(Path(__file__).with_name('faramis.txt')).read_text().strip().splitlines()
for i in range(0,len(rows),6):
 l,name,*names=rows[i].split('|')
 lines=[markup(s.replace(' # ',' ! ').replace(' % ',' ~ ')) for s in rows[i+1:i+6]]
 d[l]['skill_name']['mlbb_faramis']=dict(zip(['attack','passive','skill1','skill2','ult'],names))
 d[l]['description']['mlbb_faramis']={'name':name,**dict(zip(['attack','passive','skill','skill2','ult'],[lines[0]]+[f'<#5ad0e6ff>{n}<> — {t}'for n,t in zip(names[1:],lines[1:])]))}
p.write_text(json.dumps(d,indent=2,ensure_ascii=False)+'\n')
