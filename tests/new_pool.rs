//! Exercise each newly compilable ID through the public API, without injecting
//! state. We condition the opening on the focus line and use only legal moves.
//! These synthetic lists are only used to detect engine regressions. A card
//! entering play does not imply every optional effect had a valid target.
use cardlab::{
    cards::{Card, Element, Kind, Trainer},
    game::Observation,
    links::Link,
    mechanics::Power,
    policy::Policy,
    Action, Catalog, Deck, Game, Phase,
};
use cardlab::{
    game::items::{program::Instruction, Item},
    mechanics::Tool,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde_json::Value;
use std::collections::HashSet;

fn family(c: &Catalog, mut id: usize) -> Vec<usize> {
    let mut line = vec![id];
    while let Some(name) = &c.cards[id].stats().evolves_from {
        id = c
            .cards
            .iter()
            .position(|x| {
                &x.name == name && (matches!(x.kind, Kind::Pokemon(_)) || x.relic().is_some())
            })
            .unwrap();
        assert!(!line.contains(&id), "evolution cycle at {name}");
        line.push(id);
    }
    line.reverse();
    line
}

fn program(c: &Card) -> Option<Instruction> {
    if let Kind::Trainer(Trainer::Extra(Item::Program(t))) = c.kind {
        Some(t)
    } else {
        None
    }
}

fn trainer_requirements(c: &Catalog, target: usize, required: &mut Vec<usize>) {
    use Instruction::*;
    let Some(card) = program(&c.cards[target]) else {
        return;
    };
    let cards = &c.cards;
    let rocket = |c: &Card| c.name.starts_with("火箭队的") || c.name.starts_with("Team Rocket");
    let ogre = |c: &Card| {
        c.stats().prizes == 2 && (c.name.contains("厄诡椪") || c.name.contains("Ogerpon"))
    };
    let mut find = |test: &dyn Fn(&Card) -> bool| {
        let id = cards
            .iter()
            .enumerate()
            .filter(|(_, c)| c.basic() && test(c))
            .find(|(_, c)| required.iter().all(|&id| cards[id].name != c.name))
            .map(|(i, _)| i)
            .unwrap();
        required.push(id)
    };
    match card {
        Timepiece => {
            let evolution = cards.iter().position(|c| matches!(&c.kind, Kind::Pokemon(s) if
                s.element == Element::Psychic && s.evolves_from.is_some() && !s.stage2 && s.power.is_none())).unwrap();
            required.extend(family(c, evolution));
        }
        Jacinthe => find(&|c| c.stats().element == Element::Psychic && c.stats().hp >= 100),
        Wally => find(&|c| c.stats().prizes == 3 && c.stats().power.is_none()),
        Acerola | RedCard => {
            find(&|c| c.stats().hp <= 60);
            find(&|c| c.stats().hp <= 60);
        }
        Patch => {
            find(&|c| c.stats().power.is_none());
            find(&|c| c.stats().element == Element::Psychic)
        }
        Philippe => find(&|c| c.stats().element == Element::Metal),
        Drum => find(&|c| c.stats().ancient),
        Janine => find(&|c| c.stats().element == Element::Darkness),
        Mask => {
            find(&ogre);
            find(&ogre)
        }
        Elixir => find(&|c| c.stats().element == Element::Dragon && c.stats().hp >= 100),
        Clemont => find(&|c| c.stats().element == Element::Lightning && c.stats().hp >= 100),
        Giovanni => {
            find(&rocket);
            find(&rocket)
        }
        Archer | Hassel | Stamp | Letter | Mela => {
            find(&|c| (card != Archer || rocket(c)) && c.stats().hp <= 80);
            find(&|c| c.stats().hp > 100)
        }
        Atticus => {
            find(&|c| c.stats().power == Some(Power::Poison));
            required.push(
                cards
                    .iter()
                    .position(|c| matches!(c.kind, Kind::Tool(Tool::Ancient)))
                    .unwrap(),
            );
        }
        Reboot => find(&|c| c.stats().future),
        NBoost => {
            find(&|c| c.stats().power.is_none());
            find(&|c| {
                c.name.starts_with("N的")
                    || c.name.starts_with("N's ")
                    || c.name.starts_with("N’s ")
            })
        }
        Tulip => {
            find(&|c| c.stats().power.is_none());
            find(&|c| c.stats().element == Element::Psychic)
        }
        _ => {}
    }
    if let Some(element) = match card {
        Blowtorch => Some(Element::Fire),
        Patch => Some(Element::Psychic),
        Philippe => Some(Element::Metal),
        Haul => Some(Element::Water),
        Tarragon => Some(Element::Fighting),
        _ => None,
    } {
        required.push(
            cards
                .iter()
                .position(|c| matches!(c.kind, Kind::Energy(t) if t==element))
                .unwrap(),
        )
    }
    if matches!(
        card,
        Mask | Tulip | NBoost | Reboot | Patch | Philippe | Haul | Tarragon | Cassiopeia
    ) {
        required.push(
            cards
                .iter()
                .position(|c| matches!(c.kind, Kind::Trainer(Trainer::UltraBall)))
                .unwrap(),
        );
    }
}

// Build the legal setup for the effect, including its discard payment. The
// policy resumes as soon as the focused card has been played.
fn support_action(
    c: &Catalog,
    obs: &Observation<'_>,
    target: usize,
    required: &[usize],
) -> Option<usize> {
    use Instruction::*;
    let card = program(&c.cards[target])?;
    let actions = &obs.actions;
    if obs.actor == 1 {
        if card == Anthea {
            return actions
                .iter()
                .position(|a| matches!(a, Action::Ready | Action::End));
        }
        if matches!(card, Enhanced | Giacomo | Ruffian | Teaser | Blowtorch) {
            return actions.iter().position(|a|matches!(a,Action::Attach{hand,..} if matches!(c.cards[obs.hand[*hand]].kind,Kind::Special(_))));
        }
        return None;
    }
    let focused = actions
        .iter()
        .position(|a| hand_index(a).is_some_and(|h| obs.hand[h] == target));
    if focused.is_some() {
        return focused;
    }
    if card == Cassiopeia {
        // Cassiopeia must be the last card in hand. Pay Ultra Ball with
        // other cards and decline its optional search before drawing more.
        return actions
            .iter()
            .position(|a| matches!(a, Action::StopSearch))
            .or_else(|| {
                actions.iter().position(|a| {
                    matches!(a, Action::Ultra { discard, .. }
                if discard.iter().all(|&i| obs.hand[i] != target))
                })
            });
    }
    if card == Anthea {
        // Draw and evolve naturally. Only one copy of each line can fit.
        return actions
            .iter()
            .position(|a| match a {
                Action::Place { hand } => !obs.boards[0]
                    .field
                    .iter()
                    .any(|u| u.stack[0] == obs.hand[*hand]),
                Action::Evolve { .. } => true,
                _ => false,
            })
            .or_else(|| {
                actions
                    .iter()
                    .position(|a| matches!(a, Action::Ready | Action::End))
            });
    }
    if obs.phase == Phase::Setup && required.len() > 1 {
        for &id in &required[1..] {
            if matches!(card, Tulip | Mask) && id == required[2] {
                continue;
            }
            if obs.boards[0].field.iter().any(|u| u.top() == id) {
                continue;
            }
            if let Some(i) = actions
                .iter()
                .position(|a| matches!(a,Action::Place{hand} if obs.hand[*hand]==id))
            {
                return Some(i);
            }
        }
        return actions.iter().position(|a| matches!(a, Action::Ready));
    }
    if obs.phase != Phase::Main {
        return None;
    }
    match card {
        Acerola | RedCard => actions
            .iter()
            .position(|a| matches!(a, Action::Place { .. }))
            .or_else(|| actions.iter().position(|a| matches!(a, Action::End))),
        Timepiece => actions
            .iter()
            .position(|a| matches!(a,Action::Evolve{hand,..} if obs.hand[*hand]==required[2]))
            .or_else(|| actions.iter().position(|a| matches!(a, Action::End))),
        Wally | Jacinthe | Blowtorch => actions.iter().position(|a| matches!(a, Action::End)),
        Mask | Tulip | Reboot | NBoost | Patch | Philippe | Haul | Tarragon => {
            actions.iter().position(|a| {
                matches!(a,Action::Ultra{discard,..}
                if discard.iter().all(|&i|obs.hand[i]!=target)&&discard.iter().any(|&i|match card{
                    Mask|Tulip=>obs.hand[i]==required[2],
                    Patch|Philippe|Haul|Tarragon => obs.hand[i] == required[required.len()-2],
                    _=>matches!(c.cards[obs.hand[i]].kind,Kind::Energy(_)),
                }))
            })
        }
        Atticus => actions.iter().position(|a| {
            matches!(a,Action::Equip{hand,slot:0} if obs.hand[*hand]==required[2])
                || matches!(a, Action::Power { slot: 0, .. })
        }),
        Mela if obs.hand.len() >= 6 => None,
        Archer | Stamp | Letter | Hassel | Mela | Elixir | Clemont | Ruffian | Giacomo
        | Enhanced => actions.iter().position(|a| matches!(a, Action::End)),
        _ => None,
    }
}

fn hero(c: &Card) -> bool {
    matches!(&c.kind,Kind::Pokemon(s) if s.power==Some(Power::Link(Link::HeroSpirit)))
}

fn hero_action(obs: &Observation<'_>, required: &[usize]) -> Option<usize> {
    if obs.actor != 0 {
        return None;
    }
    let actions = &obs.actions;
    match obs.phase{
        Phase::Setup=>{
            let desired=match obs.boards[0].field.len(){
                0=>required[0],1=>required[2],
                _=>return actions.iter().position(|a|matches!(a,Action::Ready)),
            };
            actions.iter().position(|a|matches!(a,Action::Place{hand} if obs.hand[*hand]==desired))
        }
        Phase::Main=>{
            actions.iter().position(|a|matches!(a,Action::Evolve{slot:0,hand} if obs.hand[*hand]==required[1])||
                matches!(a,Action::Play{hand,..} if obs.hand[*hand]==required[3]&&obs.boards[0].field[0].top()==required[1]))
        }
        Phase::Resolve=>actions.iter().position(|a|matches!(a,Action::Resolve{..})),
        _=>None,
    }
}

fn fixture(c: &Catalog, target: usize) -> (Deck, Vec<usize>) {
    let cards = &c.cards;
    let mut required = vec![target];
    if program(&cards[target]) == Some(Instruction::Anthea) {
        // Four copies of the six named Pokémon, their evolution lines and the
        // Supporter leave space for eight Energy cards in a legal deck.
        let mut deck = Deck::from([(cards[target].id.clone(), 4)]);
        for name in [
            "N's Darmanitan",
            "N's Zoroark ex",
            "N's Vanilluxe",
            "N's Klinklang",
            "N's Reshiram",
            "N's Zekrom",
        ] {
            let top = cards.iter().position(|c| c.name == name).unwrap();
            for id in family(c, top) {
                deck.insert(cards[id].id.clone(), 4);
            }
        }
        let energy = cards
            .iter()
            .find(|c| matches!(c.kind, Kind::Energy(Element::Darkness)))
            .unwrap();
        deck.insert(energy.id.clone(), 60 - deck.values().sum::<usize>());
        c.validate(&deck).unwrap();
        return (deck, required);
    }
    if cards[target].id == "me4-75" {
        required.push(cards.iter().position(|v| v.id == "me4-80").unwrap())
    }
    if cards[target].stadium_half.is_some() {
        let half = &cards[target];
        required.push(
            cards
                .iter()
                .position(|v| v.pairs_with(half) || half.pairs_with(v))
                .unwrap(),
        );
    }
    trainer_requirements(c, target, &mut required);
    let line = if hero(&cards[target]) {
        let stage=cards.iter().position(|c|matches!(&c.kind,Kind::Pokemon(s) if s.power==Some(Power::Link(Link::ZeroToHero)))).unwrap();
        required = family(c, stage);
        let bench = cards
            .iter()
            .position(|x| {
                x.basic() && x.name != cards[required[0]].name && x.stats().power.is_none()
            })
            .unwrap();
        let switch = cards
            .iter()
            .position(|x| matches!(x.kind, Kind::Trainer(Trainer::Switch)))
            .unwrap();
        required.extend([bench, switch]);
        vec![required[0], stage, target]
    } else if matches!(cards[target].kind, Kind::Pokemon(_)) {
        required = family(c, target);
        required.clone()
    } else {
        // Give searches, tools and evolution trainers something to act on.
        let last = cards
            .iter()
            .position(|x| matches!(&x.kind, Kind::Pokemon(s) if s.stage2 && s.prizes == 2))
            .unwrap();
        let family = family(c, last);
        if matches!(cards[target].kind, Kind::Trainer(Trainer::Candy)) {
            required.extend([family[0], last]);
        }
        family
    };
    // Include reachable partners in the opening rather than waiting for the
    // exact combination to happen by chance during the game.
    if let Kind::Pokemon(s) = &cards[target].kind {
        let partners: &[(&str, &str)] = match s.power {
            Some(Power::Link(Link::Trio)) => &[
                ("Moltres", "火焰鸟"),
                ("Zapdos", "闪电鸟"),
                ("Articuno", "急冻鸟"),
            ],
            Some(Power::Link(Link::Cycle)) => &[("Solrock", "太阳岩")],
            Some(Power::Link(Link::TripleWeakness)) => &[("Volbeat", "电萤虫")],
            Some(Power::Link(Link::PartnerEvolution)) => {
                &[("Shelmet", "小嘴蜗"), ("Karrablast", "盖盖虫")]
            }
            _ => &[],
        };
        for &(en, zh) in partners {
            if cards[target].name == en || cards[target].name == zh {
                continue;
            }
            if let Some(i) = cards
                .iter()
                .position(|x| x.basic() && (x.name == en || x.name == zh))
            {
                required.push(i);
            }
        }
    }
    if matches!(
        cards[target].kind,
        Kind::Special(cardlab::special::Special::Rocket)
    ) {
        // The target can only be attached to a member of this team.
        required.push(
            cards
                .iter()
                .position(|c| {
                    c.basic() && cardlab::special::Holder::new(c, false).allows(&cards[target])
                })
                .unwrap(),
        );
    }
    let mut deck = Deck::new();
    let mut names = HashSet::new();
    let mut add = |i: usize, n| {
        let x = &cards[i];
        if x.stadium_half.is_some() {
            deck.insert(x.id.clone(), 2);
        } else if names.insert(&x.name) {
            deck.insert(x.id.clone(), if x.ace() { 1 } else { n });
        }
    };
    for &i in required.iter().chain(&line) {
        add(i, 4);
    }
    let main = cards[*line.last().unwrap()].stats();
    for group in [
        cards.iter().position(|x| x.basic() && x.stats().tera),
        cards.iter().position(|x| {
            x.basic() && x.stats().element == main.element && x.stats().power.is_none()
        }),
        cards
            .iter()
            .position(|x| matches!(x.kind, Kind::Trainer(Trainer::UltraBall))),
        cards
            .iter()
            .position(|x| matches!(x.kind, Kind::Trainer(Trainer::Draw3))),
        cards
            .iter()
            .position(|x| matches!(x.kind, Kind::Tool(_)) && !x.ace()),
        cards
            .iter()
            .position(|x| matches!(x.kind, Kind::Stadium(_)) && !x.ace()),
    ]
    .into_iter()
    .flatten()
    {
        add(group, 2);
    }
    // Ability costs may differ from all printed attack costs.
    let mut colors = match main.power {
        Some(Power::MoveDamage | Power::Link(Link::DarkPower)) => vec![Element::Darkness],
        Some(Power::Link(Link::Cycle | Link::RockHeal | Link::StoneArms)) => {
            vec![Element::Fighting]
        }
        Some(Power::Link(Link::PsychicRetreat | Link::PsyDraw)) => vec![Element::Psychic],
        Some(Power::Link(Link::MetalArmor | Link::MetalMaker)) => vec![Element::Metal],
        Some(Power::Link(Link::WaterRetreat | Link::WaterFlow)) => vec![Element::Water],
        _ => Vec::new(),
    };
    for id in line.into_iter().rev() {
        let s = cards[id].stats();
        for color in s.attacks.iter().flat_map(|m| &m.cost).chain([&s.element]) {
            if !matches!(color, Element::Colorless | Element::Dragon) && !colors.contains(color) {
                colors.push(*color)
            }
        }
    }
    if colors.is_empty() {
        colors.push(Element::Lightning);
    }
    let energies: Vec<&Card> = colors
        .iter()
        .map(|e| {
            cards
                .iter()
                .find(|x| matches!(x.kind, Kind::Energy(t) if t == *e))
                .unwrap()
        })
        .collect();
    for i in 0..60 - deck.values().sum::<usize>() {
        *deck
            .entry(energies[i % energies.len()].id.clone())
            .or_default() += 1;
    }
    c.validate(&deck).unwrap();
    (deck, required)
}

fn check_view(obs: &Observation<'_>, c: &Catalog, decks: [&Deck; 2]) {
    let own = &obs.boards[obs.actor];
    assert_eq!(obs.hand.len(), own.hand_count);
    for &i in obs
        .hand
        .iter()
        .chain(obs.drawn_this_turn)
        .chain(obs.played_this_turn)
        .chain(&obs.searchable)
    {
        assert!(
            decks[obs.actor].contains_key(&c.cards[i].id),
            "foreign private card"
        );
    }
    use cardlab::game::{
        techniques::{
            commands::{Command, InspectDeck, Zone},
            Technique,
        },
        Pending,
    };
    let other = 1 - obs.actor;
    let mut foreign = 0;
    match obs.pending {
        Some(Pending::Ability(Link::PsychicVision, _)) => {
            foreign = usize::from(obs.boards[other].deck_count > 0)
        }
        Some(Pending::Process(Technique::Execute(Command::Plan(InspectDeck::EnemyShuffle)))) => {
            foreign = obs.boards[other].deck_count.min(1)
        }
        Some(Pending::Process(Technique::Execute(Command::Plan(InspectDeck::Reorder(
            true,
            n,
            _,
        ))))) => foreign = obs.boards[other].deck_count.min(n),
        Some(Pending::Ability(Link::StarGazing, _)) => {
            foreign = obs.boards[other].deck_count.min(2)
        }
        Some(Pending::Process(Technique::Execute(Command::Exchange(Zone::SeenPrize(_))))) => {
            foreign = 1
        }
        _ => {}
    }
    assert!(obs.visible_top.len() >= foreign);
    for (position, &id) in obs.visible_top.iter().enumerate() {
        let owner = if position < foreign { other } else { obs.actor };
        assert!(
            decks[owner].contains_key(&c.cards[id].id),
            "incorrect revealed owner {:?}",
            obs.pending
        )
    }
    for &i in &obs.inspected_hand {
        assert!(decks[other].contains_key(&c.cards[i].id));
    }
    if obs.turn == 0 {
        let foe = &obs.boards[1 - obs.actor];
        assert!(foe.field.is_empty() && foe.counters.is_empty() && foe.retreat_cost.is_none());
        assert!(foe.active_powers.is_empty() && foe.active_tools.is_empty());
        assert!(obs.max_hp[1 - obs.actor].is_empty());
        assert_eq!(foe.field_limit, 6);
        assert!(obs.drawn_this_turn.is_empty() && obs.played_this_turn.is_empty());
    }
    if !matches!(obs.phase, Phase::Search | Phase::Resolve) {
        assert!(obs.visible_top.is_empty() && obs.searchable.is_empty());
    }
    assert!(obs.searchable.is_sorted(), "search leaked deck order");
    if obs.phase == Phase::Search {
        assert_eq!(obs.searchable.len(), own.deck_count);
    }
}

fn plays_from_hand(obs: &Observation<'_>, action: &Action, target: usize) -> bool {
    match *action {
        Action::PairStadium { left, right } => {
            obs.hand[left] == target || obs.hand[right] == target
        }
        _ => hand_index(action).is_some_and(|h| obs.hand[h] == target),
    }
}

fn hand_index(action: &Action) -> Option<usize> {
    use Action::*;
    match *action {
        Play { hand, .. }
        | Equip { hand, .. }
        | Stadium { hand }
        | Attach { hand, .. }
        | Evolve { hand, .. }
        | Place { hand }
        | Ultra { hand, .. } => Some(hand),
        _ => None,
    }
}

fn prefer(
    obs: &Observation<'_>,
    target: usize,
    required: &[usize],
    prepare: bool,
    hold: bool,
) -> Option<usize> {
    use Action::*;
    if obs.actor == 0 {
        if hold && obs.phase == Phase::Setup {
            return obs
                .actions
                .iter()
                .position(|a| matches!(a, Ready))
                .or_else(|| {
                    obs.actions
                        .iter()
                        .position(|a| matches!(a, Place { hand } if obs.hand[*hand] != target))
                });
        }
        let focused = obs
            .actions
            .iter()
            .position(|a| plays_from_hand(obs, a, target));
        let line = obs.actions.iter().position(|a| {
            matches!(a,
            Place { hand } | Evolve { hand, .. } | Stadium {hand} if required.contains(&obs.hand[*hand]))
        });
        let power = obs.actions.iter().position(|a| {
            matches!(a,
            Power { slot, .. } if obs.boards[0].field[*slot].top() == target)
        });
        if let Some(i) = focused.or(line).or(power) {
            return Some(i);
        }
    }
    if prepare && obs.turn <= 5 && obs.phase == Phase::Main {
        return obs
            .actions
            .iter()
            .position(|a| matches!(a, Attach { slot: 0, .. }))
            .or_else(|| obs.actions.iter().position(|a| *a == End));
    }
    None
}

fn checker<'a>(
    c: &'a Catalog,
    decks: [&'a Deck; 2],
) -> impl for<'g> Fn(&'g Game<'a>) -> Observation<'g> + 'a {
    let expected = decks.map(|d| c.inventory(d).unwrap());
    move |g| {
        g.audit_inventory(expected.each_ref()).unwrap();
        let obs = g.observe();
        check_view(&obs, c, decks);
        assert_eq!(obs.actions, g.legal());
        assert_eq!(obs.phase == Phase::Search, obs.search.is_some());
        assert_eq!(obs.phase == Phase::Resolve, obs.pending.is_some());
        if obs.outcome.is_some() {
            assert!(obs.terminated && !obs.truncated && obs.actions.is_empty());
            assert_eq!(obs.reward.iter().sum::<i8>(), 0);
        }
        obs
    }
}

