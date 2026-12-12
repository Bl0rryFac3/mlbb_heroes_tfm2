"""Write Paquito's five cards without changing any other champion entry."""

import json
import re
from pathlib import Path

TABLE = {
    "en": (
        "Paquito", "Basic Attack", "Champ Stance", "Heavy Left Punch", "Jab", "Knockout Strike",
        "Punches the target for 100% AD physical damage.",
        "Each committed skill cast fills one pip. At three pips, the next skill is enhanced and uses no cooldown. After an enhanced cast, Paquito gains 35% movement speed and 2% damage reduction per level, up to 16%, for 1.2s. Enhanced skills deal 10% extra damage to lane minions.",
        "Punches enemies in front for 70 + 50% AD physical damage. Hitting an enemy grants a shield of 75 + 45% AD for 2.5s. The enhanced punch deals 105 + 80% AD and grants 140% of the ordinary shield. Both shields can stack. Cooldown 7.5s.",
        "Dashes and jabs, dealing 75 + 85% AD physical damage once per enemy. The dash stops at the first enemy champion or jungle monster or at terrain. The enhanced jab deals 110 + 110% AD. Cooldown 7s.",
        "Rushes forward and drives enemies back with an elbow that deals 45 + 35% AD physical damage. The second punch deals 75 + 65% AD and slows by 40% for 0.75s. The enhanced uppercut instead deals 95 + 80% AD and knocks enemies airborne for 0.4s. Paquito then steps back. Cooldown 18s.",
    ),
    "zh-hans": (
        "帕奎托", "普通攻击", "冠军架势", "重力左拳", "刺拳", "击倒重拳",
        "挥拳攻击目标，造成100% AD物理伤害。",
        "每次成功施放普通技能积累一层。积满三层后，下一个技能强化且不消耗其冷却次数。施放强化技能后，获得35%移动速度和每级2%的伤害减免，减免最高16%，持续1.2秒。强化技能对线上小兵额外造成10%伤害。",
        "挥拳攻击前方敌人，造成70 + 50% AD物理伤害。命中敌人时获得75 + 45% AD护盾，持续2.5秒。强化拳造成105 + 80% AD伤害，并获得普通护盾140%的护盾。两种护盾可以叠加。冷却7.5秒。",
        "向前冲刺并刺拳，每个敌人只受到一次75 + 85% AD物理伤害。冲刺遇到首个敌方英雄、野怪或地形时停止。强化刺拳造成110 + 110% AD伤害。冷却7秒。",
        "向前突进，以肘击击退敌人并造成45 + 35% AD物理伤害。第二拳造成75 + 65% AD伤害和40%减速，持续0.75秒。强化时，第二拳改为上勾拳，造成95 + 80% AD伤害并击飞0.4秒。最后帕奎托向后撤步。冷却18秒。",
    ),
    "zh-hant": (
        "帕奎托", "普通攻擊", "冠軍架勢", "重力左拳", "刺拳", "擊倒重拳",
        "揮拳攻擊目標，造成100% AD物理傷害。",
        "每次成功施放普通技能累積一層。集滿三層後，下一個技能強化且不消耗該技能的冷卻。施放強化技能後，獲得35%移動速度及每級2%的傷害減免，減免最高16%，持續1.2秒。強化技能對線上小兵額外造成10%傷害。",
        "揮拳攻擊前方敵人，造成70 + 50% AD物理傷害。命中敵人時取得75 + 45% AD護盾，持續2.5秒。強化拳造成105 + 80% AD傷害，並取得普通護盾140%的護盾。兩種護盾可以疊加。冷卻7.5秒。",
        "向前衝刺並揮出刺拳，每個敵人只受到一次75 + 85% AD物理傷害。衝刺遇到首個敵方英雄、野怪或地形時停止。強化刺拳造成110 + 110% AD傷害。冷卻7秒。",
        "向前突進，以肘擊擊退敵人並造成45 + 35% AD物理傷害。第二拳造成75 + 65% AD傷害和40%緩速，持續0.75秒。強化時，第二拳改為上鉤拳，造成95 + 80% AD傷害並擊飛0.4秒。最後帕奎托向後撤步。冷卻18秒。",
    ),
    "ko": (
        "파키토", "기본 공격", "챔피언 태세", "강력한 왼손 펀치", "잽", "녹아웃 스트라이크",
        "대상을 주먹으로 쳐 100% AD의 물리 피해를 줍니다.",
        "일반 스킬을 시전할 때마다 중첩이 하나 쌓입니다. 3중첩이 되면 다음 스킬이 강화되며 해당 스킬의 재사용 대기시간을 소모하지 않습니다. 강화 스킬 사용 후 1.2초 동안 이동 속도가 35% 증가하고 레벨당 2%의 피해 감소를 얻습니다. 피해 감소는 최대 16%입니다. 강화 스킬은 라인 미니언에게 10%의 추가 피해를 줍니다.",
        "앞에 있는 적에게 주먹을 휘둘러 70 + 50% AD의 물리 피해를 줍니다. 적에게 적중하면 2.5초 동안 75 + 45% AD의 보호막을 얻습니다. 강화 펀치는 105 + 80% AD의 피해를 주고 일반 보호막의 140%에 해당하는 보호막을 얻습니다. 두 보호막은 중첩됩니다. 재사용 대기시간 7.5초.",
        "돌진하며 잽을 날려 적마다 한 번씩 75 + 85% AD의 물리 피해를 줍니다. 적 챔피언이나 정글 몬스터, 지형에 처음 닿으면 돌진을 멈춥니다. 강화 잽은 110 + 110% AD의 피해를 줍니다. 재사용 대기시간 7초.",
        "앞으로 돌진해 팔꿈치로 적을 밀쳐내고 45 + 35% AD의 물리 피해를 줍니다. 두 번째 펀치는 75 + 65% AD의 피해를 주고 0.75초 동안 40% 둔화시킵니다. 강화 시 두 번째 펀치 대신 어퍼컷으로 95 + 80% AD의 피해를 주고 0.4초 동안 공중에 띄웁니다. 이후 뒤로 물러납니다. 재사용 대기시간 18초.",
    ),
    "ja": (
        "パキート", "通常攻撃", "チャンプスタンス", "ヘビーレフトパンチ", "ジャブ", "ノックアウトストライク",
        "パンチで対象に100% ADの物理ダメージを与える。",
        "通常スキルを使うたびにスタックが1つ貯まる。3つ貯まると次のスキルが強化され、クールダウンを消費せずに使える。強化スキル使用後の1.2秒間、移動速度が35%上昇し、レベルごとに被ダメージが2%減少する。ダメージ軽減は最大16%。強化スキルはレーンのミニオンに10%の追加ダメージを与える。",
        "前方の敵を殴り、70 + 50% ADの物理ダメージを与える。敵に命中すると75 + 45% ADのシールドを2.5秒間得る。強化パンチは105 + 80% ADのダメージを与え、通常の140%のシールドを付与する。両方のシールドは重なる。クールダウン7.5秒。",
        "ダッシュしてジャブを放ち、敵1体につき1回、75 + 85% ADの物理ダメージを与える。敵チャンピオン、ジャングルモンスター、地形に当たると停止する。強化ジャブは110 + 110% ADのダメージを与える。クールダウン7秒。",
        "前進して肘打ちで敵を押し戻し、45 + 35% ADの物理ダメージを与える。続くパンチは75 + 65% ADのダメージを与え、0.75秒間40%スローにする。強化版では2発目がアッパーカットに変わり、95 + 80% ADのダメージを与えて0.4秒間ノックアップする。その後、後ろに下がる。クールダウン18秒。",
    ),
    "fr": (
        "Paquito", "Attaque de base", "Posture du champion", "Direct du gauche", "Jab", "Coup de grâce",
        "Frappe la cible et lui inflige 100% AD de dégâts physiques.",
        "Chaque compétence normale lancée remplit un cran. À trois crans, la compétence suivante est renforcée et laisse sa recharge intacte. Après ce lancer, Paquito gagne 35% de vitesse de déplacement et 2% de réduction des dégâts par niveau, jusqu’à 16%, pendant 1,2 s. Les compétences renforcées infligent 10% de dégâts supplémentaires aux sbires de voie.",
        "Frappe devant lui et inflige 70 + 50% AD de dégâts physiques. S’il touche un ennemi, Paquito gagne un bouclier de 75 + 45% AD pendant 2,5 s. Le coup renforcé inflige 105 + 80% AD et son bouclier vaut 140% du bouclier ordinaire. Les deux boucliers se cumulent. Recharge 7,5 s.",
        "Fonce et donne un jab qui inflige 75 + 85% AD de dégâts physiques une fois par ennemi. Il s’arrête au premier champion ennemi, monstre de la jungle ou obstacle. Le jab renforcé inflige 110 + 110% AD. Recharge 7 s.",
        "Avance d’un coup de coude qui repousse les ennemis et inflige 45 + 35% AD de dégâts physiques. Le deuxième coup inflige 75 + 65% AD et ralentit de 40% pendant 0,75 s. En posture renforcée, un uppercut le remplace, inflige 95 + 80% AD et projette les ennemis en l’air pendant 0,4 s. Paquito recule ensuite. Recharge 18 s.",
    ),
    "ru": (
        "Пакито", "Базовая атака", "Стойка чемпиона", "Мощный удар левой", "Джеб", "Нокаутирующий удар",
        "Бьёт цель кулаком и наносит 100% AD физического урона.",
        "Каждое применение обычного умения заполняет одно деление. При трёх делениях следующее умение усиливается и не тратит свою перезарядку. После усиленного умения Пакито на 1,2 с получает 35% скорости передвижения и 2% снижения урона за уровень, до 16%. Усиленные умения наносят миньонам на линии на 10% больше урона.",
        "Бьёт врагов перед собой, нанося 70 + 50% AD физического урона. Попадание даёт щит 75 + 45% AD на 2,5 с. Усиленный удар наносит 105 + 80% AD, а его щит равен 140% обычного. Оба щита складываются. Перезарядка 7,5 с.",
        "Делает рывок и наносит 75 + 85% AD физического урона каждому врагу не более одного раза. Останавливается при встрече с вражеским чемпионом, лесным монстром или препятствием. Усиленный джеб наносит 110 + 110% AD. Перезарядка 7 с.",
        "Ударом локтя отталкивает врагов и наносит 45 + 35% AD физического урона. Второй удар наносит 75 + 65% AD и замедляет на 40% на 0,75 с. Усиленный апперкот заменяет второй удар, наносит 95 + 80% AD и подбрасывает на 0,4 с. Затем Пакито отступает. Перезарядка 18 с.",
    ),
    "vi": (
        "Paquito", "Đánh thường", "Thế Vô Địch", "Cú Đấm Trái", "Cú Đấm Thẳng", "Đòn Hạ Gục",
        "Đấm mục tiêu, gây 100% AD sát thương vật lý.",
        "Mỗi lần tung kỹ năng thường tích một điểm. Khi đủ ba điểm, kỹ năng tiếp theo được cường hóa và giữ nguyên hồi chiêu gốc. Sau khi tung chiêu cường hóa, Paquito nhận 35% tốc chạy và giảm 2% sát thương nhận vào mỗi cấp, tối đa 16%, trong 1,2 giây. Kỹ năng cường hóa gây thêm 10% sát thương lên lính đường.",
        "Đấm kẻ địch phía trước, gây 70 + 50% AD sát thương vật lý. Đánh trúng địch tạo lá chắn 75 + 45% AD trong 2,5 giây. Cú đấm cường hóa gây 105 + 80% AD và cho lá chắn bằng 140% lá chắn thường. Hai lá chắn cộng dồn. Hồi chiêu 7,5 giây.",
        "Lướt tới và tung cú đấm thẳng, gây 75 + 85% AD sát thương vật lý một lần lên mỗi kẻ địch. Dừng khi chạm tướng địch, quái rừng hoặc địa hình đầu tiên. Cú đấm cường hóa gây 110 + 110% AD. Hồi chiêu 7 giây.",
        "Lao lên thúc cùi chỏ, đẩy lùi địch và gây 45 + 35% AD sát thương vật lý. Cú đấm thứ hai gây 75 + 65% AD và làm chậm 40% trong 0,75 giây. Bản cường hóa thay cú đấm này bằng đòn móc, gây 95 + 80% AD và hất tung 0,4 giây. Sau đó Paquito lùi lại. Hồi chiêu 18 giây.",
    ),
}

PATTERN = re.compile(r"\d+ \+ \d+% AD|\d+% AD|\d+(?:[.,]\d+)?%|\d+(?:[.,]\d+)?(?: ?s\b| ?초| ?秒| ?giây| ?с\b)")


def highlight(text):
    return PATTERN.sub(lambda m: f'<#{"ff9028ff" if "AD" in m[0] else "ffb900ff"}>{m[0]}<>', text)


def main():
    path = Path(__file__).resolve().parents[1] / "text" / "champion.i18n"
    data = json.loads(path.read_text())
    assert set(data) == set(TABLE)
    for locale, row in TABLE.items():
        hero, *names = row[:6]
        lines = row[6:]
        titles = dict(zip(("attack", "passive", "skill1", "skill2", "ult"), names, strict=True))
        desc = {"name": hero}
        for i, (slot, line) in enumerate(zip(("attack", "passive", "skill", "skill2", "ult"), lines, strict=True)):
            desc[slot] = (f"<#5ad0e6ff>{names[i]}<> — " if i else "") + highlight(line)
        assert all(s.count("<#") == s.count("<>") for s in desc.values())
        data[locale]["description"]["mlbb_paquito"] = desc
        data[locale]["skill_name"]["mlbb_paquito"] = titles
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
