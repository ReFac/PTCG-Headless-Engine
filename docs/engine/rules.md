# Standard Constructed battle rules

**English** · [简体中文](rules.zh-CN.md) · [All guides](../README.md)

These notes cover one-on-one play with physical cards, as reviewed on December 14, 2026. Use them to design tests and compare behavior with the rules. See the engine documentation and tests for implemented actions. The rulebook supplies the defaults, each format determines legality, and card text and errata define exceptions. Pocket, draft, Expanded, scoring and tournament penalties are outside this guide.

## Choose the environment

| Question | International English (Play! Pokémon) | Mainland China (Simplified Chinese) |
|---|---|---|
| Regulation marks | H, I, J. See the [tournament handbook `4.1](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf#page=9) and [Standard bans](https://www.pokemon.com/us/play-pokemon/about/pokemon-tcg-banned-card-list/). | G, H, I, J and eight Basic Energy types. See the [November 16 format update](https://www.pokemon.cn/tcg-rules-regulation). |
| First legal date | Usually the second Friday after US release. Check staggered releases and promos separately. Equivalent reprints of legal cards can qualify earlier. | Follow local announcements and releases. G remains legal. [J joined on September 16.](https://www.pokemon.cn/tcg/other/23520.html) |
| “Up to N” | Usually 0–N for attack effects and 1–N otherwise. When searching the deck or discard pile for unrestricted cards, take at least one if available. | [Advanced guide](https://www.pokemon.cn/misc/21231.html) II D-05 generally uses 1–N. Check special wording for hidden zones and optional effects. |
| Simultaneous effects during Checkup | The next player decides the order under the [February 2026 ruling](https://professorprogram.pokemon.com/news/11473085). | The affected Pokémon's owner decides under advanced guide I F. |
| Both meet the same number of win conditions | Under the [handbook `7.4.3.1](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf#page=21) and February ruling, play a six-Prize tiebreaker with a fresh choice of starting player. Win by taking the lead in remaining Prizes or winning another way. | Advanced guide I E allows a draw or, when a decision is needed, a fresh one-Prize Sudden Death game. Check the event regulations. |

Even with the same marks, the two pools differ. Fix the region and pool snapshot for each game. Internationally, older prints must match in name and function after applying current [errata](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/trading-card-game/tcg_errata.pdf). For Chinese prints use the official list. A dataset may retain only current representative prints. A new Pokémon with the same name does not make an older, functionally different card legal again.

## Decks, identity and zones

- [Standard Constructed](https://www.pokemon.cn/tcg-about) requires exactly 60 cards and at least one Basic Pokémon. Except for Basic Energy and explicit exceptions, allow four copies per official name. Include printed Trainer prefixes, regional forms and suffixes such as ex. All characters on Professor's Research share one limit, as do those on Boss's Orders.
- Allow one [ACE SPEC](https://press.pokemon.com/en/MEDIA-ALERT-New-Pokemon-Trading-Card-Game-Scarlet-VioletTemporal-Force) across all names and categories, including Special Energy. The eight usual Basic Energy types are Grass, Fire, Water, Lightning, Psychic, Fighting, Darkness and Metal. Any type can pay a Colorless cost. Track Special Energy cards, units supplied and activation conditions separately.
- **Functional identity**. Alternate art, foil, rarity, flavor text and collector number rarely matter. Before merging, compare name, type, stage, evolution source, element, HP, Abilities, attack costs and effects, Weakness, Resistance, Retreat Cost, Rule Boxes and tags referenced by other cards. Keep distinct functions even for the same name. Count physical instances separately from definitions.
- Each player's [play area](https://www.pokemon.cn/tcg-rules-howtoplay?pageName=basic_rules03/) normally holds one Active Pokémon and up to five Benched Pokémon. There is a shared Stadium slot. The deck is ordered, the hand has no size limit, Prizes are usually face down and both players can inspect discard piles. Previous stages and attachments stay with their Pokémon without occupying extra slots.
- **Information boundaries**. Players normally see hand, deck and Prize counts, public board state and discards. A player sees their own hand. Hide deck order, unrevealed opposing cards and unseen Prizes except during authorized reveals. Legal actions can leak information if a search that may fail appears only when a target exists.

## Setup

See [game setup](https://www.pokemon.cn/tcg-rules-howtoplay?pageName=basic_rules04/), [mainland tournament rules, chapter 11](https://www.pokemon.cn/misc/21184.html) and [international handbook `7.4.1–2](https://www.pokemon.com/static-assets/content-assets/cms2/pdf/play-pokemon/rules/play-pokemon-tcg-tournament-handbook-en.pdf#page=20).

1. Before drawing, decide who chooses the starting player, usually by rock-paper-scissors or a coin flip. Each player shuffles and draws seven cards.
2. If neither has a Basic, both reveal, reshuffle and redraw without compensation. If only one lacks a Basic, the other sets their Active, optional Bench and six Prizes before seeing the failed hand. The player without a Basic shuffles it back and draws seven until setup succeeds. The head judge can intervene after eight failed mulligans internationally or nine or more in mainland China.
3. Place one Basic face down as Active and optionally Bench more Basics. Set aside the top six cards face down as Prizes. A normal setup leaves 47 cards in the deck.
4. The player with fewer mulligans may draw from zero up to the difference. Choose the total before seeing any extra cards. They may add Benched Pokémon but must keep the chosen Active. Reveal both sides when ready.

### Basics and special starters

[Setup eligibility](../../src/game/setup.rs) uses the printed Pokémon stage. Of 2,472 Chinese cards, 1,293 are Basics. Of 2,187 English cards, 1,133 are Basics. Trainer cards such as Fossils that count as Basics only in play cannot meet the deck requirement or prevent a mulligan.

- [Snorlax Doll's official Q&A](https://www.pokemon-card.com/rules/faq/search.php?page=6&regulation=all&sc_group_id=901) permits Active or Bench placement at setup. English Cinderace `me1-28` with [Explosiveness](https://www.pokemon-card.com/rules/faq/search.php?freeword=%E3%82%A8%E3%83%BC%E3%82%B9%E3%83%90%E3%83%BC%E3%83%B3&regulation_faq_main_item1=all) may only start Active. With a special starter and no printed Basic, play it or reveal the hand and mulligan.
- Judge-assisted setup is off by default. When enabled, reveal cards from the shuffled deck until the first Basic. Keep it, reshuffle the rest and draw six. Mainland rules add the number revealed divided by seven, rounded up, to normal net compensation. After 64 consecutive natural hands without a starter, the API returns a single mulligan action. The next step resumes natural shuffling.

## Turn sequence

Under [how to play](https://www.pokemon.cn/tcg-rules-howtoplay?pageName=basic_rules05/) and the [advanced guide I A–C and II A](https://www.pokemon.cn/misc/21231.html), draw one card at the start of each turn. Failing that draw loses the game. Drawing the last card still allows a turn. Take actions in any legal order, then attack or end the turn. Card text can override these defaults.

| Action | Default restrictions |
|---|---|
| Bench a Basic | Place Basics from hand one at a time in open slots. |
| Evolve | Match the evolution source on the Bench or in the Active Spot. Usually prohibited on either player's first turn and for Pokémon just played or already evolved this turn. Keep damage counters, Energy and Tools. Clear Special Conditions and previous attack effects. Use the new attacks and Abilities. |
| Attach Energy | Manually attach one card from hand per turn to a friendly Pokémon. Effects can provide extra attachments. |
| Items and Tools | Play multiple Items, discarding after use. Tools are a separate category. Normally attach one per Pokémon, with no voluntary replacement. Tools stay through evolution and retreat. |
| Supporter | Play at most one per turn and discard after use. The first player cannot play one on their first turn. |
| Stadium | Normally play one per turn, with a different name from the current Stadium. Discard the old one. Both players follow the text. [Delta Reign](https://press.pokemon.com/en-CA/releases/MEDIA-ALERT-New-Pokemon-Trading-Card-Game-Mega-EvolutionDelta-Reign-Ex) Legendary Stadium halves enter together. Keep both halves distinct. |
| Ability | Track continuous, triggered and activated effects and limits per Pokémon, shared name or game. Usually usable from the Bench and followed by other actions. |
| Retreat | Once per turn with a Benched replacement. Choose and discard enough Energy, swap positions and keep damage and other attachments. A full Bench still allows retreat. Effect-driven switches have a separate count. |
| Attack | Choose an available attack on the Active Pokémon. The first player cannot attack on their first turn. Energy remains attached unless the effect says otherwise. Normal actions end after attacking. |

### Effects and damage

1. Apply current errata. Check conditions and costs. Publicly impossible activated Abilities, Items and Supporters generally cannot be declared. Once declared, resolve as much as possible in order, respecting clauses such as “if you do.” A filtered search of a hidden deck may usually fail. Reveal selected cards as directed. In public zones take the required number or as many as available. Follow explicit shuffle instructions. Internationally, an instruction only to shuffle cards back causes no shuffle if nothing goes back.
2. Check Energy, conditions and restrictions, then attack failure and Confusion, then pre-damage effects. Apply the attack's printed calculation, attacker modifiers, Weakness, Resistance and defender modifiers in order. Use the attacker's type. Weakness and Resistance normally apply only to the Active. Stop damage calculation when the applicable stage reduces it to zero or less. Independent effects can still resolve.
3. Each damage counter represents 10 damage. Placing or moving counters bypasses Weakness and effects triggered only by attack damage. Benched [Tera Pokémon ex](https://www.pokemon.com/us/pokemon-tcg/pokemon-cards/series/sv03/210) are protected from attack damage from either side. Counters can still be placed.
4. Resolve remaining attack effects, damage responses and Knock Outs. International [ruling updates](https://professorprogram.pokemon.com/news/11473085) require finishing the original effect before handling resulting triggers. During a turn, the turn player orders simultaneous Knock Out or Energy attachment triggers. The opponent may still need to make a choice.

### Special Conditions and Pokémon Checkup

[Pokémon Checkup](https://www.pokemon.cn/tcg-rules-howtoplay?pageName=basic_rules07/) happens between turns for both players. Poison and Burn can coexist with one of Asleep, Paralyzed or Confused. The last three replace each other. Evolving or returning to the Bench normally clears conditions. Asleep or Paralyzed Pokémon cannot attack or retreat, though effects may switch them.

- In order, place one counter for Poison, place two for Burn and flip to recover on heads, flip to wake on heads, then clear Paralysis after the affected player's next turn.
- A Confused Pokémon can retreat. Flip when attacking. On tails the attack fails, place three counters on the attacker and end the turn.
- Order other Checkup effects relative to the entire conditions group. Finish all Checkup effects before processing Knock Outs and starting the next turn's draw.

## Knock Outs and winning

Under [Knock Outs and victory](https://www.pokemon.cn/tcg-rules-howtoplay?pageName=basic_rules06/) and the [advanced guide I D–F](https://www.pokemon.cn/misc/21231.html), check both sides' HP at the appropriate resolution point for an attack, Ability, Trainer or Checkup. Resolve triggers and discard the Knocked Out Pokémon, previous stages and attachments. The opponent chooses Prizes from their own Prize cards and puts them in hand. Usually take one per Pokémon, two for a Pokémon ex and three for a [Mega Evolution Pokémon ex](https://community.pokemon.com/en-us/discussion/20205/letter-to-the-community-september-19-2025), subject to card rules and modifiers.

At the same checkpoint, count each player's win conditions (all own Prizes taken and no opposing Pokémon in play). More conditions win. Equal positive counts give a draw or tiebreaker according to region. Otherwise fill each empty Active Spot from the Bench. When both promote, the next player chooses first. Other endings include failing the opening draw of a turn, concession and explicit card effects. Record automated step limits separately from game results.

[Local single-player debugging](api.md#single-player-debugging) supports concession, positional Prize selection, Checkup ordering and a match clock. Automated games omit the tournament clock and concession action.

## Suggested regression cases

These are acceptance criteria. Consult the tests for actual coverage.

| Setup and action | Expected result |
|---|---|
| Three copies of one Pokémon and two of a same-name version with different attacks | Keep two definitions. The deck exceeds the cap even after changing the art on two copies. |
| Both mulligan twice and A mulligans three more times | Only B may draw 0–3 extra cards. New Basics may join the Bench. The Active stays. |
| The second player draws after the first player's opening turn | Attacks and Supporters are allowed. Evolution usually remains prohibited. |
| Start a turn with one card left | Draw and play. Lose if still empty at the next required opening draw. |
| Retreat with a full Bench, then use a switch effect | The switch works. A second voluntary retreat is unavailable. |
| Evolve a Poisoned, Burned and Asleep Active | Clear all three conditions. Keep damage and attachments. |
| Attack for 50, add 10, double for Weakness and reduce by 20 | Deal 100. Directly placing five counters adds only 50. |
| Both have one Prize left, both Actives are Knocked Out and only A has a Bench | A wins with two conditions to B's one. |
| Change the opponent's hidden hand and deck order while keeping visible facts fixed | At the same decision point, public observations and legal actions stay identical. |
