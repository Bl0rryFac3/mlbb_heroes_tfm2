"""Install Nolan's 1.1.229 champion cards in the eight shipped locales."""
import json
from pathlib import Path

PATH = Path(__file__).resolve().parents[1] / "text/champion.i18n"
ID = "mlbb_nolan"

# Each row contains the champion name, five localized labels, and five cards.
CARDS = {
    "en": ("Nolan", ("Basic Attack", "Dimensional Rift", "Expansion", "Gauge", "Fracture"), (
        "Slashes for 100% AD physical damage.",
        "Rifts last 4s. When two touch, they pull enemies toward the overlap and burst 0.3s later for 50 + 42% AD physical damage. A second burst within 1s deals 60% damage to the same target. Further bursts in that window deal no damage to it. Once per burst group, dealing HP damage restores 18 Energy against champions or jungle monsters, or 8 against minions alone. Nolan has 100 Energy and recovers 8 per second. After 5s outside champion combat, Cosmic Leap empowers his next landed basic against a unit to lunge, deal 120% AD physical damage, and leave a rift. Structures take a normal basic.",
        "Slashes a rectangle in front of Nolan for 55 + 55% AD physical damage. Leaves a rift at the first enemy hit or at the end of the slash on a miss. Costs 30 Energy. Cooldown 5s.",
        "Dashes in the chosen direction, dealing 25 + 30% AD physical damage once to each enemy in his path. Leaves a rift where he arrives. Costs 30 Energy. Cooldown 6.5s.",
        "Slashes three times. Each cut deals 32 + 20% AD physical damage and slows champions by 25% for 0.5s. The last cut activates three rifts and Nolan retreats. Cooldown 28s.",
    )),
    "zh-hans": ("诺兰", ("普通攻击", "次元裂隙", "裂隙扩张", "空间斩", "次元断裂"), (
        "挥刃造成100% AD物理伤害。",
        "裂隙持续4秒。两道裂隙相接时，将敌人拉向交点，并在0.3秒后爆发，造成50 + 42% AD物理伤害。同一目标在1秒内受到的第二次爆发伤害为60%，此后不再受到爆发伤害。每组爆发只回复一次能量，对英雄或野怪造成生命值伤害时回复18点，仅命中小兵时回复8点。诺兰上限为100点能量，每秒回复8点。脱离英雄战斗5秒后，宇宙跃击强化下一次命中单位的普攻，使他突进，造成120% AD物理伤害并留下裂隙。建筑仅承受普通攻击。",
        "斩击前方矩形范围，造成55 + 55% AD物理伤害。在首个命中的敌人处留下裂隙，落空时则留在斩击末端。消耗30点能量。冷却5秒。",
        "向指定方向突进，对路径上的每个敌人造成一次25 + 30% AD物理伤害，抵达时留下裂隙。消耗30点能量。冷却6.5秒。",
        "连续斩击三次。每击造成32 + 20% AD物理伤害，使英雄减速25%，持续0.5秒。最后一击激活三道裂隙，随后诺兰向后撤离。冷却28秒。",
    )),
    "zh-hant": ("諾蘭", ("普通攻擊", "次元裂隙", "裂隙擴張", "空間斬", "次元斷裂"), (
        "揮刃造成100% AD物理傷害。",
        "裂隙持續4秒。兩道裂隙相接時，將敵人拉向交點，並在0.3秒後爆發，造成50 + 42% AD物理傷害。同一目標在1秒內受到的第二次爆發傷害為60%，此後不再受到爆發傷害。每組爆發只回復一次能量，對英雄或野怪造成生命值傷害時回復18點，僅命中小兵時回復8點。諾蘭上限為100點能量，每秒回復8點。脫離英雄戰鬥5秒後，宇宙躍擊強化下一次命中單位的普攻，使他突進，造成120% AD物理傷害並留下裂隙。建築僅承受普通攻擊。",
        "斬擊前方矩形範圍，造成55 + 55% AD物理傷害。在首個命中的敵人處留下裂隙，落空時則留在斬擊末端。消耗30點能量。冷卻5秒。",
        "向指定方向突進，對路徑上的每個敵人造成一次25 + 30% AD物理傷害，抵達時留下裂隙。消耗30點能量。冷卻6.5秒。",
        "連續斬擊三次。每擊造成32 + 20% AD物理傷害，使英雄緩速25%，持續0.5秒。最後一擊激活三道裂隙，隨後諾蘭向後撤離。冷卻28秒。",
    )),
    "ko": ("놀란", ("기본 공격", "차원의 균열", "균열 확장", "공간 돌진", "차원 파열"), (
        "적을 베어 100% AD의 물리 피해를 입힙니다.",
        "균열은 4초간 유지됩니다. 두 균열이 닿으면 적을 교차점으로 끌어당기고 0.3초 뒤 폭발해 50 + 42% AD의 물리 피해를 입힙니다. 같은 대상이 1초 안에 받는 두 번째 폭발의 피해는 60%이며 이후 폭발은 피해를 주지 않습니다. 폭발 묶음마다 챔피언이나 정글 몬스터의 체력을 깎으면 에너지 18, 미니언만 공격하면 8을 회복합니다. 최대 에너지는 100이며 초당 8을 회복합니다. 챔피언과의 전투가 5초간 없으면 우주 도약이 다음 적중하는 기본 공격을 강화합니다. 도약해 120% AD의 물리 피해를 입히고 균열을 남깁니다. 구조물에는 일반 기본 공격이 적용됩니다.",
        "전방 직사각형 범위를 베어 55 + 55% AD의 물리 피해를 입힙니다. 처음 맞힌 적의 위치에 균열을 남기며 빗나가면 베기의 끝에 남깁니다. 에너지 30 소모. 재사용 대기시간 5초.",
        "지정 방향으로 돌진해 경로에 있는 각 적에게 25 + 30% AD의 물리 피해를 한 번 입힙니다. 도착 지점에 균열을 남깁니다. 에너지 30 소모. 재사용 대기시간 6.5초.",
        "세 번 벱니다. 타격마다 32 + 20% AD의 물리 피해를 입히고 챔피언을 0.5초간 25% 둔화시킵니다. 마지막 타격으로 균열 세 개를 활성화하고 후퇴합니다. 재사용 대기시간 28초.",
    )),
    "ja": ("ノーラン", ("通常攻撃", "次元の裂け目", "拡張", "ゲージ", "断裂"), (
        "斬りつけて100% ADの物理ダメージを与える。",
        "裂け目は4秒間残る。二つが触れると敵を交点へ引き寄せ、0.3秒後に爆発して50 + 42% ADの物理ダメージを与える。同じ敵への1秒以内の二度目の爆発は60%のダメージを与え、それ以降はダメージを与えない。爆発の組ごとに、チャンピオンやジャングルモンスターのHPを削るとエネルギーが18、ミニオンのみなら8回復する。エネルギーは最大100で、毎秒8回復する。チャンピオンとの戦闘から5秒経つとコズミックリープが次の通常攻撃を強化する。命中時に飛び込み、120% ADの物理ダメージと裂け目を残す。建造物には通常の攻撃が当たる。",
        "前方の長方形を斬り、55 + 55% ADの物理ダメージを与える。最初に当たった敵の位置に裂け目を残し、外れた場合は斬撃の先端に残す。エネルギー30消費。クールダウン5秒。",
        "指定方向に突進し、通過した敵それぞれに25 + 30% ADの物理ダメージを一度与える。到達地点に裂け目を残す。エネルギー30消費。クールダウン6.5秒。",
        "三度斬りつける。各斬撃は32 + 20% ADの物理ダメージを与え、チャンピオンを0.5秒間25%スロウにする。最後の斬撃で裂け目三つを起動し、後方へ退く。クールダウン28秒。",
    )),
    "fr": ("Nolan", ("Attaque de base", "Faille dimensionnelle", "Expansion", "Jauge", "Fracture"), (
        "Inflige 100 % de l’AD en dégâts physiques.",
        "Les failles durent 4 s. Quand deux failles se touchent, elles attirent les ennemis vers leur point de rencontre et explosent 0,3 s plus tard, infligeant 50 + 42 % AD en dégâts physiques. Une deuxième explosion sur la même cible en 1 s inflige 60 % des dégâts. Les suivantes ne lui infligent rien dans ce délai. Chaque groupe d’explosions rend une seule fois 18 Énergie si un champion ou un monstre de la jungle perd des PV, ou 8 si seuls des sbires en perdent. Nolan a 100 Énergie et en récupère 8 par seconde. Après 5 s sans combat contre un champion, Saut cosmique renforce sa prochaine attaque réussie contre une unité. Nolan bondit, inflige 120 % AD en dégâts physiques et laisse une faille. Les structures subissent une attaque normale.",
        "Tranche une zone rectangulaire et inflige 55 + 55 % AD en dégâts physiques. Laisse une faille sur le premier ennemi touché, ou au bout de la frappe si elle manque. Coût 30 Énergie. Recharge 5 s.",
        "Fonce dans la direction choisie et inflige une fois 25 + 30 % AD en dégâts physiques à chaque ennemi traversé. Laisse une faille à l’arrivée. Coût 30 Énergie. Recharge 6,5 s.",
        "Frappe trois fois. Chaque coup inflige 32 + 20 % AD en dégâts physiques et ralentit les champions de 25 % pendant 0,5 s. Le dernier active trois failles et Nolan recule. Recharge 28 s.",
    )),
    "ru": ("Нолан", ("Базовая атака", "Пространственный разлом", "Расширение", "Манёвр", "Раскол"), (
        "Наносит физический урон в размере 100% AD.",
        "Разломы существуют 4 с. Когда два разлома соприкасаются, они притягивают врагов к точке пересечения и через 0,3 с взрываются, нанося 50 + 42% AD физического урона. Второй взрыв по той же цели за 1 с наносит 60% урона, последующие урона не наносят. За группу взрывов Нолан один раз восстанавливает 18 энергии, если чемпион или монстр теряет здоровье, или 8, если пострадали только миньоны. Максимум энергии — 100, восстановление — 8 в секунду. Через 5 с вне боя с чемпионами Космический прыжок усиливает следующую попавшую базовую атаку по существу. Нолан прыгает к цели, наносит 120% AD физического урона и оставляет разлом. По строениям проходит обычная атака.",
        "Рассекает прямоугольную область впереди, нанося 55 + 55% AD физического урона. Разлом появляется у первого задетого врага или на конце удара при промахе. Стоимость 30 энергии. Перезарядка 5 с.",
        "Совершает рывок в выбранном направлении и один раз наносит каждому врагу на пути 25 + 30% AD физического урона. В точке приземления остаётся разлом. Стоимость 30 энергии. Перезарядка 6,5 с.",
        "Наносит три удара. Каждый наносит 32 + 20% AD физического урона и замедляет чемпионов на 25% на 0,5 с. Последний удар активирует три разлома, после чего Нолан отступает. Перезарядка 28 с.",
    )),
    "vi": ("Nolan", ("Đòn đánh thường", "Khe Nứt Không Gian", "Mở Rộng", "Xuyên Không", "Đoạn Tuyệt"), (
        "Chém, gây sát thương vật lý bằng 100% AD.",
        "Khe nứt tồn tại 4 giây. Khi hai khe chạm nhau, chúng kéo địch về giao điểm rồi nổ sau 0,3 giây, gây 50 + 42% AD sát thương vật lý. Vụ nổ thứ hai trúng cùng mục tiêu trong 1 giây gây 60% sát thương. Các vụ nổ sau đó không gây sát thương lên mục tiêu này trong khoảng thời gian đó. Mỗi nhóm nổ chỉ hồi một lần 18 Nội Năng nếu gây mất máu cho tướng hoặc quái rừng, hoặc 8 nếu chỉ gây mất máu cho lính. Nolan có tối đa 100 Nội Năng và hồi 8 mỗi giây. Sau 5 giây không giao chiến với tướng, Bước Nhảy Vũ Trụ cường hoá đòn đánh thường kế tiếp trúng một đơn vị. Nolan lao tới, gây 120% AD sát thương vật lý và để lại khe nứt. Đòn đánh lên công trình vẫn là đòn thường.",
        "Chém vùng chữ nhật phía trước, gây 55 + 55% AD sát thương vật lý. Để lại khe nứt ở kẻ địch đầu tiên trúng đòn hoặc ở cuối đường chém nếu hụt. Tốn 30 Nội Năng. Hồi chiêu 5 giây.",
        "Lướt theo hướng đã chọn, gây 25 + 30% AD sát thương vật lý một lần lên mỗi kẻ địch trên đường đi. Để lại khe nứt tại điểm đến. Tốn 30 Nội Năng. Hồi chiêu 6,5 giây.",
        "Chém ba lần. Mỗi nhát gây 32 + 20% AD sát thương vật lý và làm chậm tướng 25% trong 0,5 giây. Nhát cuối kích hoạt ba khe nứt và Nolan lùi lại. Hồi chiêu 28 giây.",
    )),
}


def main():
    original = PATH.read_text()
    data = json.loads(original)
    assert set(data) == set(CARDS)
    for locale, (hero, names, cards) in CARDS.items():
        index = data[locale]
        ids = ("attack", "passive", "skill", "skill2", "ult")
        index["description"][ID] = {"name": hero, **{
            slot: body if slot == "attack" else f"<#5ad0e6ff>{name}<> — {body}"
            for slot, name, body in zip(ids, names, cards, strict=True)
        }}
        index["skill_name"][ID] = dict(zip(("attack", "passive", "skill1", "skill2", "ult"), names, strict=True))
    PATH.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
