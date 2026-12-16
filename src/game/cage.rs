//! Battle Cage protects both Benches only against counter placement by the
//! other player's Pokémon. Ordinary attack damage, self-inflicted counters,
//! Trainers and non-damaging Ability targets keep their usual rules.
use super::*;

impl Game<'_> {
    pub(super) fn cage_shields(&self, owner: usize, slot: usize) -> bool {
        (slot > 0 || self.seats[owner].promote) && self.venue_for(owner) == Some(Stadium::Cage)
    }

    pub(super) fn ability_counter_target(&self, owner: usize, slot: usize) -> bool {
        self.ability_target(owner, slot) && !self.cage_shields(owner, slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{fixture, id};

    #[test]
    fn cage_blocks_enemy_counters_on_either_bench_only() {
        let mut g = fixture();
        g.stadium = Some((0, id("me2-85")));
        for owner in 0..2 {
            g.seats[owner].field.push(Unit::new(id("sv5-44"), 0));
            assert!(g.ability_target(owner, 1));
            assert!(!g.ability_counter_target(owner, 1));
            assert!(g.ability_counter_target(owner, 0));
            assert!(g.counter_protected(owner, 1));
            assert!(!g.counter_protected(owner, 0));
            g.hit_bench(owner, 1, 30);
            assert_eq!(g.seats[owner].field[1].damage, 30);
        }
        g.remove_stadium();
        assert!(!g.counter_protected(1, 1));
        assert!(g.ability_counter_target(0, 1));
    }

    #[test]
    fn cage_prevents_attachment_and_checkup_punishment_on_the_bench() {
        let mut g = fixture();
        g.seats[0].field.push(Unit::new(id("sv5-44"), 0));
        g.seats[1].field[0] = Unit::new(id("sv10-96"), 0); // Sand Stream
        g.seats[1].field.push(Unit::new(id("sv5-104"), 0)); // Eroding Curse
        g.stadium = Some((1, id("me2-85")));
        assert_eq!(g.hand_attachment_damage(0, 1), 0);
        assert_eq!(g.hand_attachment_damage(0, 0), 20);
        g.start_checkup();
        assert_eq!(g.seats[0].field[0].damage, 20);
        assert_eq!(g.seats[0].field[1].damage, 0);
        g.remove_stadium();
        assert_eq!(g.hand_attachment_damage(0, 1), 20);
        g.start_checkup();
        assert_eq!(g.seats[0].field[1].damage, 20);
    }

    #[test]
    fn cage_separates_own_and_opposing_sources_of_identical_checkup_counters() {
        let mut g = fixture();
        g.stadium = Some((0, id("me2-85")));
        // Two Froslass would normally hit both Gengar ex. Each Benched
        // Pokémon still receives its owner's counter through Battle Cage.
        for p in &mut g.seats {
            p.field.push(Unit::new(id("sv6-53"), 0));
            p.field.push(Unit::new(id("sv5-104"), 0));
        }
        g.start_checkup();
        assert!(g.seats.iter().all(|p| p.field[2].damage == 10));
        g.remove_stadium();
        g.start_checkup();
        assert!(g.seats.iter().all(|p| p.field[2].damage == 30));
    }

    #[test]
    fn cage_filters_mortal_shuriken_and_stops_enemy_counter_doubling() {
        let mut g = fixture();
        g.stadium = Some((1, id("me2-85")));
        g.seats[1].field.push(Unit::new(id("sv5-44"), 0));
        g.seats[0].field[0] = Unit::new(id("me4-22"), 0);
        g.seats[0].hand.push(id("sve-3"));
        let can_target = |g: &Game<'_>, slot| {
            g.legal()
                .iter()
                .any(|a| matches!(a,Action::Power{target,..} if *target==slot))
        };
        assert!(can_target(&g, 0));
        assert!(!can_target(&g, 1));
        let mut no_cage = g.clone();
        no_cage.remove_stadium();
        assert!(can_target(&no_cage, 1));

        g.seats[0].field[0] = Unit::new(id("me2pt5-51"), 0);
        g.seats[0].field[0].energy = vec![id("sve-3"); 2];
        for u in &mut g.seats[1].field {
            u.damage = 20
        }
        crate::game::tests::choose(&mut g, |a| matches!(a, Action::Attack { attack: 0, .. }));
        assert_eq!(g.seats[1].field[0].damage, 40);
        assert_eq!(g.seats[1].field[1].damage, 20);
    }
}
