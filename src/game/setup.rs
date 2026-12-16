//! A Pokémon's printed stage, permissions during setup, and status once
//! in play are three separate questions. Only the first counts for deck building.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningRole {
    Basic,
    OptionalActive,
    OptionalActiveOrBench,
    Ineligible,
}

impl OpeningRole {
    pub fn can_place(self, active: bool) -> bool {
        match self {
            Self::Basic | Self::OptionalActiveOrBench => true,
            Self::OptionalActive => active,
            Self::Ineligible => false,
        }
    }
}

impl Card {
    pub fn opening_role(&self) -> OpeningRole {
        match &self.kind {
            Kind::Pokemon(s) if s.printed_basic => OpeningRole::Basic,
            Kind::Pokemon(s) if s.power == Some(Power::Link(Link::Explosiveness)) => {
                OpeningRole::OptionalActive
            }
            Kind::Trainer(Trainer::Relic(equipment::Relic::Doll)) => {
                OpeningRole::OptionalActiveOrBench
            }
            _ => OpeningRole::Ineligible,
        }
    }
}

/// Optional head judge intervention at the first eligible redraw. Disabled
/// in ordinary simulations. Mainland §11.3 and Play! Pokémon §7.4.2.2 differ.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MulliganJudge {
    Mainland,
    International,
}

impl MulliganJudge {
    fn threshold(self) -> usize {
        match self {
            Self::Mainland => 9,
            Self::International => 8,
        }
    }
}

impl Seat {
    pub(super) fn reject_opening(&mut self) {
        self.mulligans += 1;
        self.reveals.push(self.hand.clone());
        self.drawn.clear();
        self.deck.append(&mut self.hand);
        // An optional starter can be declined after reserving face-down prizes.
        self.deck.append(&mut self.prizes);
    }

    pub(super) fn prepare(
        &mut self,
        cards: &[Card],
        rng: &mut ChaCha8Rng,
        judge: Option<MulliganJudge>,
    ) {
        // Bound the work of one step without changing odds or inventing a
        // forced Basic. In a long streak, yield the mandatory Skip to the caller.
        const AUTO_DRAWS: usize = 64;
        for attempt in 1..=AUTO_DRAWS {
            self.deck.shuffle(rng);
            if judge.is_some_and(|j| self.mulligans >= j.threshold()) {
                // Catalog::expand required a printed Basic, and a redraw
                // has just returned every card (including any reserved prizes).
                let pos = self
                    .deck
                    .iter()
                    .rposition(|&i| cards[i].basic())
                    .expect("validated deck must contain a printed Basic");
                self.judge_reveal
                    .extend(self.deck[pos..].iter().rev().copied());
                let basic = self.deck.remove(pos);
                self.deck.shuffle(rng);
                self.draw(6);
                self.hand.push(basic);
                break;
            }
            self.draw(7);
            if self
                .hand
                .iter()
                .any(|&i| cards[i].opening_role().can_place(true))
                || attempt == AUTO_DRAWS
            {
                break;
            }
            self.reject_opening();
        }
        self.prizes = self.deck.split_off(self.deck.len() - 6);
    }
}

impl Game<'_> {
    /// Configure the optional tournament procedure before the first deal.
    pub fn with_mulligan_judge(mut self, judge: MulliganJudge) -> Self {
        if self.phase == Phase::ChooseFirst {
            self.mulligan_judge = Some(judge);
        }
        self
    }

    pub(super) fn choose_setup_actor(&mut self) {
        // An initially optional hand may be declined. Re-evaluate which
        // side must commit before the other side's extra failures are shown.
        if self.seats.iter().all(|p| p.field.is_empty()) {
            let other = 1 - self.first;
            self.actor = if self.seats[other].mulligans < self.seats[self.first].mulligans {
                other
            } else {
                self.first
            };
        }
    }

    pub(super) fn bonus(&self, i: usize) -> usize {
        let other = &self.seats[1 - i];
        let net = other.mulligans.saturating_sub(self.seats[i].mulligans);
        if self.mulligan_judge == Some(MulliganJudge::Mainland) {
            net + other.judge_reveal.len().div_ceil(7)
        } else {
            net
        }
    }
}
