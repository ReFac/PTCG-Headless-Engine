use super::*;
const CONDITIONS: [Condition; 5] = [
    Condition::Poisoned,
    Condition::Burned,
    Condition::Confused,
    Condition::Paralyzed,
    Condition::Asleep,
];
const TYPES: [Element; 9] = [
    Element::Grass,
    Element::Fire,
    Element::Water,
    Element::Lightning,
    Element::Psychic,
    Element::Fighting,
    Element::Darkness,
    Element::Metal,
    Element::Dragon,
];
impl Game<'_> {
    pub(super) fn check_trigger(&mut self, t: Trigger) -> bool {
        let a = self.current();
        let b = 1 - a;
        let cards = &self.catalog.cards;
        let v = &self.seats[b].field[0];
        let c = &cards[v.top()];
        match t {
            Trigger::Always => true,
            Trigger::Heads => self.heads(1) == 1,
            Trigger::Tails => self.heads(1) == 0,
            Trigger::DoubleHeads => self.heads(2) == 2,
            Trigger::DoubleTails => self.heads(2) == 0,
            Trigger::Asleep => v.status.special == Some(Condition::Asleep),
            Trigger::Four => v.damage >= 40,
            Trigger::TripleHeads => self.heads(3) == 3,
            Trigger::Conditioned => {
                v.status.special.is_some() || v.status.poisoned || v.status.burned
            }
            Trigger::SixCounters => v.damage == 60,
            Trigger::Basic => c.basic(),
            Trigger::Special => v
                .energy
                .iter()
                .any(|&id| Filter::Special.accepts(&cards[id])),
            Trigger::Dragon => c.stats().element == Element::Dragon,
            Trigger::Second => self.turn == 2,
            Trigger::Last => self.seats[a].prizes.len() == 1,
            Trigger::EmptyDeck => self.seats[a].deck.len() <= 3,
            Trigger::Stadium => self.stadium.is_some(),
            Trigger::Flamigo => self.seats[a]
                .field
                .iter()
                .skip(1)
                .any(|u| matches!(cards[u.top()].name.as_str(), "缠红鹤" | "Flamigo")),
            Trigger::Knockout => self.hit.is_some() && v.damage >= self.hp(b, 0),
            Trigger::Stage2 => c.stats().stage2,
            Trigger::Ex => c.name.ends_with("ex"),
        }
    }
    fn status_command(&mut self, state: State, index: usize, copy: bool) {
        use Condition::*;
        use State::*;
        let a = self.current();
        let b = 1 - a;
        let blocked = self.stopped(b, 0);
        let turn = self.turn;
        match state {
            Spent => {
                let cards = &self.catalog.cards;
                let own = &cards[self.seats[a].field[0].top()].stats().attacks;
                let attack = if copy {
                    let name = &cards[self.source_for(true)].stats().attacks[index].name;
                    own.iter().position(|m| &m.name == name)
                } else {
                    Some(index)
                };
                self.seats[a].field[0].status.spent_attack = attack
            }
            PoisonCooldown => {
                self.technique(Cooldown, 0, index, copy);
                if !blocked {
                    self.seats[b].field[0].status.apply(Poisoned)
                }
            }
            Both(c) => {
                self.seats[a].field[0].status.apply(c);
                if !blocked {
                    self.seats[b].field[0].status.apply(c)
                }
            }
            SleepDraw => {
                self.seats[a].field[0].status.apply(Asleep);
                self.technique(DrawTo(6), 0, 0, false)
            }
            BurnSelf => self.seats[a].field[0].status.apply(Burned),
            BlockSelf => self.seats[a].field[0].status.no_attack_until = turn + 2,
            Immunity => self.seats[a].field[0].status.effect_shield_until = turn + 1,
            Shield => self.seats[a].field[0].status.shield_until = turn + 1,
            AncientWall => self.seats[a].field[0].status.ancient_wall_until = turn + 1,
            EvoWall => self.seats[a].field[0].status.evolved_wall_until = turn + 1,
            NoWeakness => self.seats[a].field[0].status.no_weakness_until = turn + 1,
            FlashingBarrier => self.seats[a].field[0].status.evolution_shield_until = turn + 1,
            LavaWall => self.seats[a].field[0].status.burned_shield_until = turn + 1,
            Exposed => self.seats[a].field[0].status.vulnerable = Some((100, turn + 1)),
            Riposte => self.seats[a].field[0].status.mirror_until = turn + 1,
            Reflect(n) => self.seats[a].field[0].status.counter_stance = Some((n, turn + 1)),
            Harden(n) => self.seats[a].field[0].status.harden = Some((n, turn + 1)),
            ItemLock | ConfuseLock => {
                self.seats[b].item_lock = turn + 1;
                if state == ConfuseLock && !blocked {
                    self.seats[b].field[0].status.apply(Confused)
                }
            }
            _ if blocked => {}
            Disable => self.technique(Technique::Disable, 0, 0, false),
            Weakness => self.choose_command(ChooseWeakness),
            _ => {
                let s = &mut self.seats[b].field[0].status;
                match state {
                    Surcharge(n, m) => s.surcharge = Some((n, m, turn + 1)),
                    Toxic(n) => {
                        s.apply(Poisoned);
                        s.poison_extra = (n - 1) * 10
                    }
                    SevereConfusion(n) => {
                        s.apply(Confused);
                        s.confusion_extra = (n - 3) * 10
                    }
                    Paralyze => s.apply(Paralyzed),
                    DeepSleep => {
                        s.apply(Asleep);
                        s.deep_sleep = true
                    }
                    Venom(c) => {
                        s.apply(Poisoned);
                        s.apply(c)
                    }
                    VenomConfuse => s.apply(Confused),
                    Triple => {
                        s.apply(Poisoned);
                        s.apply(Burned);
                        s.apply(Confused)
                    }
                    ConfuseTrap | Trap => {
                        s.no_retreat_until = turn + 1;
                        if state == ConfuseTrap {
                            s.apply(Confused)
                        }
                    }
                    Block => s.no_attack_until = turn + 1,
                    PouncingTrap => {
                        s.no_retreat_until = turn + 1;
                        s.vulnerable = Some((100, turn + 2));
                    }
                    Electrified => s.electrified_until = turn + 1,
                    CursedRoots => s.no_attach_until = turn + 1,
                    Stun => s.double_hesitation_until = turn + 1,
                    Delay(n) => s.delayed = Some((n, turn + 1)),
                    StealWeakness(e) => s.weakness_override = Some((e, turn + 2)),
                    _ => unreachable!(),
                }
            }
        }
    }
    pub(super) fn reshuffle(&mut self, a: usize, n: usize) {
        let p = &mut self.seats[a];
        p.deck.append(&mut p.hand);
        p.deck.shuffle(&mut self.rng);
        p.draw(n)
    }
    pub(super) fn random_loss(&mut self, n: usize, back: bool) {
        let b = 1 - self.current();
        let q = &mut self.seats[b];
        for _ in 0..n.min(q.hand.len()) {
            let id = q.hand.remove(self.rng.gen_range(0..q.hand.len()));
            if back {
                q.revealed_returns.push(id);
                q.deck.push(id)
            } else {
                q.discard.push(id)
            }
        }
        if back {
            q.deck.shuffle(&mut self.rng)
        }
    }
    pub(super) fn timing_start(&mut self, cmd: Command, index: usize, copy: bool) {
        let a = self.current();
        let b = 1 - a;
        match cmd {
            AncientMill => {
                let extra = self.seats[a].played.iter().any(|&id| {
                    let c = &self.catalog.cards[id];
                    matches!(c.kind,Kind::Trainer(t) if t.supporter())
                        && self
                            .catalog
                            .source(&c.id)
                            .and_then(|v| v["subtypes"].as_array())
                            .is_some_and(|tags| tags.iter().any(|s| s == "古代" || s == "Ancient"))
                });
                self.mill_top(b, if extra { 4 } else { 1 })
            }
            MouseMill => {
                let count = self.seats[a]
                    .field
                    .iter()
                    .filter(|u| {
                        matches!(
                            self.catalog.cards[u.top()].name.as_str(),
                            "一家鼠" | "Maushold"
                        )
                    })
                    .count();
                let heads = self.heads(count);
                self.mill_top(b, heads * 2)
            }
            Salandit => {
                let u = &self.seats[a].field[0];
                let evolved = u.stack.len() > 1
                    && u.entered == self.turn
                    && matches!(
                        self.catalog.cards[u.stack[u.stack.len() - 2]].name.as_str(),
                        "夜盗火蜥" | "Salandit"
                    );
                self.actor = b;
                self.choose_command(HandLoss(if evolved { 3 } else { 1 }, false))
            }
            Wings => {
                let n=self.seats[a].discard.iter().filter(|&&id| matches!(&self.catalog.cards[id].kind,Kind::Pokemon(s) if s.attacks.iter().any(|m|matches!(m.name.as_str(),"团结之翼"|"United Wings")))).count();
                self.choose_command(Strike(Area::Bench, Hit::Damage(n as u16 * 10), 1, 0));
            }
            Abilities => {
                for owner in [a, b] {
                    for i in 0..self.seats[owner].field.len() {
                        if self.power(owner, i).is_some()
                            && (owner == a
                                || (!self.counter_protected(owner, i) && !self.stopped(owner, i)))
                        {
                            self.seats[owner].field[i].damage += 60
                        }
                    }
                }
            }
            InflictState(t, s) => {
                if self.check_trigger(t) {
                    self.status_command(s, index, copy)
                }
            }
            ChooseCondition => {
                if self.heads(1) > 0 && !self.stopped(b, 0) {
                    self.choose_command(cmd)
                }
            }
            ConfusionRoll => {
                let s = if self.heads(1) > 0 {
                    State::Venom(Condition::Paralyzed)
                } else {
                    State::VenomConfuse
                };
                self.status_command(s, index, copy)
            }
            CoinPivot => {
                if self.heads(1) > 0 {
                    self.technique(Pivot(false), 0, 0, false)
                }
            }
            CoinPull => {
                if self.heads(1) > 0 && !self.stopped(b, 0) {
                    self.technique(Pull(0), 0, 0, false)
                }
            }
            PushHit | PullSleep(true) => {
                if !self.stopped(b, 0) && self.seats[b].field.len() > 1 {
                    self.actor = b;
                    self.choose_command(cmd)
                }
            }
            PullSleep(false) => {
                if !self.stopped(b, 0) && self.seats[b].field.len() > 1 {
                    self.choose_command(cmd)
                }
            }
            HandLoss(..) => {
                self.actor = b;
                self.choose_command(cmd)
            }
            Shuffle(owner, n) => {
                let n = match n {
                    0 => self.seats[b].hand.len(),
                    1 => self.seats[a].field.len() + self.seats[b].field.len() - 2,
                    _ => n,
                };
                self.reshuffle(a ^ owner, n)
            }
            MillDeck(own, n) => self.technique(Technique::Mill(own, n), 0, 0, false),
            MillHeads(n, d) => {
                let k = self.heads(n);
                self.technique(Technique::Mill(false, k * d), 0, 0, false)
            }
            DrawBottom => {
                let p = &mut self.seats[a];
                let n = 3.min(p.deck.len());
                p.drawn.extend_from_slice(&p.deck[..n]);
                p.draw_count += n as u32;
                p.hand.extend(p.deck.drain(..n))
            }
            DrawUntilMatch => self.technique(DrawTo(self.seats[b].hand.len()), 0, 0, false),
            ChainDraw => {
                let n = self.chain_heads();
                self.seats[a].draw(n)
            }
            BlindLoss(n, back) => self.random_loss(n, back),
            BlindMill => {
                self.random_loss(1, false);
                self.technique(Technique::Mill(false, 1), 0, 0, false)
            }
            BlindRoll(n) => {
                let k = if n == 0 {
                    self.chain_heads()
                } else {
                    self.heads(n)
                };
                self.random_loss(k, false);
            }
            _ => self.choose_command(cmd),
        }
    }
    pub(super) fn timing_choices(&self, cmd: Command, add: &mut impl FnMut(usize, usize)) -> bool {
        let a = self.current();
        let b = 1 - a;
        let cards = &self.catalog.cards;
        match cmd {
            ChooseCondition => {
                for i in 0..5 {
                    add(0, i)
                }
            }
            ChooseWeakness => {
                for i in 0..9 {
                    add(0, i)
                }
            }
            PullSleep(_) | PushHit => {
                for slot in 1..self.seats[b].field.len() {
                    add(slot, 0)
                }
            }
            DoubleSwitch | LightningSwitch => {
                for (slot, u) in self.seats[a].field.iter().enumerate().skip(1) {
                    if cmd != LightningSwitch
                        || cards[u.top()].stats().element == Element::Lightning
                    {
                        add(slot, 0)
                    }
                }
            }
            MayPush | MayDraw => {
                add(0, 0);
                return true;
            }
            PickShuffle => {
                add(a, 0);
                add(b, 0)
            }
            HandLoss(..) | PayHand(_) | Cycle | Trade => {
                for i in 0..self.seats[self.actor].hand.len() {
                    add(0, i)
                }
                return cmd == Cycle;
            }
            PeekLoss(kind) => {
                for id in self.seats[b]
                    .hand
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>()
                {
                    if kind == 0
                        || kind == 1
                        || matches!(cards[id].kind,Kind::Trainer(t) if t.supporter()==(kind==2))
                    {
                        add(0, id)
                    }
                }
            }
            StripTools(_) => {
                for (slot, u) in self.seats[b].field.iter().enumerate() {
                    for i in 0..u.tools().count() {
                        add(slot, i)
                    }
                }
                return true;
            }
            _ => unreachable!("no pending choice for {cmd:?}"),
        }
        false
    }
    pub(super) fn timing_finish(&mut self, cmd: Command, choice: Option<(usize, usize)>) {
        let a = self.current();
        let b = 1 - a;
        if let Some((slot, index)) = choice {
            match cmd {
                ChooseCondition => self.seats[b].field[0].status.apply(CONDITIONS[index]),
                ChooseWeakness => {
                    self.seats[b].field[0].status.weakness_override = Some((TYPES[index], u32::MAX))
                }
                PullSleep(_) | PushHit => {
                    self.seats[b].switch(slot);
                    self.cleanse();
                    self.actor = a;
                    if cmd == PushHit {
                        self.strike_damage(0, 160, false)
                    } else if !self.stopped(b, 0) {
                        self.seats[b].field[0].status.apply(Condition::Asleep)
                    }
                }
                DoubleSwitch | LightningSwitch => self.post_switch = Some((a, slot)),
                MayPush => self.technique(ForceSwitch, 0, 0, false),
                MayDraw => self.seats[a].draw(5),
                PickShuffle => self.reshuffle(slot, 4),
                HandLoss(n, back) => {
                    let q = &mut self.seats[b];
                    let id = q.hand.remove(index);
                    if back {
                        // Banette's Cursed Words lets the defender choose in private.
                        // Unlike Astonish, neither party reveals the chosen cards.
                        q.deck.push(id)
                    } else {
                        q.discard.push(id)
                    }
                    if n > 1 && !q.hand.is_empty() {
                        return self.choose_command(HandLoss(n - 1, back));
                    }
                    if back {
                        q.deck.shuffle(&mut self.rng)
                    }
                }
                PayHand(_) | Cycle | Trade => {
                    let p = &mut self.seats[a];
                    p.discard.push(p.hand.remove(index));
                    if cmd == Cycle && !p.hand.is_empty() {
                        return self.choose_command(cmd);
                    }
                }
                PeekLoss(kind) => {
                    let q = &mut self.seats[b];
                    let i = q.hand.iter().position(|&x| x == index).unwrap();
                    q.hand.remove(i);
                    if kind == 0 {
                        q.discard.push(index)
                    } else {
                        q.deck.insert(0, index)
                    }
                }
                StripTools(n) => {
                    let q = &mut self.seats[b];
                    q.discard.push(q.field[slot].remove_tool(index));
                    if n > 1 {
                        return self.choose_command(StripTools(n - 1));
                    }
                }
                _ => unreachable!(),
            }
        }
        match cmd {
            PayHand(n) if choice.is_some() => self.seats[a].draw(n),
            Cycle => self.technique(DrawTo(5), 0, 0, false),
            Trade if choice.is_some() => self.technique(ChosenLoss, 0, 0, false),
            _ => {}
        }
    }
}
