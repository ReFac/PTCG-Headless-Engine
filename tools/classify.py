"""Offline, bilingual rule annotation. These hints do not resolve game actions."""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import tempfile
import unicodedata

if __package__:
    from .rust_bins import executable
    from . import card_sets
else:
    from rust_bins import executable
    import card_sets

ROOT = Path(__file__).resolve().parents[1]
REGIONS = ("zh-CN", "en")
DEFAULT_DATA = ROOT / "data"
DEFAULT_OUT = ROOT / "target/reports/cards/classify"
ELEMENTS = dict(zip("草火水雷超斗恶钢龙无妖", (
    "grass", "fire", "water", "lightning", "psychic", "fighting", "darkness",
    "metal", "dragon", "colorless", "fairy")))
ELEMENTS.update({"无色": "colorless", "电": "lightning"})
TAGS = {
    "基础": "basic", "1阶进化": "stage_1", "2阶进化": "stage_2", "宝可梦ex": "ex",
    "太晶": "tera", "古代": "ancient", "未来": "future", "支援者": "supporter",
    "宝可梦道具": "tool", "Pokémon Tool": "tool", "竞技场": "stadium", "物品": "item",
    "基本能量": "basic", "特殊能量": "special",
}


def label(value):
    return TAGS.get(value, ELEMENTS.get(value, value.lower().replace(" ", "_")))


