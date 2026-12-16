"""Render only public changes from an offline, locally verified CardLab trace."""
import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess

if __package__:
    from .rust_bins import release_binary
    from . import card_sets
else:
    from rust_bins import release_binary
    import card_sets

ROOT = Path(__file__).resolve().parents[1]
VERBS = {
    "first": "选择先后攻", "place": "放置", "ready": "准备完成", "attach": "附能",
    "attack": "攻击", "end": "结束回合", "equip": "装备", "evolve": "进化",
    "pick": "检索选择", "play": "出牌", "power": "发动特性", "promote": "补位",
    "resolve": "结算", "retreat": "撤退", "skip": "跳过", "stadium": "打出场地",
    "stop_search": "停止检索", "ultra": "支付检索费用", "use_stadium": "使用场地",
    "machine": "使用学习器", "copy": "复制招式",
    "pair_stadium": "合并打出传说竞技场",
}


def describe(unit, names):
    if not unit:
        return "空"
    parts = [unit["name"], f'最大HP {unit["max_hp"]}', f'指示物 {unit["counters"]}']
    for cid, count in Counter(unit["energy"]).items():
        parts.append(f"{names.get(cid, cid)}×{count}")
    if unit["tool"]:
        parts.append(names.get(unit["tool"], unit["tool"]))
    return " ".join(parts)


def render(rows, names, turn=None, step=None):
    stadium = None
    for row in rows:
        if row["kind"] == "header":
            continue
        if row["kind"] == "end":
            if turn is None and step is None:
                result = row["outcome"]
                winner = result["winner"]
                label = "截断" if row["truncated"] else "平局" if winner is None else f"座位 {winner} 胜"
                yield f'结束  {label}（{result["reason"]}）  {row["turns"]} 回合  {row["steps"]} 步'
            return
        public = row["public"]
        previous = stadium
        if public:
            stadium = public["stadium"]
        if turn is not None and row["turn"] != turn or step is not None and row["step"] != step:
            continue
        heading = f'第 {row["step"]:03} 步  回合 {row["turn"]}  座位 {row["actor"]}'
        if not public:
            yield heading + "  准备中，场面隐藏"
            continue
        verb = VERBS.get(row["action"], row["action"])
        yield f'{heading}  {verb}'
        if row["turn"] != public["turn"]:
            yield f'  进入回合 {public["turn"]}'
        if public["coins"]:
            yield "  抛币  " + " ".join("正" if head else "反" for head in public["coins"])
        if previous != stadium:
            value = f"座位 {stadium[0]} 的 {names.get(stadium[1], stadium[1])}" if stadium else "空"
            if stadium and public.get("stadium_partner"):
                value += f'（{stadium[1]} + {public["stadium_partner"]}）'
            yield f"  场地  {value}"
        for seat, details in enumerate(public["seats"]):
            changes = []
            for key, label in (("drawn", "抽牌"), ("knocked_out", "昏厥"),
                               ("prizes_taken", "领取奖赏"), ("deck_delta", "牌库"),
                               ("hand_count_delta", "手牌"), ("discard_delta", "弃牌")):
                if details[key]:
                    changes.append(f'{label} {details[key]:+}')
            if details["needs_promotion"]:
                changes.append("待补位")
            if changes or details["field"]:
                changes.append(f'剩余奖赏 {details["prizes_left"]}')
                yield f'  座位 {seat}  ' + "  ".join(changes)
            for change in details["field"]:
                before = describe(change["before"], names)
                after = describe(change["after"], names)
                yield f'    位置 {change["slot"]}  {before} → {after}'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    selected = parser.add_mutually_exclusive_group()
    selected.add_argument("--turn", type=int)
    selected.add_argument("--step", type=int)
    args = parser.parse_args()
    try:
        path = args.trace.resolve()
        check = subprocess.run([release_binary("examples/trace"), "replay", path],
                               cwd=ROOT, capture_output=True, encoding="utf-8")
        if check.returncode:
            parser.error(check.stderr.strip() or "回放校验失败")
        with path.open(encoding="utf-8") as stream:
            region = json.loads(next(stream))["offline"]["region"]
            if region not in ("zh-CN", "en"):
                parser.error("未知语言")
            cards = card_sets.read_snapshot(ROOT / f"data/{region}.jsonl")
            names = {card["id"]: card["name"] for card in map(json.loads, cards.splitlines())}
            printed = False
            for line in render(map(json.loads, stream), names, args.turn, args.step):
                printed = True
                print(line)
            if not printed:
                parser.error("回放中没有对应的回合或步骤")
    except BrokenPipeError:
        return
    except (OSError, ValueError, KeyError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
