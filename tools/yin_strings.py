import json,re
from pathlib import Path
file=Path(__file__).resolve().parents[1]/'text/champion.i18n'
text=json.loads(file.read_text(encoding='utf8'))
# Ordinary champion contact and Lieh contact use total AD. The host prints base cooldowns.
moves={
'en':(
'Gain 30% fading Move Speed for 3s. Against champions, the next punch deals {p} physical damage and the shockwave deals {l}. A landed punch cuts the cooldown by 2.8s. [Lieh] Slams in one direction up to 9 times, slowing by 35%. Each hit deals {f} to champions, the last deals {e}.',
'Dash through champions for {d} physical damage and take 15% less damage for 2s on hit. After 1s the ring follows for {r} and stuns for 0.6s. [Lieh] Kicks champions back for {k}. The ring deals {b}.'),
'zh-hans':(
'移速提高30%，在3秒内逐渐衰减。下次重拳对英雄造成{p}物理伤害，拳风再造成{l}。重拳命中可缩短2.8秒冷却。[烈] 朝同一方向连砸至多9次，减速35%。每次对英雄造成{f}，最后一击改为{e}。',
'突进对英雄造成{d}物理伤害，命中英雄后2秒内减伤15%。1秒后金环追上，造成{r}并眩晕0.6秒。[烈] 将英雄踢退，造成{k}，金环造成{b}。'),
'zh-hant':(
'移速提高30%，在3秒內逐漸衰減。下次重拳對英雄造成{p}物理傷害，拳風再造成{l}。重拳命中可縮短2.8秒冷卻。[烈] 朝同一方向連砸至多9次，緩速35%。每次對英雄造成{f}，最後一擊改為{e}。',
'突進對英雄造成{d}物理傷害，命中英雄後2秒內減傷15%。1秒後金環追上，造成{r}並暈眩0.6秒。[烈] 將英雄踢退，造成{k}，金環造成{b}。'),
'ko':(
'이동 속도가 30% 증가했다가 3초에 걸쳐 감소한다. 다음 펀치는 영웅에게 {p}, 충격파는 {l}의 물리 피해를 준다. 펀치 적중 시 쿨타임이 2.8초 줄어든다. [리에] 한 방향으로 최대 9회 내려쳐 35% 둔화시킨다. 영웅에게 매회 {f}, 마지막에는 {e}의 피해를 준다.',
'돌진해 영웅에게 {d}의 물리 피해를 주고 적중 시 2초간 받는 피해가 15% 줄어든다. 1초 뒤 고리가 따라와 {r}의 피해를 주고 0.6초간 기절시킨다. [리에] 영웅을 걷어차 밀어낸다. 발차기 피해는 {k}, 고리 피해는 {b}다.'),
'ja':(
'移動速度が30%上昇し、3秒かけて元に戻る。次の拳は敵ヒーローに{p}、衝撃波は{l}の物理ダメージを与える。拳が命中するとCDが2.8秒短縮される。[リエ] 同じ方向を最大9回叩き、35%減速させる。対ヒーローダメージは各{f}、最後は{e}。',
'突進で敵ヒーローに{d}の物理ダメージを与え、命中時に2秒間被ダメージを15%軽減する。1秒後に輪が追いつき、{r}のダメージと0.6秒のスタンを与える。[リエ] 敵ヒーローを蹴り飛ばす。蹴りは{k}、輪は{b}。'),
'fr':(
'Gagne 30% de vitesse de déplacement, bonus qui décroît en 3 s. Contre les héros, le prochain coup inflige {p} dégâts physiques et l’onde {l}. Si le coup touche, le délai baisse de 2,8 s. [Lieh] Frappe jusqu’à 9 fois dans la même direction et ralentit de 35%. Dégâts aux héros par coup {f}, dernier coup {e}.',
'Fonce et inflige {d} dégâts physiques aux héros touchés. S’il en touche un, les dégâts subis baissent de 15% pendant 2 s. Après 1 s, l’anneau inflige {r} et étourdit pendant 0,6 s. [Lieh] Repousse les héros d’un coup de pied qui inflige {k}. L’anneau inflige {b}.'),
'ru':(
'Скорость движения растёт на 30% и плавно снижается за 3 с. Следующий удар наносит героям {p} физ. урона, волна ещё {l}. Попадание кулаком сокращает откат на 2,8 с. [Лие] Бьёт до 9 раз в одном направлении и замедляет на 35%. Урон героям за удар {f}, за последний {e}.',
'Рывок наносит героям {d} физ. урона. При попадании по герою входящий урон снижается на 15% на 2 с. Через 1 с кольцо наносит {r} и оглушает на 0,6 с. [Лие] Удар ногой отбрасывает героев и наносит {k}, кольцо наносит {b}.'),
'vi':(
'Tăng 30% tốc chạy, giảm dần trong 3 giây. Đòn đấm kế tiếp gây {p} sát thương vật lý lên tướng, sóng xung kích gây thêm {l}. Đấm trúng giảm 2,8 giây hồi chiêu. [Lieh] Đập tối đa 9 lần theo một hướng, làm chậm 35%. Mỗi lần gây {f} lên tướng, lần cuối gây {e}.',
'Lướt tới gây {d} sát thương vật lý lên tướng. Nếu trúng tướng, giảm 15% sát thương phải chịu trong 2 giây. Sau 1 giây, vòng vàng đuổi theo gây {r} và làm choáng 0,6 giây. [Lieh] Đá lùi tướng địch, gây {k}. Vòng vàng gây {b}.')}