# Match normalized text only. Keep the printed card name out of the match,
# so e.g. a name containing "energy" never counts as an Energy interaction.
PATTERNS = {
    "effects": {
        "draw": r"抽取|抽卡|\bdraw(?:s|ing)?\b",
        "search": r"选择[^。]{0,12}牌库中|从[^。]{0,10}牌库中[^。]*选择|\bsearch\b",
        "shuffle": r"重洗|洗切|\bshuffl(?:e|es|ing)\b",
        "inspect": r"查看|看自己|\blook at\b|\blook through\b",
        "reveal": r"给对手看|公开|\breveals?\b|\bshow (?:it|them)\b",
        "to_hand": r"加入[^。]{0,6}手牌|放回[^。]{0,6}手牌|\b(?:into|to) (?:your|their|its owner's) hand",
        "to_deck": r"放回[^。]{0,12}牌库|(?:into|on (?:the )?(?:top|bottom) of) (?:your|their|its owner's) deck",
        "discard": r"(?:放|送)(?:置)?[于到进][^。]{0,8}弃牌区|丢弃|\bdiscard(?:s|ed|ing)?\b(?! pile)",
        "mill": r"牌库上方[^。]{0,20}弃牌区|discard [^.]*?top [^.]*?deck",
        "recover": r"弃牌区中.+(?:手牌|牌库|附着|备战区)|附着\d张弃牌区|from (?:your|the) discard pile",
        "attach_energy": r"附着[于到回]|进行附着|附着\d张|\battach (?!a pokemon tool)[^.]*?(?:energy|it|them)\b",
        "move_energy": r"转附|\bmove [^.]*?energy",
        "provide_energy": r"(?:提供|视作)[^。]*能量|provides? [^.]*energy",
        "cost_change": r"所需[^。]{0,10}能量[^。]{0,16}(?:减少|增加|变为|少|多|消除)|(?:costs?|require)[^.]{0,32}(?:less|more|fewer)",
        "alternate_cost": r"仅需\d+个[^。]{1,16}能量便可使用|(?:this attack can be used|can use the [^.]+ attack) for (?:grass|fire|water|lightning|psychic|fighting|darkness|metal|colorless)\b",
        "waive_cost": r"没有附着满足[^。]{0,15}所需能量[^。]{0,6}依然可以使用|without (?:the necessary|having any) energy",
        "switch": r"互换|交换位置|\bswitch\b",
        "bench": r"放[于到]备战区|(?:put|play)[^.]{0,80}(?:onto|on|to) (?:your|their) bench\b",
        "evolve": r"进行进化|使其进化|\bevolve (?:it|that|1 |your|into)|to evolve",
        "early_evolution": r"即使是最初的自己[^。]{0,24}也可进行进化|can evolve during (?:your first turn|the turn you play)",
        "devolve": r"退化|\bdevolv",
        "heal": r"回复|恢复[^。]*hp|\bheal(?:ed|ing)?\b",
        "counters": r"放置\d+个伤害指示物|伤害指示物[^。]{0,12}放置于|\b(?:put|place) [^.]*?damage counters?",
        "counters_to_hp": r"放置伤害指示物[^。]{0,12}剩余hp均?变为|put damage counters [^.]*?until [^.]*?hp remaining",
        "multiply_counters": r"(?:double|triple|quadruple) the number of damage counters",
        "prevent_counters": r"不会[^。]{0,40}被放置伤害指示物|prevent [^.]*damage counters from being put",
        "counter_move_lock": r"damage counters [^.]*?can't be moved|伤害指示物[^。]*无法转放",
        "move_counters": r"伤害指示物[^。]*转放|\bmove [^.]*?damage counters?",
        "recoil": r"给这只宝可梦(?:也)?造成\d+伤害|does \d+ damage to itself",
        "direct_damage": r"给[^。]{1,48}造成\d+伤害|(?:does?|doing) \d+ damage to",
        "damage_bonus": r"追加造成|伤害「?\+\d+|\bmore damage\b",
        "damage_reduction": r"伤害「?-\d+|减少\d+伤害|伤害,?会被减少相当于|\bless damage\b",
        "set_base_damage": r"伤害变为「?\d+|base damage is \d+",
        "scale_damage": r"造成[^。]*[×x]\s*\d+伤害|damage for each|times the (?:number|amount)",
        "ko": r"令[^。]{0,18}(?:昏厥|气绝)|(?<!不)(?<!没)会【昏厥】|(?:is now|is immediately|both (?:active )?pokemon are|(?:^|, |and )(?:it|that pokemon|this pokemon) is) knocked out|(?:^|, )knock out (?:each|1|that|the) ",
        "win_game": r"对战算作自己的胜利|you win (?:this|the) game",
        "prize_change": r"(?:多|少|不|将|再)?拿取[^。]{0,10}奖赏卡|\btakes? [^.]{0,30}prize cards?",
        "flip": r"抛掷|掷硬币|\bflips?\b",
        "can_fail": r"招式失败|does nothing|attack fails",
        "prevent": r"不会受到|不受到|防止|\bprevent\b",
        "ignore": r"不计算|不受[^。]*影响|isn't affected|ignore (?:all|any)",
        "poison": r"中毒|\bpoisoned\b",
        "burn": r"灼伤|\bburned\b",
        "sleep": r"睡眠|\basleep\b",
        "confuse": r"混乱|\bconfused\b",
        "paralyze": r"麻痹|\bparalyzed\b",
        "cure": r"(?:消除|恢复)[^。]*特殊状态|特殊状态[^。]*恢复|(?:remove|recovers? from)[^.]*special conditions",
        "status_immunity": r"不会陷入特殊状态|can't be affected by (?:any )?special conditions",
        "attachment_lock": r"energy can't be attached|无法从手牌[^。]{0,10}附着",
        "return_lock": r"can't be put into [^.]{0,25}hand|无法放回[^。]{0,8}手牌",
        "attack_lock": r"无法使用(?:「|[^。]{0,8}招式)|can't (?:attack|use (?!abilities))",
        "retreat_lock": r"无法撤退|不能撤退|can't retreat",
        "ability_lock": r"特性[^。]{0,20}(?:消除|失效|无法使用)|(?:no|can't use) abilities|lose (?:any|all) abilit|abilit(?:y|ies) (?:of [^.]+ )?(?:has|have) no effect",
        "tool_lock": r"宝可梦道具[^。]{0,10}效果[^。]*消除|pokemon tools? [^.]*?no effect",
        "evolution_lock": r"无法进化|can't evolve",
        "modify_type": r"属性变为|(?:is|becomes) [^.]{0,18}types? at the same time|\bit is \w+ and \w+ type\b",
        "modify_weakness": r"弱点[^。]{0,8}(?:变为|消除|按)|(?:has no|change [^.]*?) weakness|weakness(?: of [^.]+)? is now|apply weakness [^.]{0,30}as [×x]\d",
        "survive": r"不会.{0,5}昏厥|is not knocked out",
        "extra_attack": r"使用2次招式|招式[^。]{0,10}使用2次|use an attack [^.]*twice",
        "play_lock": r"无法从手牌(?:使出|将[^。]+放于场上)|can't play",
        "attack_requirement": r"这个招式,?只有在[^。]+才可(?:以)?使用|只有在[^。]+才可(?:以)?使用招式|can use this attack only if",
        "play_requirement": r"只有通过[^。]*才能被放于场上|put this pokemon into play only with",
        "attack_from_bench": r"即使这只宝可梦在备战区也能使用|use this attack (?:even )?if this pokemon is on your bench",
        "first_turn_attack": r"先攻玩家的最初回合也可以使用招式|can use attacks during your first turn",
        "setup_active": r"setting up to play[^.]*face down in the active spot",
        "use_previous_attacks": r"使用其所有进化前拥有的招式|use any attack from its previous evolutions",
        "use_bench_attacks": r"可以使用自己备战宝可梦所拥有的[^。]*招式|can use the attacks of any of your benched pokemon",
        "copy_attack": r"作为(?:这个|这只宝可梦的)招式|use it as this attack",
        "grant_attack": r"可以使用这张卡牌上的招式|can use (?:the|each) attack on this card",
        "modify_hp": r"最大hp|hp(?:为|「?[+-]\d+)|(?:has|gets?) [+-]\d+ hp",
        "modify_retreat": r"撤退】?所需|撤退费用|retreat cost",
        "as_basic": r"作为hp为|play this card as if it were",
        "end_turn": r"自己的回合结束。|your turn ends",
    },
    "triggers": {
        "setup": r"setting up to play|对战准备时",
        "during_turn": r"在自己的回合|during your turn",
        "on_play": r"从手牌使出|从手牌放|play this pokemon from your hand",
        "on_evolution": r"进行进化时|进化而来时|(?:to evolve|evolves? from)[^.]*during your turn",
        "on_attach": r"附着[^。]{0,20}时|when(?:ever)? you attach",
        "on_damage": r"受到[^。]{0,20}伤害时|damaged by an attack|takes damage from",
        "on_ko": r"昏厥】?时|when(?:ever)? [^.]*?knocked out",
        "on_switch": r"备战区[^。]{0,15}来到战斗场时|moves? from [^.]{0,20}bench to",
        "checkup": r"宝可梦检查|pokemon checkup",
        "turn_end": r"回合结束时|at the end of [^.]*turn",
        "continuous": r"只要|as long as|while (?:this|that)",
    },
    "gates": {
        "once_per_turn": r"回合[^。]{0,18}(?:使用1次|有1次机会)|once during|once per turn",
        "first_turn": r"最初.{0,6}回合|第1个回合|first turn",
        "last_turn": r"上一个.{0,6}回合|last turn",
        "next_turn": r"下一个.{0,6}回合|next turn",
        "optional": r"若希望|可以选择|\byou may\b",
        "up_to": r"最多|up to",
        "conditional": r"如果|只有|若[^希]|的话|\b(?:if|unless|only when)\b",
        "heads": r"正面|\bheads\b",
        "tails": r"反面|\btails\b",
        "discard_cost": r"弃牌区后才可|discard [^.]*?in order to use|only if you discard",
        "different": r"各不相同|不同属性|不同种类|\bdifferent\b",
        "named_card": r"「[^\d+\-」][^」]*」|in its name|named ",
        "no_stacking": r"不会叠加|more than 1 [^.]*?at a time|can't apply more than|doesn't stack",
        "prior_attack": r"上一个自己的回合[^。]*使用了「|used [^.]+ during your last turn",
        "prize_threshold": r"剩余奖赏卡张数为\d+张|exactly \d+ prize cards? remaining",
        "counter_threshold": r"exactly \d+ damage counters?",
        "hp_threshold": r"least hp remaining|\d+ hp or less remaining",
        "going_first": r"先攻玩家|if you go first",
        "going_second": r"后攻玩家|if you go second",
    },
    "board": {
        "active": r"这只宝可梦在战斗场|this pokemon is in the active spot",
        "bench": r"这只宝可梦在备战区|this pokemon is on your bench",
        "empty_hand": r"自己没有手牌|no cards? in your hand",
        "stadium": r"场上[^。]{0,12}竞技场|stadium in play",
        "behind_prizes": r"奖赏卡[^。]*比对手[^。]{0,12}多|more prize cards remaining",
        "damaged": r"身上[^。]{0,8}有伤害指示物|has (?:any |(?:at least|exactly) [0-9]+ )?damage counters?",
        "status": r"处于特殊状态|affected by (?:a |any )?special condition",
        "has_energy": r"附着[^。]{0,14}能量(?:的话|时)|has [^.]{0,45}energy attached",
        "has_tool": r"身上放有[^。]{0,10}道具|has [^.]{0,25}tool attached",
        "has_ability": r"拥有特性|has an ability|with (?:an ability|abilities)",
        "evolved": r"进化宝可梦|evolved pokemon",
        "basic": r"基础】?宝可梦|basic pokemon",
        "ex": r"宝可梦ex|pokemon ex\b",
        "tera": r"太晶|\btera\b",
        "ancient": r"古代|\bancient\b",
        "future": r"未来|\bfuture\b",
    },
    "targets": {
        "self": r"这只宝可梦|this pokemon|itself",
        "own": r"自己|\byour (?!opponent)|\byou (?:have|win|draw|take)\b",
        "opponent": r"对手|opponent",
        "both": r"双方|each player|both players|both active pokemon|both yours and your opponent",
        "active": r"战斗宝可梦|战斗场|active (?:pokemon|spot)|defending pokemon",
        "bench": r"备战|\bbench(?:ed)?\b",
        "pokemon": r"宝可梦|\bpokemon\b",
        "basic_energy": r"基本[^。]{0,5}能量|\bbasic (?:\w+ )?energy",
        "special_energy": r"特殊能量|special energy",
        "energy": r"能量|\benergy\b",
        "trainer": r"训练家|\btrainer",
        "tool": r"宝可梦道具|pokemon tool",
        "item": r"物品|\bitem\b",
        "supporter": r"支援者|\bsupporter",
        "stadium": r"竞技场|\bstadium\b",
    },
    "sources": {
        "deck": r"牌库(?:中|上方|下方)|从[^。]{0,6}牌库|\b(?:search|from|of|through) (?:your(?: opponent's)?|their|the) deck\b",
        "hand": r"(?:从|将|选择|自己|对手)[^。]{0,5}手牌|手牌中|(?:from|discard|in|reveal|shuffle) [^.]{0,22}\bhand\b",
        "discard": r"弃牌区中|从[^。]{0,6}弃牌区|(?:from|in) (?:your|their|the|your opponent's) discard pile",
        "prizes": r"奖赏卡中|从[^。]{0,6}奖赏|(?:from|of|among) [^.]{0,15}prize cards",
        "attached": r"身上附着|身上放有|energy from|attached to",
        "board": r"场上|战斗场|备战区的|\bin play\b|from (?:your|the) bench",
    },
    "counts": {
        "heads": r"正面(?:的)?次数|number of heads|each heads",
        "damage_counters": r"伤害指示物|damage counters?",
        "prizes": r"奖赏卡|prize cards?",
        "energy": r"能量|\benergy\b",
        "hand": r"手牌(?:数量|张数)|cards? in (?:your(?: opponent's)?|their) hand",
        "discard": r"弃牌区中|discard pile|discarded|放于弃牌区[^。]{0,10}张数",
        "bench": r"备战(?:区|宝可梦)[^。]{0,10}(?:数量|只数)|(?:benched pokemon|pokemon on [^.]{0,20}bench)",
        "pokemon": r"宝可梦(?:数量|的数量|的只数)|(?:number of|for each) (?:of )?(?:your |their )?(?:\w+ )?pokemon",
        "retreat": r"撤退|retreat cost",
        "hp": r"\bhp\b|剩余hp",
    },
}
COUNTING = re.compile(r"数量|张数|个数|次数|每[有个只张]|相同数量|[x×]\d+|for each|number of|amount of|times the|exactly \d+")
MATCHERS = {axis: [(tag, re.compile(pattern)) for tag, pattern in patterns.items()]
            for axis, patterns in PATTERNS.items()}

