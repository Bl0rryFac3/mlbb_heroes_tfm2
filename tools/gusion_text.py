"""Update Gusion's descriptions only. Retain existing localized titles and basic attacks."""
from pathlib import Path
import json,re
ROWS={
'en':[
'Each cast or recast grants a rune for [20s], up to [4]. The next basic attack against a unit consumes them. Each adds [3%] of its max HP as magic damage and heals Gusion for {a}. Buildings do not consume runes.',
'The first enemy hit takes {b} magic damage and is marked for [5s]. Recast to dash behind the marked enemy and deal {c} magic damage on arrival.',
'Throws [5] daggers. Each deals {d} magic damage on the way out and again on return. Outgoing hits slow by [6%] for [2s], up to [30%]. Recast within [4s] to call them back.',
'Dashes to a location and resets the first two skills. Throw a second fan to recall up to [10] daggers. Recast within [2.5s] for a shorter dash.'],
'zh-hans':[
'每次施放技能或再次施放获得[1]层符文，持续[20秒]，最多[4]层。下次普攻非建筑单位时消耗全部符文。每层额外造成目标最大生命值[3%]的魔法伤害，并为自身回复{a}生命值。',
'匕首对首个命中的敌人造成{b}魔法伤害并标记[5秒]。再次施放可突进至标记目标身后，抵达时造成{c}魔法伤害。',
'扇形投出[5]把匕首，去程和回程每把各造成{d}魔法伤害。去程每次命中减速[6%]，持续[2秒]，最多[30%]。[4秒]内再次施放可收回匕首。',
'向指定位置突进并重置前两个技能的冷却。再次投出匕首后可同时收回最多[10]把。[2.5秒]内再次施放可进行短距离突进。'],
'zh-hant':[
'每次施放或再次施放技能獲得[1]層符文，持續[20秒]，最多[4]層。下次普攻非建築單位時消耗全部符文。每層額外造成目標最大生命值[3%]的魔法傷害，並為自身回復{a}生命值。',
'匕首對首個命中的敵人造成{b}魔法傷害並標記[5秒]。再次施放可突進至標記目標身後，抵達時造成{c}魔法傷害。',
'扇形投出[5]把匕首，去程及回程每把各造成{d}魔法傷害。去程每次命中緩速[6%]，持續[2秒]，最多[30%]。[4秒]內再次施放可收回匕首。',
'朝指定位置突進並重置前兩個技能的冷卻時間。再次投出匕首後可同時收回最多[10]把。[2.5秒]內再次施放可短距離突進。'],
'ko':[
'스킬을 사용하거나 재사용할 때마다 [20초] 동안 룬이 [1]개씩 쌓입니다(최대 [4]개). 구조물 외의 대상에게 기본 공격 시 모두 소모합니다. 룬마다 대상 최대 체력의 [3%]만큼 추가 마법 피해를 주고 자신의 체력을 {a} 회복합니다.',
'단검에 처음 맞은 적에게 {b}의 마법 피해를 주고 [5초] 동안 표식을 남깁니다. 재사용하면 표식이 있는 적의 뒤로 돌진해 도착 시 {c}의 마법 피해를 줍니다.',
'단검 [5]개를 부채꼴로 던집니다. 각 단검은 나갈 때와 돌아올 때 각각 {d}의 마법 피해를 줍니다. 나갈 때 적중할 때마다 [2초] 동안 이동 속도가 [6%]씩 감소합니다(최대 [30%]). [4초] 안에 재사용해 회수합니다.',
'지정한 위치로 돌진하고 첫 두 스킬의 재사용 대기시간을 초기화합니다. 단검을 한 번 더 던지면 최대 [10]개를 회수할 수 있습니다. [2.5초] 안에 재사용하면 짧게 돌진합니다.'],
'ja':[
'スキルの発動・再発動ごとにルーンを[1]つ獲得（[20秒]間、最大[4]つ）。建物以外への次の通常攻撃で全て消費し、1つにつき対象の最大HPの[3%]の追加魔法ダメージを与え、自身のHPを{a}回復する。',
'最初に短剣が命中した敵に{b}の魔法ダメージを与え、[5秒]間マークする。再発動でマークした敵の背後に突進し、到着時に{c}の魔法ダメージを与える。',
'短剣を扇状に[5]本投げる。各短剣は往復でそれぞれ{d}の魔法ダメージを与える。往路で命中するたびに[2秒]間、移動速度が[6%]低下（最大[30%]）。[4秒]以内に再発動すると回収する。',
'指定地点に突進し、スキル1と2のクールダウンをリセットする。もう一度投げると最大[10]本の短剣を回収できる。[2.5秒]以内に再発動すると短距離突進する。'],
'fr':[
'Chaque utilisation ou réactivation confère une rune pendant [20 s] (max. [4]). La prochaine attaque de base contre une unité consomme toutes les runes. Chacune inflige [3 %] des PV max de la cible en dégâts magiques supplémentaires et rend {a} PV à Gusion. Les bâtiments ne consomment pas les runes.',
'La dague inflige {b} dégâts magiques au premier ennemi touché et le marque pendant [5 s]. Réactivez pour foncer derrière lui et infliger {c} dégâts magiques à l’arrivée.',
'Lance [5] dagues en éventail. Chacune inflige {d} dégâts magiques à l’aller et au retour. À l’aller, chaque touche ralentit de [6 %] pendant [2 s], jusqu’à [30 %]. Réactivez dans les [4 s] pour les rappeler.',
'Fonce vers un point et réinitialise les deux premières compétences. Une seconde volée permet de rappeler jusqu’à [10] dagues. Réactivez dans les [2,5 s] pour une ruée plus courte.'],
'ru':[
'Каждое применение навыка, включая повторное, даёт руну на [20 с] (до [4]). Следующая базовая атака по цели, кроме построек, расходует все руны. Каждая наносит дополнительный магический урон в размере [3%] от макс. ОЗ цели и восстанавливает Гусиону {a} ОЗ.',
'Кинжал наносит первому задетому врагу {b} магического урона и помечает его на [5 с]. Повторное применение переносит Гусиона за спину отмеченного врага и наносит {c} магического урона в конце рывка.',
'Бросает веером [5] кинжалов. Каждый наносит {d} магического урона на пути туда и обратно. При вылете каждое попадание замедляет на [6%] на [2 с], вплоть до [30%]. Повторное применение в течение [4 с] возвращает кинжалы.',
'Совершает рывок к выбранной точке и сбрасывает перезарядку первых двух навыков. После второго залпа можно вернуть до [10] кинжалов. Повторное применение в течение [2,5 с] даёт короткий рывок.'],
'vi':[
'Mỗi lần dùng hoặc tái kích hoạt kỹ năng nhận [1] ấn trong [20 giây], tối đa [4] ấn. Đòn đánh thường kế tiếp lên mục tiêu không phải công trình tiêu hao toàn bộ ấn. Mỗi ấn gây thêm sát thương phép bằng [3%] máu tối đa của mục tiêu và hồi {a} máu cho Gusion.',
'Phi dao gây {b} sát thương phép lên kẻ địch đầu tiên trúng đòn và đánh dấu trong [5 giây]. Tái kích hoạt để lướt ra sau mục tiêu đã đánh dấu và gây {c} sát thương phép khi đến nơi.',
'Ném [5] phi dao hình quạt. Mỗi dao gây {d} sát thương phép ở cả lượt đi và lượt về. Mỗi lần trúng ở lượt đi làm chậm [6%] trong [2 giây], tối đa [30%]. Tái kích hoạt trong [4 giây] để thu dao.',
'Lướt đến vị trí chỉ định và làm mới hai kỹ năng đầu. Ném thêm một đợt để thu về tối đa [10] phi dao. Tái kích hoạt trong [2,5 giây] để lướt một đoạn ngắn.']}
AP={'en':'{}% AP','fr':'{}% de PA','ru':'{}% AP','vi':'{}% Công Phép','ko':'주문력의 {}%','zh-hans':'{}%法术强度','zh-hant':'{}%法術強度','ja':'魔力の{}%'}

def rebuild():
    p=Path(__file__).resolve().parents[1]/'text/champion.i18n'
    book=json.loads(p.read_text(encoding='utf8'))
    for lang,rows in ROWS.items():
        values={k:'<i#asset/base/ui/banpick/champion_stat_icon:ap_0><#a974ffff>'+str(a)+' + '+AP[lang].format(b)+'<>' for k,(a,b) in zip('abcd',[(50,25),(200,50),(200,100),(65,40)])}
        names=book[lang]['skill_name']['mlbb_gusion']
        dest=book[lang]['description']['mlbb_gusion']
        for key,line in zip(['passive','skill','skill2','ult'],rows):
            tag=names['skill1' if key=='skill' else key]
            title=('<#e64a6aff>' if key=='ult' else '<#5ad0e6ff>')+tag+'<>'
            sep='：' if lang in ['ja','zh-hant','zh-hans'] else (' : ' if lang=='fr' else ': ')
            dest[key]=title+sep+re.sub(r'\[(.*?)\]',lambda m:'<#ffb900ff>'+m[1]+'<>',line.format(**values))
    p.write_text(json.dumps(book,indent=2,ensure_ascii=False)+'\n',encoding='utf8')

if __name__=='__main__':
    rebuild()
