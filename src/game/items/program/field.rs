//! Field targets are recomputed after every swap, attachment and discard.
use super::*;

fn ogerpon(c: &Card) -> bool {
    ex(c) && (c.name.contains("厄诡椪") || c.name.contains("Ogerpon"))
}

impl Game<'_> {
    pub(super) fn laser_possible(&self) -> bool {
        let a = 1 - self.actor;
        let u = &self.seats[a].field[0];
        let link = self.link(a, 0);
        if self.trainer_protected(a, 0, false)
            || link == Some(Link::PurifyingSalt)
            || self.venue_for(a) == Some(Stadium::Festival) && !u.energy.is_empty()
            || self.matching_energy(a, 0, Element::Water, Special::Bubbly) > 0
            || self.has_tool(a, 0, Tool::Ancient) && self.catalog.cards[u.top()].stats().ancient
        {
            return false;
        }
        let therapy = u
            .energy
            .iter()
            .any(|&id| matches!(self.catalog.cards[id].kind, Kind::Special(Special::Therapy)));
        !u.status.burned && link != Some(Link::FireGuard)
            || u.status.special != Some(Condition::Confused)
                && link != Some(Link::NoConfusion)
                && !therapy
    }
    pub(super) fn field_options(
        &self,
        card: Instruction,
        state: usize,
        other: usize,
        out: &mut Vec<Action>,
    ) -> bool {
        let a = self.actor;
        let [p, q] = [&self.seats[a], &self.seats[1 - a]];
        let cards = &self.catalog.cards;
        let mut add = |slot, index| out.push(resolve(slot, index));
        match card {
            Lisia | Giovanni | Kieran | Ryme | Shauntal | Surfer | Scramble
                if card != Scramble || state == 0 =>
            {
                let target = match card {
                    Ryme | Kieran | Surfer | Scramble => p,
                    Lisia => q,
                    _ => {
                        if state == 0 {
                            p
                        } else {
                            q
                        }
                    }
                };
                if card == Kieran {
                    add(0, 0)
                }
                for (j, u) in target.field.iter().enumerate().skip(1) {
                    let enemy = match card {
                        Ryme => Some(a),
                        Lisia => Some(1 - a),
                        Giovanni | Shauntal if state != 0 => Some(1 - a),
                        _ => None,
                    };
                    if enemy.is_some_and(|owner| {
                        self.trainer_protected(owner, j, true)
                            || self.trainer_protected(owner, 0, true)
                    }) {
                        continue;
                    }
                    let c = &cards[u.top()];
                    if match card {
                        Lisia => c.basic(),
                        Giovanni if state == 0 => rocket(&cards[p.field[0].top()]) && rocket(c),
                        _ => true,
                    } {
                        add(j, 0)
                    }
                }
            }
            Saguaro | Potion | Vital | Cook | Elixir | Milk | Bianca | Sandwich | Clemont => {
                for (j, u) in p.field.iter().enumerate() {
                    if u.damage == 0 || !self.can_heal(a, j) {
                        continue;
                    }
                    let element = cards[u.top()].stats().element;
                    if match card {
                        Saguaro => state != j + 1,
                        Cook | Sandwich => j == 0,
                        Elixir => j == 0 && element == Element::Dragon,
                        Bianca => self.hp(a, j).saturating_sub(u.damage) <= 30,
                        Clemont => element == Element::Lightning,
                        _ => true,
                    } {
                        if card == Potion && !u.energy.is_empty() {
                            for (i, _) in unique(&u.energy) {
                                add(j, i)
                            }
                        } else {
                            add(j, 0)
                        }
                    }
                }
            }
            Enhanced | Grunt | Boss | Ruffian | Giacomo | Teaser => {
                for (j, u) in q.field.iter().enumerate().skip(state) {
                    if j > 0 && matches!(card, Grunt | Boss) {
                        break;
                    }
                    if self.trainer_protected(1 - a, j, card.is_supporter())
                        || card == Teaser && self.return_locked(1 - a)
                    {
                        continue;
                    }
                    if card == Ruffian {
                        let mut specials: Vec<_> = unique(&u.energy)
                            .filter(|&(_, id)| matches!(cards[id].kind, Kind::Special(_)))
                            .map(|(i, _)| i)
                            .collect();
                        if specials.is_empty() && u.tool.is_some() {
                            specials.push(u.energy.len())
                        }
                        // The final energy position encodes a tool-only discard.
                        for tool in 0..u.tools().count().max(1) {
                            for &i in &specials {
                                add(j, tool * (u.energy.len() + 1) + i)
                            }
                        }
                        continue;
                    }
                    let mut found = false;
                    for (i, id) in unique(&u.energy) {
                        if matches!(card, Grunt | Boss | Teaser)
                            || matches!(cards[id].kind, Kind::Special(_))
                        {
                            found = true;
                            add(j, i);
                        }
                    }
                    if card == Giacomo && found {
                        break;
                    }
                }
            }
            Mask => {
                for (j, u) in p.field.iter().enumerate() {
                    if ogerpon(&cards[u.top()]) {
                        for (i, id) in unique(&p.discard) {
                            if ogerpon(&cards[id]) {
                                add(j, i)
                            }
                        }
                    }
                }
            }
            PlanEnergy | Poppy | Scramble => {
                for (src, u) in p.field.iter().enumerate() {
                    if match card {
                        PlanEnergy => src == 0,
                        Scramble => src != state,
                        _ => state != 0 && src + 1 != state,
                    } {
                        continue;
                    }
                    for (i, id) in unique(&u.energy) {
                        if card == Poppy {
                            for (dst, target) in p.field.iter().enumerate() {
                                if dst != src
                                    && (other == 0 || dst + 1 == other)
                                    && self.holder(a, target).allows(&cards[id])
                                {
                                    // The action slot encodes both ends of the same transfer.
                                    add(src * p.field.len() + dst, i)
                                }
                            }
                        } else if self.holder(a, &p.field[0]).allows(&cards[id]) {
                            add(src, i)
                        }
                    }
                }
            }
            Cyclone | Penny | Janine => {
                for (j, u) in p.field.iter().enumerate() {
                    let c = &cards[u.top()];
                    if match card {
                        Penny => c.basic(),
                        Janine => c.stats().element == Element::Darkness && state & (1 << j) == 0,
                        _ => true,
                    } {
                        add(j, 0)
                    }
                }
            }
            Bomb => {
                for j in 0..q.field.len() {
                    if !self.trainer_protected(1 - a, j, false) {
                        add(j, 0)
                    }
                }
            }
            _ => return self.expanded_options(card, state, out),
        }
        matches!(card, Saguaro | Janine | Poppy | PlanEnergy | Scramble) && state != 0
    }
    pub(super) fn resolve_field(
        &mut self,
        card: Instruction,
        state: usize,
        _other: usize,
        choice: Option<(usize, usize)>,
    ) {
        if card == Janine {
            let mask = if let Some((j, _)) = choice {
                if state == 0 {
                    return self.trainer_step(Stage::Field(card, 1 << j, 0));
                }
                state | 1 << j
            } else {
                state
            };
            return self.trainer_step(Stage::Find(card, mask.count_ones() as usize, mask));
        }
        if card == Surge {
            self.actor = self.current();
            if choice.is_none() {
                self.seats[self.actor].draw(4);
            } else {
                self.resume = Resume::Main;
                if self.offer_lucky([1, 1]) {
                    return;
                }
            }
            return self.trainer_done();
        }
        let Some((j, i)) = choice else {
            return self.trainer_done();
        };
        let cards = &self.catalog.cards;
        let turn = self.turn;
        let (p, q, _, _) = self.two();
        match card {
            Kieran if j == 0 => p.trainer.kieran = true,
            Ryme | Kieran | Surfer | Scramble if card != Scramble || state == 0 => {
                p.switch(j);
                if card == Surfer {
                    draw_to(p, 5)
                }
                if card == Scramble {
                    return self.trainer_step(Stage::Field(card, j, 0));
                }
            }
            Shauntal | Giovanni => {
                if state == 0 {
                    p.switch(j);
                    if card == Giovanni && q.field.len() > 1 {
                        return self.trainer_step(Stage::Field(card, 1, 0));
                    }
                } else {
                    q.switch(j)
                }
            }
            Lisia => {
                q.switch(j);
                q.field[0].status.apply(Condition::Confused)
            }
            Saguaro | Potion | Vital | Cook | Elixir | Milk | Bianca | Sandwich => {
                let u = &mut p.field[j];
                let amount = match card {
                    Saguaro => 50,
                    Vital => 150,
                    Cook => 70,
                    Bianca => u.damage,
                    Sandwich => {
                        if ally(&cards[u.top()], "派帕的", "Arven") {
                            100
                        } else {
                            30
                        }
                    }
                    _ => 60,
                };
                u.heal(amount, turn);
                if card == Potion && !u.energy.is_empty() {
                    p.discard.push(u.energy.remove(i))
                }
                if card == Saguaro && state == 0 {
                    return self.trainer_step(Stage::Field(card, j + 1, 0));
                }
            }
            Enhanced | Grunt | Boss | Ruffian | Giacomo | Teaser => {
                let u = &mut q.field[j];
                let i = if card == Ruffian && u.tool.is_some() {
                    let stride = u.energy.len() + 1;
                    q.discard.push(u.remove_tool(i / stride));
                    i % stride
                } else {
                    i
                };
                if i < u.energy.len() {
                    let id = u.energy.remove(i);
                    match card {
                        Grunt => q.deck.push(id),
                        Boss | Teaser => q.hand.push(id),
                        _ => q.discard.push(id),
                    }
                }
                if card == Boss {
                    return self.trainer_step(Stage::Hand(card, 0));
                }
                if card == Giacomo && j + 1 < q.field.len() {
                    return self.trainer_step(Stage::Field(card, j + 1, 0));
                }
            }
            Mask => {
                let mut id = p.discard.remove(i);
                std::mem::swap(p.field[j].stack.last_mut().unwrap(), &mut id);
                p.discard.push(id)
            }
            PlanEnergy | Scramble | Poppy => {
                let (src, dst) = if card == Poppy {
                    (j / p.field.len(), j % p.field.len())
                } else {
                    (j, 0)
                };
                let id = p.field[src].energy.remove(i);
                p.field[dst].energy.push(id);
                if card == Scramble && !p.field[src].energy.is_empty() {
                    return self.trainer_step(Stage::Field(card, state, 0));
                }
                if state == 0 {
                    return self.trainer_step(Stage::Field(card, src + 1, dst + 1));
                }
            }
            Cyclone | Penny => {
                let mut u = p.field.remove(j);
                p.hand.append(&mut u.stack);
                p.hand.append(&mut u.energy);
                p.hand.extend(u.take_tools());
                if j == 0 {
                    p.promote = true
                }
            }
            Bomb => q.field[j].damage += 20,
            _ => return self.expanded_field(card, state, j, i),
        }
        self.trainer_done()
    }
}