fn exercise(c: &Catalog, target: usize, opponent: &Deck) {
    let (deck, required) = fixture(c, target);
    let x = &c.cards[target];
    let focus = program(x);
    let second = matches!(focus, Some(Instruction::Bell | Instruction::Teaser));
    let mut foe = opponent.clone();
    if focus == Some(Instruction::Jett) {
        let mega = c
            .cards
            .iter()
            .find(|x| x.basic() && x.stats().prizes == 3 && x.stats().power.is_none())
            .unwrap();
        let energy = c
            .cards
            .iter()
            .find(|x| matches!(x.kind, Kind::Energy(Element::Fire)))
            .unwrap();
        foe = Deck::from([(mega.id.clone(), 4), (energy.id.clone(), 56)]);
    }
    if matches!(
        focus,
        Some(
            Instruction::Enhanced
                | Instruction::Giacomo
                | Instruction::Ruffian
                | Instruction::Blowtorch
        )
    ) {
        let special = c
            .cards
            .iter()
            .find(|c| matches!(c.kind, Kind::Special(cardlab::special::Special::Mist)))
            .unwrap();
        *foe.values_mut().max().unwrap() -= 4;
        foe.insert(special.id.clone(), 4);
    }
    let decks = [&deck, &foe];
    let checked = checker(c, decks);
    // Give a Stage 2 time to evolve legally. For conditional Trainers the
    // target can be unavailable until a later turn, e.g. after a knockout.
    let prepare = matches!(x.kind, Kind::Pokemon(_) | Kind::Trainer(Trainer::Candy));
    let hold = x.basic()
        && matches!(
            x.stats().power,
            Some(Power::Hawk | Power::Intercept | Power::Link(Link::Dig))
        );
    let mut attempts = 0;
    let deal = Game::prepare(c, decks, 1024).unwrap();
    for seed in 0..4096 {
        let mut g = deal(seed);
        let view = checked(&g);
        let first = view.actor == usize::from(second);
        let choice = view
            .actions
            .iter()
            .position(|a| *a == Action::First { go_first: first })
            .unwrap();
        g.step(choice).unwrap();
        while second && g.actor() == 1 && g.observe().phase == Phase::Setup {
            let obs = checked(&g);
            let i = obs
                .actions
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            g.step(i).unwrap()
        }
        let opening = g.observe();
        if opening.actor != 0
            || !required.iter().all(|i| opening.hand.contains(i))
            || (hold
                && !opening
                    .hand
                    .iter()
                    .any(|&i| i != target && c.cards[i].basic()))
        {
            continue;
        }
        eprintln!("{} {} seed {seed}", x.id, x.name);
        let mut rng = ChaCha8Rng::seed_from_u64(seed + 1000);
        let mut played = false;
        let mut activated = false;
        loop {
            let obs = checked(&g);
            if obs.outcome.is_some() {
                break;
            }
            // Hero’s Spirit is never played from the hand. Check the result
            // after the optional search has actually replaced the old Stage 1.
            if hero(x) && obs.boards[0].field.iter().any(|u| u.top() == target) {
                played = true
            }
            let action = if played {
                None
            } else if hero(x) {
                hero_action(&obs, &required)
            } else {
                support_action(c, &obs, target, &required)
            }
            // After exercising the focus power once, let the policy choose
            // whether to repeat it. Forcing it forever can cycle a transfer.
            .or_else(|| {
                if activated {
                    None
                } else {
                    prefer(&obs, target, &required, !played && prepare, hold)
                }
            })
            .unwrap_or_else(|| Policy::Greedy.choose(c, &obs, &mut rng));
            activated |= obs.actor == 0
                && matches!(obs.actions[action],Action::Power{slot,..} if obs.boards[0].field[slot].top()==target);
            played |=
                !hero(x) && obs.actor == 0 && plays_from_hand(&obs, &obs.actions[action], target);
            g.step(action).unwrap();
        }
        if played {
            return;
        }
        attempts += 1;
        if attempts >= 10 {
            break;
        }
    }
    panic!("{} {} never played after {attempts} openings", x.id, x.name);
}

