"""Write only Benedetta's card and skill-name keys. Run from the source root."""
import json
import re
from pathlib import Path

root = Path(__file__).resolve().parents[1]
path = root / 'text/champion.i18n'
data = json.loads(path.read_text())
rows = (root / 'tools/benedetta.txt').read_text().strip().splitlines()
assert len(rows)==48
labels = dict(zip("abcdefgh", ("100% AD", "155% AD", "60–104 + 50% AD",
                                 "40–73 + 45% AD", "80–146 + 70% AD",
                                 "18–40 + 20% ", "40% AD", "70% AD")))
def card(line, bonus):
    def term(v):
        k=v[1]
        text=labels[k]+(bonus if k=='f' else '')
        return '<i#asset/base/ui/banpick/champion_stat_icon:ad_0><#ff9028ff>'+text+'<>'
    out=re.sub(r'\$([a-h])',term,line)
    out=re.sub(r'\{([^{}]+)\}',r'<#ffb900ff>\1<>',out)
    assert not any(x in out for x in ('{','}','$','�'))
    assert out.count('<#')==out.count('<>')
    return out
locales=set()
for i in range(0,48,6):
    lang,hero,bonus,*labels_local=rows[i].split('|')
    locales.add(lang)
    assert len(labels_local)==5
    st=data[lang]
    st['skill_name']['mlbb_benedetta']=dict(zip(('attack','passive','skill1','skill2','ult'),labels_local))
    body=[card(v,bonus) for v in rows[i+1:i+6]]
    for j in range(1,5):
        body[j]='<#5ad0e6ff>'+labels_local[j]+'<> — '+body[j]
    st['description']['mlbb_benedetta']=dict(name=hero,**dict(zip(('attack','passive','skill','skill2','ult'),body)))
assert locales==set(data)
path.write_text(json.dumps(data,indent=2,ensure_ascii=False)+'\n')
