# Opening hands and Prizes at the 2026 Fuzhou Open finals

**English** · [简体中文](openings.zh-CN.md) · [All guides](../README.md)

Run both commands from the repository root. The script uses the Python standard library to turn [finals submissions](../../data/recent/decks.jsonl) into a [per-deck table](../../reports/fuzhou/openings.csv). Use `--input` and `--output` for other files in the same format.

```sh
python3 tools/openings.py --samples 5000 --seed 42
python3 -m unittest discover -s tests -p 'test_openings.py'
```

Each row represents one submission, keyed by `tournament_id`, `rank`, `slot` and `deck_id`, with the original `event`, `date` and `archetype`. Under the [event rules](https://www.pokemon.cn/tcg/event/24745.html) each player used a locked list on December 6, 2026. The table measures opening consistency. Neither standings nor simulated hands reveal match win rates.

## Sampling

Simulate at least 5,000 successful setups independently per list. Draw the first 13 cards from 60 without replacement. If the first seven have no Basic Pokémon, reshuffle all 60 and repeat. For valid hands the next six become face-down Prizes. This matches sampling from a full shuffle. Failures count as mulligans and leave the successful sample quota unchanged. Each row uses the global seed and its four keys. Reordering input preserves results under the same Python version.

- `basics` counts cards classified as `Pokemon` with the `Basic` tag. `basic_energy` counts the `Basic Energy` category. Both count copies.
- `singletons` counts names appearing exactly once. Art variants and same-name cards with different attacks count together.
- Only [ordinary setup](https://www.pokemon.cn/tcg-rules-howtoplay?pageName=basic_rules04/) is measured. The calculation excludes opposing mulligan compensation, judge intervention, the first turn's draw, Fossils and special starters. It does not match Energy types to attacks. It relies on source categories and tags and stops on incorrect deck size or no recognizable Basic.

## Reading the results

Probabilities range from 0 to 1. The following fields have exact combinatorial values and corresponding `mc_` estimates rounded to eight decimals. `samples` counts successful setups per list. At 5,000 independent samples the maximum standard error for a probability is about 0.71 percentage points. Use exact values for close comparisons.

| Field | Meaning |
|---|---|
| `p_mulligan` | Chance the first seven cards contain no Basic Pokémon |
| `mean_redraws` | Average redraws before success, possibly greater than one |
| `p_basic_energy` | Chance of at least one Basic Energy in a valid hand |
| `p_bench` | Chance of at least two Basics in a valid hand, allowing a Bench |
| `p_energy_and_bench` | Chance of both Basic Energy and a spare Basic in a valid hand |
| `mean_prized_basics` | Average Basic Pokémon among six Prizes after a valid hand |

The simulation-only `mc_p_prized_singleton` measures the chance that at least one single-copy card is prized. More singletons usually raise it. It gives each card equal strategic weight.

With 11 Basics and ten Basic Energy in 60 cards, the first hand fails about 22.24% of the time, with 0.286 redraws on average. Valid hands have Basic Energy about 71.86% of the time, an extra Basic 48.78% and both 32.59%. Multiplying the first two probabilities overestimates their intersection because the events are dependent.

## Checking exact values

Let `C(n,k)` denote combinations and `b` and `e` count Basic Pokémon and Basic Energy. Total hands `T = C(60,7)`, failures `F = C(60-b,7)` and valid hands `V = T-F`.

- The first hand fails with probability `F/T`. Reshuffling the whole deck each time gives `F/V` expected redraws.
- Valid hands without Basic Energy number `U = C(60-e,7) - C(60-b-e,7)`. Those with exactly one Basic number `S = b × C(60-b,6)`. Their intersection is `I = b × C(60-b-e,6)`. The probabilities of Energy, a possible Bench and both are `1-U/V`, `1-S/V` and `(V-U-S+I)/V`.
- Failed hands have zero Basics, so a valid hand averages `h = 7bT/(60V)` Basics. Six Prizes from the remaining 53 cards contain `6(b-h)/53` Basics on average. A lone Basic must be in every valid hand, so its chance of being prized is zero.
