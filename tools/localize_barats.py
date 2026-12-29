"""Barats cards. Trample rounds once after combining its AD and HP terms."""
import json,re
from pathlib import Path
TABLE={
'en':(
'Barats','Basic Attack','Big Guy','So-Called Teamwork','Missile “Expert”','Detona’s Welcome',
'Bites for 100% AD physical damage. At 10 stacks, Trample hits nearby enemies for 140% AD + 3.5% max HP and slows them by 40% for 0.2s. Structures take a normal bite.',
'Each enemy unit that loses HP to a skill grants a stack for 12s, up to 10. Each stack grows Detona and adds 4/6/8/10 Armor and Magic Resistance at levels 1/5/8/11. At 10, gain 20% control resistance. Trample hits refresh the timer.',
'Sprays oil for 20 + 3% of Barats’s max HP. Fire hits the same area for 40 + 70% AD, halved against jungle monsters. Big Guy widens the cone. Cooldown 7s.',
'Two missiles land for 35 + 35% AD and slow by 40% for 1s. After 0.5s the exhaust deals the same damage and pushes enemies back toward the launch point. Cooldown 11s.',
'Charges and bites the first champion for 40 + 35% AD + 1% max HP. Swallows them for 1.2s and fills Big Guy. Spitting them into a wall or another enemy champion deals 65 + 55% AD + 3% max HP nearby and stuns for 1s. Cooldown 26s, halved on a miss.'),
'zh-hans':(
'巴拉特','普通攻击','大块头','所谓的合作','导弹“专家”','德托纳的款待',
'撕咬目标，造成100% AD伤害。叠满10层后改为践踏，对周围敌人造成140% AD + 3.5%最大生命值伤害，并使其减速40%，持续0.2秒。对建筑仍使用撕咬。',
'技能每使一个敌方单位损失生命值，获得1层，持续12秒，最多10层。每层使德托纳变大，并在1/5/8/11级时增加4/6/8/10点护甲和魔抗。满层时获得20%韧性，践踏命中可刷新持续时间。',
'向扇形区域喷油，造成20 + 3%最大生命值伤害。随后点燃该区域，造成40 + 70% AD伤害，对野怪减半。层数越多，范围越大。冷却7秒。',
'两枚导弹落地，共造成35 + 35% AD伤害并使敌人减速40%，持续1秒。0.5秒后，尾焰再次造成相同伤害，并将敌人推向发射点。冷却11秒。',
'冲向前方，咬住首个敌方英雄，造成40 + 35% AD + 1%最大生命值伤害。吞下目标1.2秒并叠满被动。吐出时若撞到墙壁或另一名敌方英雄，对周围造成65 + 55% AD + 3%最大生命值伤害并眩晕1秒。冷却26秒，未命中时减半。'),
'zh-hant':(
'巴拉特','普通攻擊','大塊頭','所謂的合作','飛彈「專家」','德托納的款待',
'撕咬目標，造成100% AD傷害。疊滿10層後改為踐踏，對周圍敵人造成140% AD + 3.5%最大生命值傷害，並緩速40%，持續0.2秒。對建築仍使用撕咬。',
'技能每使一個敵方單位損失生命值，獲得1層，持續12秒，最多10層。每層使德托納變大，並在1/5/8/11級時增加4/6/8/10點護甲和魔抗。滿層時獲得20%韌性，踐踏命中可刷新持續時間。',
'向扇形區域噴油，造成20 + 3%最大生命值傷害。接著點燃該區域，造成40 + 70% AD傷害，對野怪減半。層數越多，範圍越大。冷卻7秒。',
'兩枚飛彈落地，共造成35 + 35% AD傷害並緩速40%，持續1秒。0.5秒後，尾焰再次造成相同傷害，並將敵人推向發射點。冷卻11秒。',
'向前衝刺，咬住第一名敵方英雄，造成40 + 35% AD + 1%最大生命值傷害。吞下目標1.2秒並疊滿被動。吐出時若撞到牆壁或另一名敵方英雄，對周圍造成65 + 55% AD + 3%最大生命值傷害並暈眩1秒。冷卻26秒，未命中時減半。'),
'ko':(
'바라츠','기본 공격','덩치 자랑','환상의 호흡','미사일 “전문가”','데토나의 환영 인사',
'적을 물어 100% AD의 피해를 줍니다. 10중첩에서는 발을 굴러 주변에 140% AD + 최대 체력의 3.5% 피해를 주고 0.2초간 40% 둔화시킵니다. 구조물은 그대로 물어뜯습니다.',
'스킬로 체력을 깎은 적 유닛 하나당 12초간 1중첩을 얻습니다(최대 10중첩). 중첩마다 데토나가 커지고 방어력과 마법 저항력이 1/5/8/11레벨에 4/6/8/10씩 증가합니다. 최대 중첩 시 강인함이 20% 증가하며 발 구르기 적중 시 지속 시간이 갱신됩니다.',
'부채꼴로 기름을 뿜어 20 + 최대 체력의 3% 피해를 줍니다. 이어서 불을 붙여 40 + 70% AD의 피해를 줍니다. 몬스터에게는 화염 피해가 절반으로 감소합니다. 중첩에 따라 범위가 넓어집니다. 재사용 대기시간 7초.',
'미사일 두 발이 함께 떨어져 35 + 35% AD의 피해를 주고 1초간 40% 둔화시킵니다. 0.5초 후 분사 화염이 같은 피해를 주고 적을 발사 지점 쪽으로 밀어냅니다. 재사용 대기시간 11초.',
'돌진해 처음 만난 적 챔피언에게 40 + 35% AD + 최대 체력의 1% 피해를 줍니다. 1.2초간 삼키고 최대 중첩을 얻습니다. 뱉은 적이 벽이나 다른 적 챔피언과 부딪히면 주변에 65 + 55% AD + 최대 체력의 3% 피해를 주고 1초간 기절시킵니다. 재사용 대기시간 26초. 빗나가면 절반으로 줄어듭니다.'),
'ja':(
'バラッツ','通常攻撃','ビッグガイ','息の合った連携','ミサイルの「名手」','デトナのおもてなし',
'噛みついて100% ADのダメージを与える。10スタック時は踏みつけで周囲に140% AD + 最大HPの3.5%のダメージを与え、0.2秒間40%減速させる。建造物には噛みつく。',
'スキルでHPを減らした敵ユニット1体につき、12秒間1スタックを獲得（最大10）。スタックごとにデトナが大きくなり、物理防御と魔法防御がレベル1/5/8/11で4/6/8/10上がる。最大時は行動妨害耐性が20%上がり、踏みつけが命中すると持続時間が更新される。',
'扇状に油を吐き、20 + 最大HPの3%のダメージを与える。続いて油に火をつけ、40 + 70% ADのダメージを与える。野生モンスターへの炎のダメージは半減。スタックに応じて範囲が広がる。CD 7秒。',
'ミサイル2発の着弾で合計35 + 35% ADのダメージを与え、1秒間40%減速させる。0.5秒後、噴射炎が同じダメージを与え、敵を発射地点に向けて押し戻す。CD 11秒。',
'突進して最初の敵チャンピオンに40 + 35% AD + 最大HPの1%のダメージを与える。1.2秒間飲み込み、スタックが最大になる。吐き出した敵が壁か別の敵チャンピオンに当たると周囲に65 + 55% AD + 最大HPの3%のダメージを与え、1秒間スタンさせる。CD 26秒。外すと半減。'),
'fr':(
'Barats','Attaque de base','Poids lourd','Travail d’équipe','« Expert » en missiles','Bienvenue chez Detona',
'Mord pour 100% AD. À 10 cumuls, le Piétinement inflige 140% AD + 3,5% des PV max autour de Detona et ralentit de 40% pendant 0,2 s. Il mord toujours les bâtiments.',
'Chaque ennemi qui perd des PV à cause d’une compétence donne un cumul pendant 12 s (max. 10). Chaque cumul fait grandir Detona et ajoute 4/6/8/10 en armure et en résistance magique aux niveaux 1/5/8/11. À 10, la ténacité augmente de 20%. Toucher avec Piétinement renouvelle la durée.',
'Crache de l’huile en cône pour 20 + 3% des PV max, puis l’enflamme pour 40 + 70% AD. Le feu inflige moitié moins aux monstres. Le cône grandit avec les cumuls. Recharge 7 s.',
'Les deux missiles infligent ensemble 35 + 35% AD et ralentissent de 40% pendant 1 s. Après 0,5 s, le souffle inflige les mêmes dégâts et repousse vers le point de tir. Recharge 11 s.',
'Charge et mord le premier champion pour 40 + 35% AD + 1% des PV max. L’avale pendant 1,2 s et gagne tous ses cumuls. Si la cible recrachée heurte un mur ou un autre champion ennemi, inflige 65 + 55% AD + 3% des PV max en zone et étourdit 1 s. Recharge 26 s, réduite de moitié en cas d’échec.'),
'ru':(
'Баратс','Базовая атака','Здоровяк','Командная работа','Ракетный «эксперт»','Приём Детоны',
'Укус наносит 100% AD. При 10 зарядах топот наносит 140% AD + 3,5% макс. ОЗ врагам рядом и замедляет их на 40% на 0,2 с. Строения Детона кусает как обычно.',
'За каждого врага, потерявшего ОЗ от навыка, Баратс получает заряд на 12 с (до 10). Каждый заряд увеличивает Детону и даёт 4/6/8/10 ед. брони и магической защиты на уровнях 1/5/8/11. При 10 зарядах стойкость растёт на 20%, а попадание топотом обновляет время действия.',
'Плюёт маслом по конусу на 20 + 3% макс. ОЗ, затем поджигает его на 40 + 70% AD. Огонь наносит монстрам половину урона. Заряды расширяют конус. Перезарядка 7 с.',
'Две ракеты вместе наносят 35 + 35% AD и замедляют на 40% на 1 с. Через 0,5 с струя газа наносит такой же урон и отбрасывает врагов к месту запуска. Перезарядка 11 с.',
'В рывке кусает первого чемпиона на 40 + 35% AD + 1% макс. ОЗ. Глотает его на 1,2 с и получает все заряды. При столкновении выплюнутой цели со стеной или другим вражеским чемпионом наносит 65 + 55% AD + 3% макс. ОЗ по области и оглушает на 1 с. Перезарядка 26 с, при промахе вдвое меньше.'),
'vi':(
'Barats','Đánh thường','Khổng Lồ','Phối Hợp Ăn Ý','“Chuyên Gia” Tên Lửa','Detona Tiếp Đón',
'Cắn mục tiêu gây 100% AD. Khi đủ 10 cộng dồn, Giậm Chân gây 140% AD + 3,5% máu tối đa lên địch xung quanh và làm chậm 40% trong 0,2 giây. Vẫn cắn công trình như thường.',
'Mỗi đơn vị địch mất máu do kỹ năng cho 1 cộng dồn trong 12 giây, tối đa 10. Mỗi cộng dồn giúp Detona lớn hơn và tăng 4/6/8/10 Giáp và Kháng Phép ở cấp 1/5/8/11. Khi đủ 10, nhận 20% kháng hiệu ứng. Giậm Chân trúng địch sẽ làm mới thời gian.',
'Phun dầu hình quạt gây 20 + 3% máu tối đa, sau đó đốt cháy gây 40 + 70% AD. Quái rừng chịu một nửa sát thương lửa. Phạm vi tăng theo cộng dồn. Hồi chiêu 7 giây.',
'Hai tên lửa cùng đáp xuống gây tổng cộng 35 + 35% AD và làm chậm 40% trong 1 giây. Sau 0,5 giây, luồng khí gây cùng lượng sát thương và đẩy địch về điểm phóng. Hồi chiêu 11 giây.',
'Lao tới cắn tướng địch đầu tiên gây 40 + 35% AD + 1% máu tối đa. Nuốt mục tiêu trong 1,2 giây và nhận đủ cộng dồn. Nếu mục tiêu bị nhả trúng tường hoặc một tướng địch khác, gây 65 + 55% AD + 3% máu tối đa quanh điểm va chạm và choáng 1 giây. Hồi chiêu 26 giây, giảm một nửa nếu trượt.'),
}
def paint(s):
 def col(m):
  v=m[0];color='ff9028ff' if 'AD' in v else '76df9cff' if re.search(r'HP|PV|生命|체력|体力|ОЗ|Máu|máu',v) else 'ffb900ff'
  prefix='<i#asset/base/ui/banpick/champion_stat_icon:ad_0>' if 'AD' in v else ''
  return prefix+f'<#{color}>{v}<>'
 return re.sub(r'\d+(?:[.,]\d+)?%? *(?:AD|(?:of Barats’s )?(?:max )?HP(?: tối đa)?|(?:des )?PV max|生命值上限|最大生命值|최대 체력|最大体力|макс\. ОЗ|máu tối đa|s\b|초|秒|giây|с\b)|\d+(?:[.,]\d+)?%?',col,s)
def main():
 p=Path(__file__).resolve().parents[1]/"text/champion.i18n";db=json.loads(p.read_text())
 assert set(TABLE)==set(db)
 for locale,d in db.items():
  name,*titles=TABLE[locale][:6]
  desc={'name':name}
  for j,(k,line) in enumerate(zip(['attack','passive','skill','skill2','ult'],TABLE[locale][6:],strict=True)):
   desc[k]=(f'<#5ad0e6ff>{titles[j]}<> — 'if j else '')+paint(line)
   assert desc[k].count('<#')==desc[k].count('<>') and re.sub('<[^>]+>|<>','',paint(line))==line
  d['description']['mlbb_barats']=desc
  d['skill_name']['mlbb_barats']=dict(zip(['attack','passive','skill1','skill2','ult'],titles,strict=True))
 p.write_text(json.dumps(db,ensure_ascii=False,indent=2)+'\n')
if __name__=='__main__':main()
