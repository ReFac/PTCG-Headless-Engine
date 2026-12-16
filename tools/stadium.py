"""Physical identities for Legendary Stadiums (DLR 094–099).

The feed can give both halves the same text and reprint signature. Register
additional printings with their actual side before accepting a new release.
https://www.pokemon.com/static-assets/content-assets/cms2/pdf/trading-card-game/checklist/dlr_web_cardlist_en.pdf
https://www.pokemon-card.com/ex/m6/
"""

PAIRS = {
    "Legendary Pyroduct": {"me6-94": "left", "me6-95": "right"},
    "Legendary Summit": {"me6-96": "left", "me6-97": "right"},
    "Legendary Trench": {"me6-98": "left", "me6-99": "right"},
}


def split_halves(cards):
    """Split a merged record and keep genuine reprints on the same side."""
    for card in cards:
        name = card["name"]
        if "Stadium" not in card["subtypes"] or not name.startswith("Legendary "):
            yield card
            continue
        groups = {}
        for pid in card["printings"]:
            side = PAIRS.get(name, {}).get(pid)
            if side is None:
                raise ValueError(f"review Legendary Stadium half {pid} ({name})")
            groups.setdefault(side, []).append(pid)
        for side, ids in groups.items():
            yield dict(card, id=ids[0], printings=ids, stadium_half=side)