# Capture only unambiguous numerical phrases. Retain several values when a
# component mentions multiple limits, without guessing who owns each one.
QUANTITIES = {
    "remaining_prizes": r"剩余奖赏卡张数为(\d+)张|exactly (\d+) prize cards? remaining",
    "base_damage": r"伤害变为「?(\d+)|base damage is (\d+)",
    "remaining_hp": r"剩余hp均?变为「?(\d+)|until [^.]*?(\d+) hp remaining",
    "max_remaining_hp": r"(\d+) hp or less remaining",
    "damage_counters": r"exactly (\d+) damage counters?",
    "counter_multiplier": r"(double|triple|quadruple) the number of damage counters",
}
MULTIPLIERS = {"double": 2, "triple": 3, "quadruple": 4}

# Standard deck-building and play limits are kept apart from card-specific
# effects. In particular, a Stadium's reminder must not imply a discard effect.
LIMITS = {
    "one_ace": ("卡组中最多只能加入1张ace spec", "ace spec: you can't have", "you can't have more than 1 ace spec"),
    "one_supporter": ("在自己的回合只可以使用1张支援者卡", "you may play only 1 supporter card"),
    "items": ("在自己的回合可以使用任意张物品卡", "you may play any number of item"),
    "one_tool": ("在自己的回合可以将任意张宝可梦道具卡", "you may attach any number of pokemon tool",
                 "attach a pokemon tool to 1 of your pokemon that doesn't"),
    "one_stadium": ("在自己的回合,可以将1张竞技场卡", "you may play only 1 stadium card"),
}
TM = re.compile(r"(●+|(?:【[^】]+】)+)\s*([^\s]+)(?:\s+(\d+[+×-]?))?")
LOCATION = {"attack": "attacks", "ability": "abilities"}
COMMON_FIELDS = ("id", "name", "category", "regulation_mark", "hp", "retreat",
                 "evolves_from", "pokedex", "review_fields", "stadium_half")