def add(key,labels,attack,passive,ult):
    name,b,p,c,d,r=labels.split('|')
    t=text[key]
    t['skill_name']['mlbb_yin']=dict(attack=b,passive=p,skill1=c,skill2=d,ult=r)
    ad='<i#asset/base/ui/banpick/champion_stat_icon:ad_0>'
    def dmg(x):return ad+'<#ff9028ff>'+x+'<>'
    vals={k:dmg(str(x)+' + '+str(y)+'% AD') for k,x,y in zip('plfedrkb',[18,65,26,65,42,52,60,72],[140,85,40,80,50,65,75,80])}
    def title(x):return '<#5ad0e6ff>'+x+'<>'
    def mark(s,green=()):
        def paint(m):
            x=m.group()
            color='76df9cff' if x in green else 'ef5350ff' if x in ['35%', '0.6','0,6'] else 'ffb900ff'
            return '<#'+color+'>'+x+'<>'
        s=re.sub(r'[0-9]+(?:[.,][0-9]+)?%?',paint,s)
        s=re.sub(r'\[([^\]]+)\]',lambda m:title(m[1]),s)
        return s.format(**vals)
    s1,s2=moves[key]
    t['description']['mlbb_yin']=dict(name=name,attack=attack.replace('@',dmg('100% AD')),passive=title(p)+'  '+mark(passive,['8%','4%']),skill=title(c)+'  '+mark(s1),skill2=title(d)+'  '+mark(s2),ult=title(r)+'  '+mark(ult,['12%']))