fn additions(region: &str) -> (Catalog, Vec<usize>) {
    let old: Value =
        serde_json::from_str(include_str!("../data/baselines/pool-baseline.json")).unwrap();
    let c = Catalog::standard(region, Default::default()).unwrap();
    let baseline: HashSet<_> = old["regions"][region]["ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap())
        .collect();
    for id in &baseline {
        assert!(c.lookup(id).is_some(), "{region} lost {id}");
    }
    let ids: Vec<_> = c
        .cards
        .iter()
        .enumerate()
        .filter_map(|(i, x)| (!baseline.contains(x.id.as_str())).then_some(i))
        .collect();
    assert!(!ids.is_empty(), "no new IDs tested for {region}");
    (c, ids)
}

#[test]
fn each_new_id_enters_play_in_an_audited_game() {
    let mut failures = vec![];
    for region in ["zh-CN", "en"] {
        let (c, ids) = additions(region);
        let mut enemy = Deck::new();
        for x in c.cards.iter().filter(|x| {
            x.basic()
                && x.stats().power.is_none()
                && x.stats()
                    .attacks
                    .iter()
                    .any(|m| m.damage > 0 && m.cost == [Element::Colorless])
        }) {
            if enemy.keys().all(|id| c.lookup(id).unwrap().name != x.name) {
                enemy.insert(x.id.clone(), 4);
            }
            if enemy.len() == 4 {
                break;
            }
        }
        let energy = c
            .cards
            .iter()
            .find(|x| matches!(x.kind, Kind::Energy(Element::Fire)))
            .unwrap();
        enemy.insert(energy.id.clone(), 60 - enemy.values().sum::<usize>());
        c.validate(&enemy).unwrap();
        for &i in &ids {
            if std::panic::catch_unwind(|| exercise(&c, i, &enemy)).is_err() {
                failures.push((c.cards[i].id.clone(), c.cards[i].name.clone()));
            }
        }
        eprintln!("{region} tested {} new IDs", ids.len());
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
#[ignore = "exercise all three paired Stadiums in repeated English matches"]
fn paired_stadium_matches() {
    let c = Catalog::standard("en", Default::default()).unwrap();
    let deck: Deck = [
        ("me6-94", 2),
        ("me6-95", 2),
        ("me6-96", 2),
        ("me6-97", 2),
        ("me6-98", 2),
        ("me6-99", 2),
        ("sv7-131", 4),
        ("sv7-128", 4),
        ("sv5-128", 4),
        ("me6-53", 4),
        ("me6-26", 4),
        ("me6-89", 4),
        ("me6-102", 4),
        ("sv6pt5-57", 4),
        ("sve-3", 8),
        ("sve-6", 8),
    ]
    .into_iter()
    .map(|(id, n)| (id.to_owned(), n))
    .collect();
    let decks = [&deck, &deck];
    let checked = checker(&c, decks);
    let mut played = std::collections::BTreeMap::new();
    let mut replaced = 0;
    let mut steps = 0;
    let deal = Game::prepare(&c, decks, 1024).unwrap();
    for seed in 0..128 {
        let mut game = deal(seed);
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        loop {
            let obs = checked(&game);
            assert!(!obs.truncated, "step limit at seed {seed}");
            if obs.outcome.is_some() {
                break;
            }
            let policy = if obs.actor == 0 {
                Policy::Greedy
            } else {
                Policy::Random
            };
            let choice = obs
                .actions
                .iter()
                .position(|a| matches!(a, Action::PairStadium { .. }))
                .unwrap_or_else(|| policy.choose(&c, &obs, &mut rng));
            if let Action::PairStadium { left, right } = obs.actions[choice] {
                let card = &c.cards[obs.hand[left]];
                assert!(card.pairs_with(&c.cards[obs.hand[right]]));
                *played.entry(&card.id).or_insert(0) += 1;
            }
            if obs.stadium_partner.is_some()
                && matches!(
                    obs.actions[choice],
                    Action::PairStadium { .. } | Action::Stadium { .. }
                )
            {
                replaced += 1;
            }
            game.step(choice).unwrap();
            steps += 1;
        }
    }
    eprintln!("128 English games, {steps} steps, {played:?}, {replaced} pairs replaced");
    assert_eq!(played.len(), 3);
    assert!(replaced > 0);
}

#[test]
#[ignore = "cross-play the synthetic card fixtures without conditioning the opening"]
fn cross_play_new_cards() {
    let trained: Policy = "trained".parse().unwrap();
    for region in ["zh-CN", "en"] {
        let (c, ids) = additions(region);
        let fixtures: Vec<_> = ids.iter().map(|&id| fixture(&c, id).0).collect();
        for (offset, policies) in [
            (1, [trained, Policy::Random]),
            (17, [Policy::Greedy, trained]),
        ] {
            for (i, deck) in fixtures.iter().enumerate() {
                let j = (i + offset) % fixtures.len();
                let decks = [deck, &fixtures[j]];
                let checked = checker(&c, decks);
                let seed = (offset * 10000 + i) as u64;
                eprintln!(
                    "{} vs {} seed {seed}",
                    c.cards[ids[i]].id, c.cards[ids[j]].id
                );
                let mut game = Game::new(&c, decks, seed, 1024).unwrap();
                let mut rng = ChaCha8Rng::seed_from_u64(seed);
                loop {
                    let obs = checked(&game);
                    if obs.outcome.is_some() {
                        break;
                    }
                    let choice = policies[obs.actor].choose(&c, &obs, &mut rng);
                    game.step(choice).unwrap();
                }
            }
        }
    }
}