def normalize(text):
    return " ".join(unicodedata.normalize("NFKC", text).lower()
                    .replace("’", "'").replace("é", "e").split())


def annotate(kind, text, location, *, name=None, attack=None, basic_energy=False):
    """Return sparse multi-label hints for one structured source component."""
    body = normalize(text)
    row = {"kind": kind, "ref": location}
    if name:
        row["name"] = name
    for axis, matchers in MATCHERS.items():
        if axis == "counts" and not COUNTING.search(body):
            continue
        if labels := [tag for tag, matcher in matchers if matcher.search(body)]:
            row[axis] = labels
    if body:
        row["hash"] = sha256(body.encode()).hexdigest()[:16]
        for key, pattern in QUANTITIES.items():
            for match in re.finditer(pattern, body):
                value = next(v for v in match.groups() if v is not None)
                n = int(value) if value.isdecimal() else MULTIPLIERS[value]
                row.setdefault("quantities", {}).setdefault(key, []).append(n)
    effects = row.setdefault("effects", [])
    if "draw" in effects and "deck" not in row.get("sources", []):
        row.setdefault("sources", []).append("deck")
    # Being attached is a condition for most Special Energy cards. It is
    # not by itself an instruction to attach another Energy.
    if kind == "energy" and "attach_energy" in effects and not re.search(r"附着回|reattach", body):
        effects.remove("attach_energy")
    if basic_energy and "provide_energy" not in effects:
        effects.append("provide_energy")
    if attack is not None:
        cost = attack.get("cost")
        row["cost"] = [label(c) for c in cost] if cost is not None else None
        row["damage"] = damage = str(attack.get("damage") or "")
        row.setdefault("triggers", []).insert(0, "attack")
        if damage:
            row["formula"] = {"+": "plus", "-": "minus", "×": "times",
                              "x": "times"}.get(damage[-1], "fixed")
            # Plain printed damage is already a complete observation, but an
            # unknown additional sentence should remain visible to reviewers.
            if body and not effects:
                row["unclassified"] = True
            effects.insert(0, "damage")
    if not effects:
        row["unclassified"] = True
    return row