add('en','Yin|Basic Attack|Leave It to Me|Charged Punch|Instant Blast|My Turn','Punches for @ physical damage.','With no allied champion within 70 units, Yin deals 20% more damage and heals for 8% of skill damage to champions, up to 4% of max HP per cast. Healing is halved against lesser units.','After 0.5s, takes one enemy champion into his domain for up to 8s. Lieh gains 12 Armor and Magic Resist inside. If he kills that enemy, he restores 12% max HP, refreshes both skills and stays as Lieh for 8s.')
add('zh-hans','寅|普通攻击|交给我吧|蓄力重拳|瞬发冲击|轮到我了','挥拳造成@物理伤害。','70范围内没有其他友方英雄时，伤害提高20%。技能对英雄造成伤害时，回复伤害量8%的生命，每次施放最多回复最大生命值的4%。攻击小兵和普通野怪时回复减半。','0.5秒后将一名敌方英雄带入领域，最多持续8秒。烈在领域内获得12点物理和魔法防御。若亲手击杀目标，回复12%最大生命值，刷新两个技能并维持烈形态8秒。')
add('zh-hant','寅|普通攻擊|交給我吧|蓄力重拳|瞬發衝擊|輪到我了','揮拳造成@物理傷害。','70範圍內沒有其他友方英雄時，傷害提高20%。技能對英雄造成傷害時，回復傷害量8%的生命，每次施放最多回復最大生命值的4%。攻擊小兵和普通野怪時回復減半。','0.5秒後將一名敵方英雄帶入領域，最多持續8秒。烈在領域內獲得12點物理和魔法防禦。若親手擊殺目標，回復12%最大生命值，刷新兩個技能並維持烈形態8秒。')
add('ko','인|기본 공격|내게 맡겨|충전 펀치|순간 돌진|내 차례다','주먹으로 @의 물리 피해를 준다.','반경 70 안에 다른 아군 챔피언이 없으면 피해량이 20% 증가합니다. 스킬로 챔피언에게 입힌 피해의 8%만큼 체력을 회복합니다. 회복량은 스킬당 최대 체력의 4%까지이며 미니언과 일반 몬스터에게는 절반만 적용됩니다.','0.5초 뒤 적 챔피언 하나를 최대 8초간 영역에 가둡니다. 리에는 영역 안에서 방어력과 마법 저항력이 12 증가합니다. 직접 처치하면 최대 체력의 12%를 회복하고 두 스킬을 초기화하며 8초간 변신을 유지합니다.')
add('ja','イン|通常攻撃|俺に任せろ|チャージパンチ|瞬撃|俺の番だ','拳で@の物理ダメージを与える。','半径70以内に他の味方チャンピオンがいないと与ダメージが20%増加。スキルで敵チャンピオンに与えたダメージの8%分のHPを回復する。1回の上限は最大HPの4%。ミニオンと通常のモンスターへの回復量は半減する。','0.5秒後、敵チャンピオン1体を最大8秒間領域に引き込む。領域内でリエの物理・魔法防御が12上昇。自ら対象を倒すと最大HPの12%を回復し、両スキルが再使用可能になり、変身が8秒間続く。')
add('fr','Yin|Attaque de base|Je m’en charge|Poing chargé|Ruée éclair|À mon tour','Un coup de poing inflige @ de dégâts physiques.','Sans autre champion allié dans un rayon de 70, Yin inflige 20% de dégâts en plus et récupère 8% des dégâts de compétence infligés aux champions, dans la limite de 4% de ses PV max par utilisation. Soins réduits de moitié contre les sbires et monstres ordinaires.','Après 0,5 s, emmène un champion ennemi dans son domaine pour 8 s au plus. Lieh y gagne 12 points d’armure et de résistance magique. S’il tue sa cible, il récupère 12% de ses PV max, réinitialise ses deux compétences et reste transformé 8 s.')
add('ru','Инь|Базовая атака|Предоставь это мне|Заряженный удар|Мгновенный рывок|Мой ход','Удар кулаком наносит @ физического урона.','Если в радиусе 70 нет других союзных чемпионов, Инь наносит на 20% больше урона и восстанавливает 8% урона от умений по чемпионам, но не более 4% макс. здоровья за применение. Против миньонов и обычных монстров лечение вдвое слабее.','Через 0,5 с переносит вражеского чемпиона в свои владения на срок до 8 с. Там Лие получает 12 ед. брони и сопротивления магии. Убив цель, он восстанавливает 12% макс. здоровья, сбрасывает перезарядку обоих умений и сохраняет облик на 8 с.')
add('vi','Yin|Đánh thường|Để tôi lo|Đấm Tích Lực|Lướt Tức Thời|Đến lượt ta','Đấm mục tiêu, gây @ sát thương vật lý.','Khi không có tướng đồng minh khác trong phạm vi 70, Yin gây thêm 20% sát thương và hồi máu bằng 8% sát thương kỹ năng gây lên tướng, tối đa 4% máu tối đa mỗi lần dùng chiêu. Lượng hồi máu giảm một nửa khi đánh lính và quái thường.','Sau 0,5 giây, đưa một tướng địch vào lãnh địa tối đa 8 giây. Lieh được cộng 12 giáp và kháng phép trong lãnh địa. Nếu tự tay hạ mục tiêu, Lieh hồi 12% máu tối đa, làm mới cả hai kỹ năng và giữ dạng này thêm 8 giây.')
file.write_text(json.dumps(text,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
