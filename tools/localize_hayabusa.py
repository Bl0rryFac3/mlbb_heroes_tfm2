"""Add Hayabusa's cards to the eight shipped locales."""
import json
import re
from pathlib import Path

PATH = Path(__file__).resolve().parents[1] / 'text/champion.i18n'
ID = 'mlbb_hayabusa'
CARDS = {
    'en': ('Hayabusa', 'Basic Attack', 'Ninjutsu: Trace of Shadow', 'Ninjutsu: Phantom Shuriken', 'Ninjutsu: Quad Shadow', 'Ougi: Shadow Kill', (
        'Cuts the target for 100% AD physical damage.',
        'Basics and non-ultimate skills that remove enemy HP leave a Shadow Mark for 6s, up to four. Each mark increases Hayabusa’s damage to that target by 5%. Hayabusa stores up to 100 Energy and recovers 10 per second.',
        'Throws three returning shuriken, each dealing 72 + 60% AD physical damage. Later hits deal 30% damage to the same target, or 50% to jungle monsters. Hits that remove HP slow by 30% for 1.2s and restore 10 Energy against champions or jungle monsters. Grants 3% Spell Vamp. Costs 30 Energy. Cooldown 4.5s.',
        'Dashes until he hits an enemy champion or reaches the end of the dash. Sends out up to four shadows for 5s. An attached shadow deals 40 + 30% AD physical damage and slows by 35% for 1.5s. Swap to an active shadow to consume it and take 1s off Phantom Shuriken. Swapping to an attached shadow repeats its damage. Costs 25 Energy on the first dash. Cooldown 16s.',
        'Vanishes and strikes up to six times for 18 + 20% AD physical damage per slash. Prioritizes marked enemies, consuming one mark to add 12 + 15% AD. Remaining strikes can spread among nearby enemies. Costs no Energy. Cooldown 32s.',
    )),
    'zh-hans': ('隼', '普通攻击', '忍术·影迹', '忍术·幻影手里剑', '忍术·四方影', '奥义·影杀', (
        '斩击目标，造成100% AD物理伤害。',
        '普攻和非大招技能扣除敌方生命值时，施加持续6秒的影印，最多四层。每层使隼对该目标的伤害提高5%。能量上限100，每秒回复10点。',
        '掷出三枚会返回的手里剑，每枚造成72 + 60% AD物理伤害。后续命中同一目标只造成30%伤害，对野怪为50%。扣除生命值时使目标减速30%，持续1.2秒；命中英雄或野怪时回复10点能量。获得3%技能吸血。消耗30点能量，冷却4.5秒。',
        '冲刺至命中敌方英雄或到达终点，放出最多四个影子，持续5秒。附身的影子造成40 + 30% AD物理伤害，并使目标减速35%，持续1.5秒。换位会消耗所选影子并减少幻影手里剑1秒冷却；换到附身影子时再次造成其伤害。首次冲刺消耗25点能量，冷却16秒。',
        '消失并最多斩击六次，每次造成18 + 20% AD物理伤害。优先攻击带影印的敌人，每消耗一层额外造成12 + 15% AD。其余斩击可分散到附近敌人身上。不消耗能量，冷却32秒。',
    )),
    'zh-hant': ('隼', '普通攻擊', '忍術・影跡', '忍術・幻影手裏劍', '忍術・四方影', '奧義・影殺', (
        '斬擊目標，造成100% AD物理傷害。',
        '普攻與非大絕技能扣除敵方生命值時，施加持續6秒的影印，最多四層。每層使隼對該目標的傷害提高5%。能量上限100，每秒回復10點。',
        '擲出三枚會返回的手裏劍，每枚造成72 + 60% AD物理傷害。後續命中同一目標只造成30%傷害，對野怪為50%。扣除生命值時使目標緩速30%，持續1.2秒；命中英雄或野怪時回復10點能量。獲得3%技能吸血。消耗30點能量，冷卻4.5秒。',
        '衝刺至命中敵方英雄或到達終點，放出最多四個影子，持續5秒。附身的影子造成40 + 30% AD物理傷害，並使目標緩速35%，持續1.5秒。換位會消耗所選影子並減少幻影手裏劍1秒冷卻；換到附身影子時再次造成其傷害。首次衝刺消耗25點能量，冷卻16秒。',
        '消失並最多斬擊六次，每次造成18 + 20% AD物理傷害。優先攻擊帶影印的敵人，每消耗一層額外造成12 + 15% AD。其餘斬擊可分散到附近敵人身上。不消耗能量，冷卻32秒。',
    )),
    'ko': ('하야부사', '기본 공격', '인술: 그림자의 흔적', '인술: 환영 수리검', '인술: 네 그림자', '오의: 그림자 베기', (
        '대상을 베어 100% AD의 물리 피해를 줍니다.',
        '기본 공격이나 궁극기 이외의 스킬로 적의 체력을 깎으면 6초간 그림자 표식을 하나 남깁니다. 최대 네 개까지 중첩되며, 표식 하나당 해당 대상에게 주는 피해가 5% 증가합니다. 기력은 최대 100이며 초당 10을 회복합니다.',
        '되돌아오는 수리검 세 개를 던져 각각 72 + 60% AD의 물리 피해를 줍니다. 같은 대상에 대한 후속 명중은 30%, 정글 몬스터에게는 50%의 피해를 줍니다. 체력을 깎으면 1.2초간 30% 둔화시키며, 챔피언이나 정글 몬스터에게 적중하면 기력을 10 회복합니다. 스킬 흡혈 3%를 얻습니다. 기력 30 소모. 재사용 대기시간 4.5초.',
        '적 챔피언과 부딪히거나 최대 거리에 도달할 때까지 돌진하고 최대 네 개의 그림자를 5초간 남깁니다. 달라붙은 그림자는 40 + 30% AD의 물리 피해를 주고 1.5초간 35% 둔화시킵니다. 그림자와 위치를 바꾸면 그 그림자가 사라지고 환영 수리검의 재사용 대기시간이 1초 줄어듭니다. 달라붙은 그림자로 이동하면 같은 피해를 다시 줍니다. 첫 돌진에 기력 25 소모. 재사용 대기시간 16초.',
        '모습을 감추고 최대 여섯 번 베어 공격마다 18 + 20% AD의 물리 피해를 줍니다. 표식이 있는 적을 우선 공격하고, 표식 하나를 소모해 12 + 15% AD의 추가 피해를 줍니다. 남은 공격은 주변 적에게 분산될 수 있습니다. 기력을 소모하지 않습니다. 재사용 대기시간 32초.',
    )),
    'ja': ('ハヤブサ', '通常攻撃', '忍術・影の痕跡', '忍術・幻影手裏剣', '忍術・四影', '奥義・影斬り', (
        '斬りつけ、100% ADの物理ダメージを与える。',
        '通常攻撃と奥義以外のスキルで敵のHPを減らすと、影の印を6秒間付ける。最大4個。印1個につき、その敵に与えるダメージが5%増える。気力は最大100で、毎秒10回復する。',
        '戻ってくる手裏剣を3枚投げ、1枚につき72 + 60% ADの物理ダメージを与える。同じ敵への2回目以降の命中は30%、ジャングルモンスターには50%のダメージ。HPを減らした敵を1.2秒間30%スローにし、チャンピオンかジャングルモンスターなら気力が10回復する。スキル吸血3%を得る。気力30消費。クールダウン4.5秒。',
        '敵チャンピオンに当たるか最大距離に達するまでダッシュし、最大4体の影を5秒間残す。敵に取りついた影は40 + 30% ADの物理ダメージを与え、1.5秒間35%スローにする。影に移動するとその影が消え、幻影手裏剣のクールダウンが1秒短縮される。敵に取りついた影に移動すると同じダメージを再び与える。最初のダッシュは気力25消費。クールダウン16秒。',
        '姿を消して最大6回斬り、1回につき18 + 20% ADの物理ダメージを与える。印のある敵を優先し、印を1個消費して12 + 15% ADの追加ダメージを与える。残りの斬撃は近くの敵に分散することがある。気力消費なし。クールダウン32秒。',
    )),
    'fr': ('Hayabusa', 'Attaque de base', 'Ninjutsu de la trace d’ombre', 'Ninjutsu du shuriken fantôme', 'Ninjutsu des quatre ombres', 'Ougi de la lame d’ombre', (
        'Entaille la cible et inflige 100% AD de dégâts physiques.',
        'Les attaques de base et les compétences hors ultime qui retirent des PV laissent une marque d’ombre pendant 6 s, jusqu’à quatre. Chaque marque augmente de 5% les dégâts de Hayabusa contre cette cible. Il dispose de 100 points d’énergie et en récupère 10 par seconde.',
        'Lance trois shurikens qui reviennent, chacun infligeant 72 + 60% AD de dégâts physiques. Les impacts suivants infligent 30% des dégâts à la même cible, ou 50% aux monstres de la jungle. Un impact qui retire des PV ralentit de 30% pendant 1,2 s et rend 10 points d’énergie contre un champion ou un monstre de la jungle. Confère 3% de vol de vie sur les compétences. Coût 30 points. Recharge 4,5 s.',
        'Fonce jusqu’à toucher un champion ennemi ou atteindre la portée maximale, puis projette jusqu’à quatre ombres pendant 5 s. Une ombre qui se fixe à un ennemi inflige 40 + 30% AD de dégâts physiques et le ralentit de 35% pendant 1,5 s. Se téléporter vers une ombre la consomme et réduit de 1 s la recharge du shuriken fantôme. Une ombre fixée inflige de nouveau ses dégâts. Le premier déplacement coûte 25 points. Recharge 16 s.',
        'Disparaît et frappe jusqu’à six fois, infligeant 18 + 20% AD de dégâts physiques par coup. Les ennemis marqués sont prioritaires. Chaque coup marqué consomme une marque pour infliger 12 + 15% AD de dégâts supplémentaires. Les coups restants peuvent se répartir entre les ennemis proches. Sans coût en énergie. Recharge 32 s.',
    )),
    'ru': ('Хаябуса', 'Базовая атака', 'Ниндзюцу «След тени»', 'Ниндзюцу «Призрачный сюрикен»', 'Ниндзюцу «Четыре тени»', 'Оуги «Теневой разрез»', (
        'Рассекает цель, нанося 100% AD физического урона.',
        'Базовые атаки и обычные умения, отнимающие здоровье, оставляют теневую метку на 6 с. На цели может быть до четырёх меток. Каждая повышает урон Хаябусы по ней на 5%. Запас энергии до 100, восстанавливается по 10 в секунду.',
        'Бросает три возвращающихся сюрикена. Каждый наносит 72 + 60% AD физического урона. Повторные попадания по той же цели наносят 30% урона, по лесным монстрам — 50%. Попадание с потерей здоровья замедляет на 30% на 1,2 с и восстанавливает 10 энергии против чемпиона или лесного монстра. Даёт 3% вампиризма умений. Затраты 30 энергии. Перезарядка 4,5 с.',
        'Совершает рывок до первого вражеского чемпиона или предела дальности и выпускает до четырёх теней на 5 с. Прикрепившаяся тень наносит 40 + 30% AD физического урона и замедляет на 35% на 1,5 с. Переход к тени расходует её и сокращает перезарядку сюрикена на 1 с. Если тень прикреплена, урон повторяется. Первый рывок стоит 25 энергии. Перезарядка 16 с.',
        'Исчезает и наносит до шести ударов по 18 + 20% AD физического урона. Приоритет у врагов с метками. Каждый удар расходует одну метку, добавляя 12 + 15% AD урона. Остальные удары могут распределяться между ближайшими врагами. Не тратит энергию. Перезарядка 32 с.',
    )),
    'vi': ('Hayabusa', 'Đánh thường', 'Nhẫn thuật: Dấu ấn bóng tối', 'Nhẫn thuật: Phi tiêu ảo ảnh', 'Nhẫn thuật: Tứ ảnh', 'Áo nghĩa: Ảnh sát', (
        'Chém mục tiêu, gây 100% AD sát thương vật lý.',
        'Đòn đánh thường và kỹ năng ngoài chiêu cuối làm mất máu địch sẽ để lại một Dấu ấn bóng tối trong 6 giây, tối đa bốn dấu. Mỗi dấu tăng 5% sát thương Hayabusa gây lên mục tiêu đó. Tối đa 100 nội năng, hồi 10 mỗi giây.',
        'Ném ba phi tiêu quay về, mỗi chiếc gây 72 + 60% AD sát thương vật lý. Những lần trúng tiếp theo gây 30% sát thương lên cùng mục tiêu, hoặc 50% với quái rừng. Nếu làm mất máu, đòn trúng làm chậm 30% trong 1,2 giây và hồi 10 nội năng khi trúng tướng hoặc quái rừng. Nhận 3% hút máu kỹ năng. Tốn 30 nội năng. Hồi chiêu 4,5 giây.',
        'Lướt đến khi chạm tướng địch hoặc hết tầm, rồi phóng tối đa bốn bóng trong 5 giây. Bóng bám lên địch gây 40 + 30% AD sát thương vật lý và làm chậm 35% trong 1,5 giây. Đổi chỗ với một bóng sẽ tiêu hao bóng đó và giảm 1 giây hồi chiêu Phi tiêu ảo ảnh. Đổi chỗ với bóng bám địch gây lại sát thương của bóng. Lần lướt đầu tốn 25 nội năng. Hồi chiêu 16 giây.',
        'Biến mất rồi chém tối đa sáu lần, mỗi nhát gây 18 + 20% AD sát thương vật lý. Ưu tiên địch có dấu ấn, tiêu hao một dấu để gây thêm 12 + 15% AD. Các nhát còn lại có thể chia sang địch gần đó. Không tốn nội năng. Hồi chiêu 32 giây.',
    )),
}