def rule_components(card, row):
    rules = card.get("rules") or []
    kind = card["category"]
    if kind == "pokemon":
        for i, rule in enumerate(rules):
            yield annotate("rule", rule, f"rules/{i}")
        return
    body, refs, limits = [], [], set()
    i = 0
    while i < len(rules):
        rule = rules[i]
        # Six CN Technical Machines encode the granted attack in two rule
        # fragments, including the cost symbols, rather than in "attacks".
        machine = TM.fullmatch(rule) if card["name"].startswith("招式学习器 ") else None
        if machine and not card.get("attacks") and i + 1 < len(rules):
            symbols, name, damage = machine.groups()
            cost = (["无色"] * len(symbols) if symbols.startswith("●")
                    else re.findall(r"【([^】]+)】", symbols))
            yield annotate("attack", rules[i + 1], f"rules/{i},{i + 1}", name=name,
                           attack={"cost": cost, "damage": damage})
            i += 2
            continue
        # Some snapshots store a play limit as a final paragraph in the
        # effect itself, others expose it as a separate rule.
        fragments = []
        for clause in rule.splitlines():
            normalized = normalize(clause)
            reminder = next((k for k, prefix in LIMITS.items()
                             if normalized.startswith(prefix)), None)
            if reminder:
                limits.add(reminder)
            elif normalized:
                fragments.append(clause)
        if fragments:
            body.extend(fragments)
            refs.append(str(i))
        i += 1
    if limits:
        row["limits"] = sorted(limits)
    basic = kind == "energy" and "basic" in row["tags"]
    ref = "rules/" + ",".join(refs) if refs else "subtypes" if basic else "text"
    raw = "\n".join(body) if rules or basic else card.get("text", "")
    part = annotate(kind, raw, ref, basic_energy=basic)
    if kind == "trainer" and {"supporter", "item"}.intersection(row["tags"]):
        triggers = part.setdefault("triggers", [])
        if "on_play" not in triggers:
            triggers.append("on_play")
    yield part


