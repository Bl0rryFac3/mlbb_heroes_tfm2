"""Refresh the existing Estes description records only. No catalog reordering."""
from pathlib import Path
import json
import re

# Numbers use the simulation clock. Retain locale-specific AP terminology.
ROWS = {
'en': [
'Gains [1] charge every [0.5s], or [2] while linked to an ally. At [100], the next basic deals bonus magic damage. Up to [2] nearby enemy heroes take half the bonus. All targets are slowed by [40%] for [0.75s].',
'Heals an ally or Estes for {a}, then {b} every [0.25s] for [2.5s]. The target gains [7] Armor and Magic Resist. Estes gains [15%] Move Speed. Moving too far apart breaks the link but healing continues.',
'Creates a zone for [1.25s]. Every [0.25s], enemy heroes inside take {c} magic damage and are slowed by [35%] for about [0.38s].',
'Heals Estes and nearby allies for {d}, then {e} every [0.25s] for [4s]. They gain [8] Armor and Magic Resist.'],
'zh-hans': [
'每[0.5秒]获得[1]点能量，连接队友时获得[2]点。集满[100]点后，下次普攻造成额外魔法伤害，附近最多[2]名敌方英雄受到一半额外伤害。所有命中目标减速[40%]，持续[0.75秒]。',
'为自身或一名友方英雄回复{a}生命值，随后每[0.25秒]回复{b}，持续[2.5秒]。目标获得[7]点物理和法术防御，埃斯特斯移速提高[15%]。距离过远时连接中断，治疗仍会继续。',
'生成持续[1.25秒]的领域。每[0.25秒]对范围内的敌方英雄造成{c}魔法伤害，并使其减速[35%]，持续约[0.38秒]。',
'为自身和附近友军回复{d}生命值，随后每[0.25秒]回复{e}，持续[4秒]。受治疗者获得[8]点物理和法术防御。'],
'zh-hant': [
'每[0.5秒]獲得[1]點能量，連結隊友時獲得[2]點。集滿[100]點後，下次普攻造成額外魔法傷害，附近最多[2]名敵方英雄受到一半額外傷害。所有命中目標緩速[40%]，持續[0.75秒]。',
'為自己或一名友方英雄恢復{a}生命值，接著每[0.25秒]恢復{b}，持續[2.5秒]。目標獲得[7]點物理及魔法防禦，埃斯特斯移速提高[15%]。距離過遠時連結中斷，治療仍會持續。',
'展開持續[1.25秒]的領域。每[0.25秒]對範圍內的敵方英雄造成{c}魔法傷害，並使其緩速[35%]，持續約[0.38秒]。',
'為自己和附近友軍恢復{d}生命值，接著每[0.25秒]恢復{e}，持續[4秒]。受治療者獲得[8]點物理及魔法防禦。'],
'ko': [
'[0.5초]마다 [1]중첩을 얻으며 아군과 연결되면 [2]중첩을 얻습니다. [100]중첩에서 다음 기본 공격이 추가 마법 피해를 주고 주변 적 영웅 최대 [2]명에게 그 절반의 피해를 줍니다. 적중한 대상은 [0.75초] 동안 [40%] 느려집니다.',
'자신이나 아군 영웅 하나의 체력을 {a}만큼 회복시키고 [2.5초] 동안 [0.25초]마다 {b}만큼 추가로 회복시킵니다. 대상의 물리 및 마법 방어력이 [7], 에스테스의 이동 속도가 [15%] 증가합니다. 멀어져 연결이 끊겨도 회복은 계속됩니다.',
'[1.25초] 동안 영역을 생성합니다. 영역 내 적 영웅에게 [0.25초]마다 {c}의 마법 피해를 주고 약 [0.38초] 동안 [35%] 둔화시킵니다.',
'자신과 주변 아군의 체력을 {d}만큼 회복시키고 [4초] 동안 [0.25초]마다 {e}만큼 추가로 회복시킵니다. 대상의 물리 및 마법 방어력이 [8] 증가합니다.'],
'ja': [
'[0.5秒]ごとに[1]スタック、味方とのリンク中は[2]スタック獲得。[100]スタックで次の通常攻撃が追加魔法ダメージを与え、近くの敵ヒーロー最大[2]体にもその半分のダメージを与える。命中した敵に[0.75秒]間[40%]の減速を付与する。',
'自身または味方ヒーロー1体のHPを{a}回復し、[2.5秒]間、[0.25秒]ごとに{b}回復する。対象の物理・魔法防御が[7]、エステスの移動速度が[15%]上昇する。離れてリンクが切れても回復は続く。',
'[1.25秒]間、領域を展開。範囲内の敵ヒーローに[0.25秒]ごとに{c}の魔法ダメージを与え、約[0.38秒]間[35%]の減速を付与する。',
'自身と周囲の味方のHPを{d}回復し、[4秒]間、[0.25秒]ごとに{e}回復する。対象の物理・魔法防御が[8]上昇する。'],
'fr': [
'Gagne [1] charge toutes les [0,5 s], ou [2] en lien avec un allié. À [100] charges, la prochaine attaque inflige des dégâts magiques supplémentaires. Jusqu’à [2] héros ennemis proches en subissent la moitié. Toutes les cibles sont ralenties de [40%] pendant [0,75 s].',
'Rend {a} PV à Estes ou à un allié, puis {b} PV toutes les [0,25 s] pendant [2,5 s]. La cible gagne [7] en armure et en résistance magique. Estes gagne [15%] de vitesse. Les soins continuent si la distance rompt le lien.',
'Crée une zone pendant [1,25 s]. Toutes les [0,25 s], les héros ennemis dans la zone subissent {c} dégâts magiques et sont ralentis de [35%] pendant environ [0,38 s].',
'Rend {d} PV à Estes et aux alliés proches, puis {e} PV toutes les [0,25 s] pendant [4 s]. Ils gagnent [8] en armure et en résistance magique.'],
'ru': [
'Каждые [0,5 с] получает [1] заряд или [2], если связан с союзником. При [100] зарядах следующая обычная атака наносит дополнительный магический урон. До [2] вражеских героев рядом получают половину этого урона. Все цели замедляются на [40%] на [0,75 с].',
'Восстанавливает себе или союзнику {a} ОЗ, затем по {b} ОЗ каждые [0,25 с] в течение [2,5 с]. Цель получает [7] ед. брони и сопротивления магии, а Эстес — [15%] к скорости. На большом расстоянии связь прерывается, но лечение продолжается.',
'Создаёт область на [1,25 с]. Каждые [0,25 с] вражеские герои внутри получают {c} магического урона и замедляются на [35%] примерно на [0,38 с].',
'Восстанавливает себе и ближайшим союзникам {d} ОЗ, затем по {e} ОЗ каждые [0,25 с] в течение [4 с]. Все получают [8] ед. брони и сопротивления магии.'],
'vi': [
'Nhận [1] điểm mỗi [0,5 giây], hoặc [2] điểm khi liên kết với đồng minh. Đủ [100] điểm, đòn đánh thường tiếp theo gây thêm sát thương phép. Tối đa [2] tướng địch gần đó chịu một nửa sát thương cộng thêm. Tất cả mục tiêu bị làm chậm [40%] trong [0,75 giây].',
'Hồi {a} máu cho bản thân hoặc một đồng minh, sau đó hồi {b} máu mỗi [0,25 giây] trong [2,5 giây]. Mục tiêu được tăng [7] giáp và kháng phép. Estes tăng [15%] tốc chạy. Khi ở quá xa, liên kết bị ngắt nhưng hiệu ứng hồi máu vẫn tiếp tục.',
'Tạo vùng ánh trăng trong [1,25 giây]. Mỗi [0,25 giây], tướng địch trong vùng chịu {c} sát thương phép và bị làm chậm [35%] trong khoảng [0,38 giây].',
'Hồi {d} máu cho bản thân và đồng minh xung quanh, sau đó hồi {e} máu mỗi [0,25 giây] trong [4 giây]. Các mục tiêu được tăng [8] giáp và kháng phép.']
}
AP={'en':'{}% AP','fr':'{}% de PA','ru':'{}% AP','vi':'{}% Công Phép','ko':'주문력의 {}%','zh-hans':'{}%法术强度','zh-hant':'{}%法術強度','ja':'魔力の{}%'}

def rebuild():
    p=Path(__file__).resolve().parents[1]/'text/champion.i18n'
    book=json.loads(p.read_text(encoding='utf8'))
    for lang,rows in ROWS.items():
        values={k:'<i#asset/base/ui/banpick/champion_stat_icon:ap_0><#a974ffff>'+str(a)+' + '+AP[lang].format(b)+'<>' for k,(a,b) in zip('abcde',[(115,85),(24,18),(15,45),(150,65),(20,12)])}
        names=book[lang]['skill_name']['mlbb_estes']
        dest=book[lang]['description']['mlbb_estes']
        for key,line in zip(['passive','skill','skill2','ult'],rows):
            tag=names['skill1' if key=='skill' else key]
            title=('<#e64a6aff>' if key=='ult' else '<#5ad0e6ff>')+tag+'<>'
            sep='：' if lang in ['ja','zh-hant','zh-hans'] else (' : ' if lang=='fr' else ': ')
            dest[key]=title+sep+re.sub(r'\[(.*?)\]',lambda m:'<#ffb900ff>'+m[1]+'<>',line.format(**values))
    p.write_text(json.dumps(book,indent=2,ensure_ascii=False)+'\n',encoding='utf8')

if __name__=='__main__':
    rebuild()