def highlight(text):
    pattern = r'\d+ \+ \d+% AD|\d+% AD|\d+(?:[.,]\d+)?%|\d+(?:[.,]\d+)?(?: ?s\b| ?초| ?秒| ?giây| ?с\b)'
    return re.sub(pattern, lambda m: f'<#{"ff9028ff" if "AD" in m[0] else "ffb900ff"}>{m[0]}<>', text)


def main():
    data = json.loads(PATH.read_text())
    assert set(data) == set(CARDS)
    for lang, (hero, basic, passive, s1, s2, ult, cards) in CARDS.items():
        titles = (basic, passive, s1, s2, ult)
        entries = {'name': hero}
        for i, (slot, line) in enumerate(zip(('attack', 'passive', 'skill', 'skill2', 'ult'), cards, strict=True)):
            entries[slot] = (f'<#5ad0e6ff>{titles[i]}<> — ' if i else '') + highlight(line)
        assert all(v.count('<#') == v.count('<>') for v in entries.values()), lang
        data[lang]['description'][ID] = entries
        data[lang]['skill_name'][ID] = dict(zip(('attack', 'passive', 'skill1', 'skill2', 'ult'), titles, strict=True))
    PATH.write_text(json.dumps(data, ensure_ascii=False, indent=2) + '\n')


if __name__ == '__main__':
    main()