def classify(card, pool=None):
    if card["category"] not in {"pokemon", "trainer", "energy"}:
        raise ValueError(f"Unknown card category for {card['id']}")
    row = {k: card[k] for k in COMMON_FIELDS if k in card}
    row["types"] = [label(x) for x in card.get("types", [])]
    row["tags"] = [label(x) for x in card.get("subtypes", [])]
    if "stage" in card:
        row["stage"] = label(card["stage"])
    for field in ("weaknesses", "resistances"):
        if field in card:
            row[field] = [{**x, "type": label(x["type"])} for x in card[field]]
    if pool is not None:
        row["in_pool"] = card["id"] in pool
    parts = []
    for kind, field in LOCATION.items():
        for i, item in enumerate(card.get(field, [])):
            parts.append(annotate(kind, item.get("text", ""), f"{field}/{i}",
                                  name=item.get("name"), attack=item if kind == "attack" else None))
    parts.extend(rule_components(card, row))
    if not parts:
        # Retain an atypical Pokémon with only an unstructured rule.
        parts.append(annotate("rule", card.get("text", ""), "text"))
    row["components"] = parts
    return row


def rust_pool(binary, region, data):
    # The CLI resolves data paths relative to its working directory. Isolate
    # the exact requested bytes so a custom snapshot isn't compared to stale IDs.
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work) / "data"
        folder.mkdir()
        (folder / f"{region}.jsonl").write_bytes(data)
        result = subprocess.run([str(Path(binary).resolve()), "pool", region, "--cards", str(folder / f"{region}.jsonl")],
                                cwd=work, check=True, stdout=subprocess.PIPE)
    pool = json.loads(result.stdout)
    ids = {c["id"] for c in pool["cards"]}
    if len(ids) != pool["playable"] or pool["records"] != len(data.splitlines()):
        raise ValueError(f"{region}: Rust pool counts do not match the supplied snapshot")
    return ids


