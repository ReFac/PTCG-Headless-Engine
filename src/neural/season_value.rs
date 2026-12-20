//! Public, role-specific card features for the mainland preview value model.
//! Slots contain catalog offsets only in the training file. The trained lookup
//! table is keyed by local rules ID, so the catalog may be reordered.
use super::{features, frontier::damage, frontier_value, DeckPlan};
use crate::{cards::Card, game::Observation, special};

pub const DENSE: usize = 192;
pub const SLOTS: usize = 60;
pub const GROUPS: [usize; 7] = [1, 1, 8, 8, 24, 9, 9];
pub const EMBED: usize = 12;
pub const WIDTH: usize = DENSE + EMBED * GROUPS.len();

pub struct State {
    pub dense: [f32; DENSE],
    pub tokens: [usize; SLOTS],
}

pub fn encode(cards: &[Card], o: &Observation<'_>, plans: &[DeckPlan; 2]) -> State {
    let mut dense = [0.; DENSE];
    dense[..frontier_value::INPUTS].copy_from_slice(&frontier_value::inputs(cards, o, plans));
    let mut tokens = [0; SLOTS];
    // Hand order carries no information. Select a deterministic multiset for
    // very large hands. The dense encoder still counts the entire hand.
    let mut hand = o.hand.to_vec();
    hand.sort_unstable();
    for (out, id) in tokens[18..42].iter_mut().zip(&hand) {
        *out = id + 1;
    }
    for (side, a) in [o.actor, 1 - o.actor].into_iter().enumerate() {
        let (us, them) = (&o.boards[a], &o.boards[1 - a]);
        let x = &mut dense[160 + side * 16..176 + side * 16];
        let Some(target) = them.field.first() else {
            continue;
        };
        let foe = cards[target.top()].stats();
        let hp = o.max_hp[1 - a][0].saturating_sub(target.damage);
        x[0] = foe.prizes.min(us.prize_count) as f32 / 3.;
        x[1] = f32::from(us.retreat_cost == Some(0));
        let mut charged = 0;
        for (i, u) in us.field.iter().enumerate() {
            let id = u.top();
            let s = cards[id].stats();
            if i == 0 {
                tokens[side] = id + 1
            } else if i <= 8 {
                tokens[2 + 8 * side + i - 1] = id + 1;
            }
            if !u.energy.is_empty() && charged < 9 {
                tokens[42 + 9 * side + charged] = id + 1;
                charged += 1;
            }
            let remaining = o.max_hp[a][i].saturating_sub(u.damage);
            let holder = features::holder(cards, o, a, u);
            x[2] += f32::from(us.active_powers.get(i).is_some_and(Option::is_some)) / 5.;
            x[3] += remaining as f32 / 900.;
            x[4] += f32::from(s.prizes >= them.prize_count) / 3.;
            x[5] += f32::from(s.prizes >= 2 && i != 0) / 3.;
            x[6] += f32::from(!u.energy.is_empty() && !s.printed_basic) / 3.;
            x[7] += f32::from(!u.energy.is_empty() && remaining >= 150) / 3.;
            for (j, m) in s.attacks.iter().enumerate() {
                let quote = if side == 0 && i == 0 {
                    o.attack_info.get(j)
                } else {
                    None
                };
                let need = quote.map_or_else(
                    || special::missing_for(cards, &u.energy, &m.cost, holder),
                    |v| v.missing,
                );
                if need > 1 {
                    continue;
                }
                let dynamic = if side == 0 {
                    damage::estimate(cards, o, i, 0, j, None)
                } else {
                    None
                };
                let raw = dynamic
                    .or_else(|| quote.and_then(|v| v.scaled_damage))
                    .unwrap_or(m.damage);
                let hit = if foe.weakness == Some(s.element) {
                    raw.saturating_mul(2)
                } else if foe.resistance == Some(s.element) {
                    raw.saturating_sub(foe.resistance_amount)
                } else {
                    raw
                };
                let pressure = (hit as f32 / 300.).min(1.5);
                let ko = f32::from(hit >= hp && hp > 0);
                for n in need..=1 {
                    let d = 8 + 4 * usize::from(i > 0) + n * 2;
                    x[d] = x[d].max(pressure);
                    x[d + 1] = x[d + 1].max(ko);
                }
            }
        }
    }
    State { dense, tokens }
}

/// Context tokens for the deck-aware value model. Registered card counts do
/// not reveal shuffled order. Discard piles, attachments and tools are public.
pub const CONTEXT: usize = 360;
pub const CONTEXT_WIDTH: usize = WIDTH + 6 * EMBED;

pub fn context(o: &Observation<'_>, plans: &[DeckPlan; 2]) -> [usize; CONTEXT] {
    let mut out = [0; CONTEXT];
    for (block, who) in out.chunks_exact_mut(180).zip([o.actor, 1 - o.actor]) {
        let b = &o.boards[who];
        for (dst, &id) in block[..60].iter_mut().zip(plans[who].ids()) {
            *dst = id + 1;
        }
        for (dst, &id) in block[60..120].iter_mut().zip(b.discard) {
            *dst = id + 1;
        }
        let attached = b.field.iter().flat_map(|u| {
            u.energy
                .iter()
                .chain(u.tool.iter())
                .chain(u.extra_tools.iter())
        });
        for (dst, &id) in block[120..].iter_mut().zip(attached) {
            *dst = id + 1;
        }
    }
    out
}
