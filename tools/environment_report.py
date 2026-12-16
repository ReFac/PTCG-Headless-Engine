"""Measure executable card identities against all eligible regional cards."""
from argparse import ArgumentParser
from pathlib import Path
import json
import subprocess

if __package__:
    from .rust_bins import executable, release_binary
    from . import card_sets
else:
    from rust_bins import executable, release_binary
    import card_sets

ROOT = Path(__file__).resolve().parents[1]


def measure(binary, region, as_of=None):
    command = [binary, "serve", region]
    if as_of:
        command.extend(["--as-of", as_of])
    output = subprocess.check_output(command, cwd=ROOT, input=b'{"op":"coverage"}\n{"op":"pool"}\n')
    coverage, pool = map(json.loads, output.splitlines())
    if coverage["scope"]["mode"] != "standard" or coverage["scope"] != pool["scope"]:
        raise ValueError(f"{region}: wrong catalog")
    active = {c["canonical_id"] for c in pool["cards"]}
    missing = {c["canonical_id"] for c in coverage["missing"].values()}
    if (None in active | missing or active & missing or len(active) != coverage["playable"]
            or len(active | missing) != coverage["eligible"]):
        raise ValueError(f"{region}: incomplete or overlapping coverage accounting")
    return coverage, active, active | missing


def report(binary, as_of=None):
    cn, playable_cn, cn_ids = measure(binary, "zh-CN", as_of)
    en, playable_en, en_ids = measure(binary, "en", as_of)
    both = cn_ids & en_ids
    gaps = (playable_en ^ playable_cn) & both
    ready = playable_cn | playable_en
    return {
        "complete": cn["complete"] and en["complete"],
        "regions": {"zh-CN": cn, "en": en},
        "unique": {"eligible": len(cn_ids | en_ids), "playable_in_any_eligible_region": len(ready),
                   "playable_in_every_eligible_region": len(ready - gaps)},
        "shared": {"eligible_in_both": len(both), "playable_in_both": len(playable_cn & playable_en),
                   "only_playable_in_zh": sorted(gaps & playable_cn),
                   "only_playable_in_en": sorted(gaps & playable_en)},
    }


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=executable, default=release_binary("cardlab"))
    parser.add_argument("--as-of")
    parser.add_argument("--out", type=Path, default=ROOT / "reports/cards/environment.json")
    parser.add_argument("--require-complete", action="store_true", help="exit 1 if either pool is empty or incomplete")
    parser.add_argument("--require-region", choices=("zh-CN", "en"), action="append", default=[],
                        help="require complete coverage of this region, retaining both regions in the report")
    args = parser.parse_args()
    card_sets.protect_sources(ROOT / "data", args.out)
    result = report(args.binary.resolve(), args.as_of)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf8")
    for name, data in result["regions"].items():
        total, available = data["eligible"], data["playable"]
        percent = f"{available / total:.2%}" if total else "n/a"
        print(name, data["scope"]["as_of"], f"{available}/{total}", percent, data["reasons"])
    print(result["shared"], result["unique"])
    if any(not result["regions"][name]["complete"] for name in args.require_region):
        raise SystemExit(1)
    if args.require_complete and not result["complete"]:
        raise SystemExit(1)