def summarize(rows, digest):
    kinds, uncategorized = Counter(), Counter()
    labels = {axis: Counter() for axis in MATCHERS}
    totals, included, gaps = Counter(), Counter(), Counter()
    for row in rows:
        cat = row["category"]
        totals[cat] += 1
        if row.get("in_pool"):
            included[cat] += 1
        for part in row["components"]:
            kind = part["kind"]
            kinds[kind] += 1
            if part.get("unclassified"):
                uncategorized[kind] += 1
            for axis in labels:
                labels[axis].update(part.get(axis, []))
            if row.get("in_pool") is False:
                gaps.update(part["effects"])
    result = {
        "source_sha256": digest, "cards": len(rows), "categories": totals,
        "components": sum(kinds.values()), "by_kind": kinds,
        "unclassified": sum(uncategorized.values()), "unclassified_by_kind": uncategorized,
        "review_cards": sum(bool(r.get("review_fields")) for r in rows), "hints": labels,
    }
    if "in_pool" in rows[0]:
        result["pool"] = {"cards": sum(included.values()), "categories": included,
                          "outside_pool_effect_hints": gaps}
    return result


def index_snapshot(source, destination, region, pool_binary=None):
    if source.resolve() == destination.resolve():
        raise ValueError("Input and output must be different files")
    card_sets.protect_sources(source.parent, destination)
    raw = card_sets.read_snapshot(source)
    cards = [json.loads(line) for line in raw.splitlines()]
    ids = {c["id"] for c in cards}
    if not cards or len(ids) != len(cards):
        raise ValueError(f"{source}: empty snapshot or duplicate ID")
    pool = rust_pool(pool_binary, region, raw) if pool_binary else None
    if pool is not None and not pool <= ids:
        raise ValueError(f"{source}: foreign IDs in Rust pool")
    rows = [classify(card, pool) for card in sorted(cards, key=lambda c: c["id"])]
    result = summarize(rows, sha256(raw).hexdigest())
    destination.parent.mkdir(parents=True, exist_ok=True)
    with destination.open("w", encoding="utf8", newline="\n") as output:
        for row in rows:
            output.write(json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data-dir", type=Path, default=DEFAULT_DATA)
    parser.add_argument("--out-dir", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--pool", type=executable, help="local cardlab executable for optional ID comparison")
    args = parser.parse_args()
    summary = {}
    for region in REGIONS:
        path = Path(f"{region}.jsonl")
        counts = index_snapshot(args.data_dir / path, args.out_dir / path, region, args.pool)
        summary[region] = counts
        print(f"{region}  cards={counts['cards']}  components={counts['components']}  "
              f"unclassified={counts['unclassified']}  pool={counts.get('pool', {}).get('cards', '-')}")
    output = args.out_dir / "summary.json"
    card_sets.protect_sources(args.data_dir, output)
    output.write_text(
        json.dumps(summary, ensure_ascii=False, sort_keys=True, indent=2) + "\n", encoding="utf8")


if __name__ == "__main__":
    main()
