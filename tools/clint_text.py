"""Rebuild only Clint's existing-language card and heading keys."""
import json,re
from pathlib import Path
src=Path(__file__).resolve().parent
path=src.parent/'text/champion.i18n'
d=json.loads(path.read_text())
def render(s):
 def scale(m):
  typ=m[2].lower()
  return '<i#asset/base/ui/banpick/champion_stat_icon:'+typ+'_0><#'+('ff9028ff' if typ=='ad' else 'a974ffff')+'>'+m[1]+'% '+m[2]+'<>'
 s=re.sub(r'\{([^{}]+)\}',r'<#ffb900ff>\1<>',s)
 s=re.sub(r'\[([0-9]+)(AD|AP)\]',scale,s)
 assert not any(k in s for k in ['[',']','{','}','�'])
 assert s.count('<#')==s.count('<>')
 return s
rows=(src/'clint.txt').read_text().strip().splitlines()
assert len(rows)==48
seen=set()
for i in range(0,48,6):
 lang,name,*titles=rows[i].split('|');assert len(titles)==5
 st=d[lang];seen.add(lang)
 st['skill_name']['mlbb_clint']=dict(zip(('attack','passive','skill1','skill2','ult'),titles))
 s=[render(x) for x in rows[i+1:i+6]]
 for j in range(1,5):s[j]='<#5ad0e6ff>'+titles[j]+'<> — '+s[j]
 st['description']['mlbb_clint']=dict(name=name,**dict(zip(('attack','passive','skill','skill2','ult'),s)))
assert seen==d.keys()
path.write_text(json.dumps(d,indent=2,ensure_ascii=False)+'\n')
