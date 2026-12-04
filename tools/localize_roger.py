"""Install Roger's two-form cards and audit their inline markup."""
import json
import re
from pathlib import Path

PATH = Path(__file__).resolve().parents[1] / 'text/champion.i18n'
ID = 'mlbb_roger'


def title(text):
    return f'<#5ad0e6ff>{text}<>'


def highlight(text):
    return re.sub(r'(?<![\w#])(\d+(?:[.,]\d+)?\s*\+\s*\d+\s*%[^.。]+?(?:AD|공격력|攻撃力|攻击力|攻擊力)|[-−]?\d+(?:[.,]\d+)?\s*(?:%|초|秒|s\b|giây|с\b))',
                  lambda match: f'<#{"ff9028" if "+" in match[0] else "ffb900"}ff>{match[0]}<>', text)


# Each locale has the five slot names and the six action names in gun / wolf pairs.
CARDS = {
'en': ('Roger', 'Basic Attack', 'Full Moon Curse',
 ('Open Fire', 'Lycan Pounce', "Hunter’s Steps", 'Bloodthirsty Howl', 'Wolf Transformation', 'Restore Human Form'),
 ('Fires at range 52 in human form or claws at range 24 in wolf form. Both deal 100% AD physical damage.',
  'Damaging attacks and skills add physical damage equal to 3% of the target’s current HP in human form or 3% of its missing HP in wolf form. The bonus applies once per target per action and is capped at 18 against lane minions and 30 against monsters. Towers take a normal basic attack.',
  'Fires a net for 45 + 25% AD and a bullet for 105 + 100% AD physical damage. The net slows by 35% for 0.9s. The bullet reduces Armor by 8 for 3s.',
  'Lunges at up to three enemies with brief damage protection. Deals 130 + 125% AD physical damage to the first target and 70% of that damage to each additional target. A champion kill or assist cuts the remaining Pounce cooldown by 60%.',
  'Gains 20% Move Speed and 20% Attack Speed for 2.5s in human form.',
  'Gains 25% Attack Speed for 4s in wolf form. While a visible enemy champion below 40% HP is nearby, also gains 30% Move Speed.',
  'Lunges and becomes a wolf. On landing, deals 75 + 65% AD physical damage and slows by 45% for 0.6s. Wolf form grants 10 Armor, 8 Magic Resistance and 8% Move Speed.',
  'Rolls back into human form and gains a shield of 110 + 60% bonus AD for 1.5s.'),
 ('Shared cooldown 8s.', 'Shared cooldown 10s.', 'Shared cooldown 8s.')),
'zh-hans': ('罗杰', '普通攻击', '满月诅咒',
 ('开火', '狼人扑击', '猎人步伐', '嗜血嚎叫', '狼人变身', '恢复人形'),
 ('人形开枪，射程52。狼形挥爪，射程24。均造成100% AD物理伤害。',
  '普攻和伤害技能附加物理伤害。人形按目标当前生命值的3%计算，狼形按目标已损失生命值的3%计算。每次行动对同一目标只触发一次，对小兵上限18，对野怪上限30。建筑仅承受普通攻击。',
  '依次发射捕猎网和子弹，分别造成45 + 25% AD及105 + 100% AD物理伤害。网使目标减速35%，持续0.9秒；子弹使其护甲降低8，持续3秒。',
  '扑向至多3名敌人，期间获得短暂伤害保护。对首个目标造成130 + 125% AD物理伤害，其他目标受到该伤害的70%。击杀或助攻使本技能剩余冷却缩短60%。',
  '人形提升20%移动速度和20%攻击速度，持续2.5秒。',
  '狼形提升25%攻击速度，持续4秒。附近有可见且生命值低于40%的敌方英雄时，额外提升30%移动速度。',
  '突进并化为狼人。着地时造成75 + 65% AD物理伤害，使敌人减速45%，持续0.6秒。狼形获得10护甲、8魔抗和8%移动速度。',
  '翻滚恢复人形，获得110 + 60%额外AD护盾，持续1.5秒。'),
 ('共用冷却8秒。', '共用冷却10秒。', '共用冷却8秒。')),
'zh-hant': ('羅傑', '普通攻擊', '滿月詛咒',
 ('開火', '狼人撲擊', '獵人步伐', '嗜血嚎叫', '狼人變身', '恢復人形'),
 ('人形開槍，射程52。狼形揮爪，射程24。均造成100% AD物理傷害。',
  '普攻和傷害技能附加物理傷害。人形按目標目前生命值的3%計算，狼形按目標已損失生命值的3%計算。每次行動對同一目標只觸發一次，對小兵上限18，對野怪上限30。建築僅承受普通攻擊。',
  '依序發射捕獵網和子彈，分別造成45 + 25% AD及105 + 100% AD物理傷害。網使目標緩速35%，持續0.9秒；子彈使其護甲降低8，持續3秒。',
  '撲向至多3名敵人，期間獲得短暫傷害保護。對首個目標造成130 + 125% AD物理傷害，其他目標受到該傷害的70%。擊殺或助攻使本技能剩餘冷卻縮短60%。',
  '人形提升20%移動速度和20%攻擊速度，持續2.5秒。',
  '狼形提升25%攻擊速度，持續4秒。附近有可見且生命值低於40%的敵方英雄時，額外提升30%移動速度。',
  '突進並化為狼人。著地時造成75 + 65% AD物理傷害，使敵人緩速45%，持續0.6秒。狼形獲得10護甲、8魔抗和8%移動速度。',
  '翻滾恢復人形，獲得110 + 60%額外AD護盾，持續1.5秒。'),
 ('共用冷卻8秒。', '共用冷卻10秒。', '共用冷卻8秒。')),
'ko': ('로저', '기본 공격', '보름달의 저주',
 ('사격 개시', '늑대의 도약', '사냥꾼의 발걸음', '피에 굶주린 포효', '늑대 변신', '인간 형태 복귀'),
 ('인간 형태에서는 사거리 52의 총을 쏘고, 늑대 형태에서는 사거리 24의 발톱으로 공격합니다. 모두 100% AD의 물리 피해를 입힙니다.',
  '기본 공격과 피해를 주는 스킬이 추가 물리 피해를 입힙니다. 인간 형태에서는 대상 현재 체력의 3%, 늑대 형태에서는 대상 잃은 체력의 3%입니다. 행동당 대상마다 한 번 적용되며 미니언에게는 최대 18, 몬스터에게는 최대 30입니다. 구조물에는 일반 기본 공격만 적용됩니다.',
  '그물과 탄환을 차례로 발사해 각각 45 + 25% AD와 105 + 100% AD의 물리 피해를 입힙니다. 그물은 0.9초간 35% 둔화시키고, 탄환은 3초간 방어력을 8 낮춥니다.',
  '잠시 피해로부터 보호받으며 적을 최대 세 명까지 덮칩니다. 첫 대상에게 130 + 125% AD의 물리 피해를, 추가 대상에게는 그 피해의 70%를 입힙니다. 챔피언 처치 또는 도움 시 남은 재사용 대기시간이 60% 감소합니다.',
  '인간 형태에서 2.5초간 이동 속도와 공격 속도가 각각 20% 증가합니다.',
  '늑대 형태에서 4초간 공격 속도가 25% 증가합니다. 주변에 체력이 40% 미만인 보이는 적 챔피언이 있으면 이동 속도가 30% 증가합니다.',
  '돌진해 늑대로 변신합니다. 착지할 때 75 + 65% AD의 물리 피해를 입히고 0.6초간 45% 둔화시킵니다. 늑대 형태에서는 방어력 10, 마법 저항력 8, 이동 속도 8%를 얻습니다.',
  '굴러 인간으로 돌아오며 1.5초간 110 + 추가 AD의 60%만큼 보호막을 얻습니다.'),
 ('공유 재사용 대기시간 8초.', '공유 재사용 대기시간 10초.', '공유 재사용 대기시간 8초.')),
'ja': ('ロジャー', '通常攻撃', '満月の呪い',
 ('オープンファイア', 'ライカンパウンス', '狩人の足取り', '血に飢えた遠吠え', '狼への変身', '人間形態へ戻る'),
 ('人間形態では射程52の銃で、狼形態では射程24の爪で、100% ADの物理ダメージを与える。',
  '通常攻撃とダメージを与えるスキルに追加物理ダメージが付く。人間形態では対象の現在HPの3%、狼形態では失ったHPの3%。1アクションにつき対象ごとに1回発動し、ミニオンに最大18、モンスターに最大30。建造物には通常攻撃のみが当たる。',
  '網と弾丸を連射し、それぞれ45 + 25% ADと105 + 100% ADの物理ダメージを与える。網は0.9秒間35%スロウを付与し、弾丸は3秒間物理防御を8下げる。',
  '短時間のダメージ保護を得て、最大3体の敵に飛びかかる。最初の敵には130 + 125% ADの物理ダメージ、それ以外にはその70%を与える。チャンピオンのキルまたはアシストで残りクールダウンが60%短縮される。',
  '人間形態で2.5秒間、移動速度と攻撃速度がそれぞれ20%上昇する。',
  '狼形態で4秒間、攻撃速度が25%上昇する。周囲に視界内かつHPが40%未満の敵チャンピオンがいる間、移動速度も30%上昇する。',
  '突進して狼に変身する。着地時に75 + 65% ADの物理ダメージを与え、0.6秒間45%スロウを付与する。狼形態は物理防御が10、魔法防御が8、移動速度が8%上昇する。',
  '転がって人間に戻り、1.5秒間110 + 増加ADの60%のシールドを得る。'),
 ('共有クールダウン8秒。', '共有クールダウン10秒。', '共有クールダウン8秒。')),
'fr': ('Roger', 'Attaque de base', 'Malédiction de la pleine lune',
 ('Ouvrir le feu', 'Bond lycan', 'Pas du chasseur', 'Hurlement sanguinaire', 'Transformation en loup', 'Retour à la forme humaine'),
 ('Tire à 52 de portée en forme humaine ou griffe à 24 de portée en forme de loup. Inflige 100 % AD en dégâts physiques dans les deux cas.',
  'Les attaques et compétences offensives ajoutent des dégâts physiques égaux à 3 % des PV actuels de la cible en forme humaine ou à 3 % de ses PV manquants en forme de loup. Une fois par cible et par action, avec un maximum de 18 contre les sbires et de 30 contre les monstres. Les tourelles subissent une attaque normale.',
  'Tire un filet puis une balle, pour 45 + 25 % AD et 105 + 100 % AD en dégâts physiques. Le filet ralentit de 35 % pendant 0,9 s. La balle retire 8 points d’armure pendant 3 s.',
  'Bondit sur trois ennemis au maximum avec une brève protection contre les dégâts. Inflige 130 + 125 % AD en dégâts physiques à la première cible et 70 % de ces dégâts à chaque cible supplémentaire. Une élimination ou une assistance sur un champion réduit de 60 % la recharge restante.',
  'Gagne 20 % de vitesse de déplacement et 20 % de vitesse d’attaque pendant 2,5 s en forme humaine.',
  'Gagne 25 % de vitesse d’attaque pendant 4 s en forme de loup et 30 % de vitesse de déplacement si un champion ennemi visible proche a moins de 40 % de ses PV.',
  'Bondit et prend sa forme de loup. À l’arrivée, inflige 75 + 65 % AD en dégâts physiques et ralentit de 45 % pendant 0,6 s. Le loup gagne 10 points d’armure, 8 points de résistance magique et 8 % de vitesse de déplacement.',
  'Fait une roulade, retrouve sa forme humaine et gagne un bouclier de 110 + 60 % de l’AD bonus pendant 1,5 s.'),
 ('Recharge partagée de 8 s.', 'Recharge partagée de 10 s.', 'Recharge partagée de 8 s.')),
'ru': ('Роджер', 'Базовая атака', 'Проклятие полной луны',
 ('Открыть огонь', 'Прыжок оборотня', 'Шаги охотника', 'Кровожадный вой', 'Превращение в волка', 'Возврат в облик человека'),
 ('Стреляет на дистанцию 52 в облике человека и бьёт когтями на дистанции 24 в облике волка. В обоих случаях наносит 100% AD физического урона.',
  'Атаки и наносящие урон умения добавляют физический урон. В облике человека это 3% текущего здоровья цели, в облике волка — 3% недостающего. Бонус срабатывает один раз на цель за действие, максимум 18 по миньонам и 30 по монстрам. По башням проходит обычная атака.',
  'Стреляет сетью и пулей, нанося соответственно 45 + 25% AD и 105 + 100% AD физического урона. Сеть замедляет на 35% на 0,9 с. Пуля снижает броню на 8 на 3 с.',
  'Прыгает к трём врагам максимум и ненадолго получает защиту от урона. Первая цель получает 130 + 125% AD физического урона, остальные — 70% этого урона. Убийство чемпиона или помощь сокращает оставшуюся перезарядку на 60%.',
  'В облике человека на 2,5 с повышает скорость передвижения и атаки на 20%.',
  'В облике волка на 4 с повышает скорость атаки на 25%. Если рядом есть видимый вражеский чемпион со здоровьем ниже 40%, скорость передвижения повышается на 30%.',
  'Делает рывок и превращается в волка. При приземлении наносит 75 + 65% AD физического урона и замедляет на 45% на 0,6 с. В облике волка получает 10 брони, 8 сопротивления магии и 8% скорости передвижения.',
  'Перекатывается, возвращается в облик человека и получает щит прочностью 110 + 60% бонусного AD на 1,5 с.'),
 ('Общая перезарядка 8 с.', 'Общая перезарядка 10 с.', 'Общая перезарядка 8 с.')),
'vi': ('Roger', 'Đòn đánh thường', 'Lời Nguyền Trăng Tròn',
 ('Khai Hỏa', 'Vồ Mồi', 'Bước Chân Thợ Săn', 'Tiếng Hú Khát Máu', 'Hóa Sói', 'Trở Về Dạng Người'),
 ('Dạng người bắn với tầm 52, dạng sói cào với tầm 24. Cả hai đều gây 100% AD sát thương vật lý.',
  'Đòn đánh và kỹ năng gây thêm sát thương vật lý bằng 3% máu hiện tại của mục tiêu ở dạng người hoặc 3% máu đã mất ở dạng sói. Mỗi hành động chỉ áp dụng một lần lên mỗi mục tiêu, tối đa 18 lên lính và 30 lên quái. Đòn lên trụ vẫn là đòn đánh thường.',
  'Bắn lưới rồi bắn đạn, lần lượt gây 45 + 25% AD và 105 + 100% AD sát thương vật lý. Lưới làm chậm 35% trong 0,9 giây. Đạn giảm 8 giáp trong 3 giây.',
  'Vồ tối đa ba kẻ địch và được bảo vệ khỏi sát thương trong chốc lát. Gây 130 + 125% AD sát thương vật lý lên mục tiêu đầu tiên và 70% lượng đó lên mỗi mục tiêu còn lại. Hạ gục hoặc hỗ trợ hạ gục tướng giảm 60% thời gian hồi còn lại.',
  'Ở dạng người, tăng 20% tốc chạy và 20% tốc đánh trong 2,5 giây.',
  'Ở dạng sói, tăng 25% tốc đánh trong 4 giây. Có thêm 30% tốc chạy khi gần một tướng địch đang trong tầm nhìn và còn dưới 40% máu.',
  'Lao tới và hóa sói. Khi đến nơi, gây 75 + 65% AD sát thương vật lý và làm chậm 45% trong 0,6 giây. Dạng sói có thêm 10 giáp, 8 kháng phép và 8% tốc chạy.',
  'Lộn người để trở về dạng người và nhận lá chắn bằng 110 + 60% AD cộng thêm trong 1,5 giây.'),
 ('Hồi chiêu chung 8 giây.', 'Hồi chiêu chung 10 giây.', 'Hồi chiêu chung 8 giây.')),
}



def main():
    data = json.loads(PATH.read_text())
    assert set(data) == set(CARDS)
    for lang, (hero, basic, passive, names, lines, clocks) in CARDS.items():
        entries = {'name': hero, 'attack': highlight(lines[0]), 'passive': f'{title(passive)} — {highlight(lines[1])}'}
        slots = ('skill', 'skill2', 'ult')
        for index, slot in enumerate(slots):
            a, b = index * 2, index * 2 + 1
            entries[slot] = f'{title(names[a])} — {highlight(lines[a + 2])}\n{title(names[b])} — {highlight(lines[b + 2])}\n{highlight(clocks[index])}'
        data[lang]['description'][ID] = entries
        data[lang]['skill_name'][ID] = {
            'attack': basic, 'passive': passive,
            **{slot: f'{names[2*i]} / {names[2*i+1]}' for i, slot in enumerate(('skill1', 'skill2', 'ult'))},
        }
        assert all(text.count('<#') == text.count('<>') for text in entries.values()), lang
    PATH.write_text(json.dumps(data, ensure_ascii=False, indent=2) + '\n')


if __name__ == '__main__':
    main()
