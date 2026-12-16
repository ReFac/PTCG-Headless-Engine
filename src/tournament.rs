//! Host-driven single-game tournament rulings. No system time or bot actions.
//! Sources: Fuzhou 2026 main draw, Play! Pokémon TCG Tournament Handbook §7.4.
use serde::{Deserialize, Serialize};

const MINUTE: u64 = 60_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "format", rename_all = "snake_case", deny_unknown_fields)]
pub enum Format {
    Fuzhou2026,
    InternationalSwiss { round_minutes: u16 },
    InternationalElimination { round_minutes: u16 },
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Ruling {
    Continue,
    Win(usize),
    Draw,
    Tiebreak { prizes: usize },
    JudgeRequired,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct MatchClock {
    rules: Format,
    elapsed_ms: u64,
    round_ms: u64,
    last_turn: Option<u32>,
    playing_for_lead: bool,
    ruling: Ruling,
}

impl MatchClock {
    pub fn new(rules: Format) -> Result<Self, String> {
        let minutes = match rules {
            Format::Fuzhou2026 => 35,
            Format::InternationalSwiss { round_minutes }
            | Format::InternationalElimination { round_minutes } => round_minutes,
        };
        if minutes == 0 {
            return Err("round_minutes must be positive".into());
        }
        Ok(Self {
            rules,
            elapsed_ms: 0,
            round_ms: u64::from(minutes) * MINUTE,
            last_turn: None,
            playing_for_lead: false,
            ruling: Ruling::Continue,
        })
    }

    /// Supply cumulative tournament time, excluding judge-approved extensions.
    /// Turn one belongs to the player going first, regardless of seat number.
    pub fn update(&mut self, elapsed_ms: u64, turn: u32, checkup: bool) -> Result<Ruling, String> {
        if elapsed_ms < self.elapsed_ms || self.ruling != Ruling::Continue {
            return Err("clock cannot go backwards or resume a decided match".into());
        }
        self.elapsed_ms = elapsed_ms;
        if elapsed_ms < self.round_ms {
            return Ok(Ruling::Continue);
        }
        if self.last_turn.is_none() {
            self.last_turn = Some(match self.rules {
                // Both players complete the same number of turns. If the
                // previous turn has already finished, use the next one.
                Format::Fuzhou2026 => {
                    let active = turn.saturating_add(u32::from(checkup)).max(1);
                    active.saturating_add(active & 1)
                }
                _ => turn.saturating_add(3),
            });
        }
        if self.rules != Format::Fuzhou2026 && elapsed_ms >= self.round_ms + 15 * MINUTE {
            // A hard stop can fall inside an unresolved choice. Never assign
            // a win using partially awarded prizes or a seeded tie-break.
            self.ruling = match self.rules {
                Format::InternationalSwiss { .. } => Ruling::Draw,
                _ => Ruling::JudgeRequired,
            };
        }
        Ok(self.ruling)
    }

    /// Called once per completed turn, before Pokémon Checkup.
    pub fn end_turn(&mut self, turn: u32, remaining: [usize; 2]) -> Ruling {
        if self.ruling == Ruling::Continue && self.last_turn.is_some_and(|end| turn >= end) {
            if matches!(self.rules, Format::InternationalSwiss { .. }) {
                self.ruling = Ruling::Draw;
            } else {
                self.playing_for_lead = true;
                self.after_resolution(remaining);
            }
        }
        self.ruling
    }

    /// Check only after both sides finish resolving a simultaneous event.
    pub fn after_resolution(&mut self, [a, b]: [usize; 2]) -> Ruling {
        if self.ruling == Ruling::Continue
            && self.playing_for_lead
            && a != b
            && (self.rules != Format::Fuzhou2026 || a.min(b) <= 2)
        {
            self.ruling = Ruling::Win(usize::from(b < a));
        }
        self.ruling
    }

    pub fn simultaneous(&mut self) -> Ruling {
        if self.ruling == Ruling::Continue {
            self.ruling = match self.rules {
                // An actual simultaneous finish (7.4.3.1) is distinct from
                // an incomplete Swiss game after overtime (7.4.4.2).
                Format::InternationalSwiss { .. } | Format::InternationalElimination { .. } => {
                    Ruling::Tiebreak { prizes: 6 }
                }
                Format::Fuzhou2026 => Ruling::Tiebreak { prizes: 1 },
            };
        }
        self.ruling
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Ruling::*;

    #[test]
    fn fuzhou_equal_turns_then_threshold_or_lead() {
        for turn in [7, 8] {
            let mut clock = MatchClock::new(Format::Fuzhou2026).unwrap();
            assert_eq!(clock.update(35 * MINUTE, turn, false), Ok(Continue));
            assert!(clock.update(1, 8, false).is_err());
            if turn == 7 {
                assert_eq!(clock.end_turn(7, [1, 2]), Continue);
            }
            let mut other = clock;
            assert_eq!(clock.end_turn(8, [1, 2]), Win(0));
            assert_eq!(other.end_turn(8, [3, 4]), Continue);
            assert_eq!(other.after_resolution([2, 2]), Continue);
            let mut tied = other;
            assert_eq!(tied.simultaneous(), Tiebreak { prizes: 1 });
            assert_eq!(other.after_resolution([2, 1]), Win(1));
        }
    }

    #[test]
    fn normal_simultaneous_finish_is_not_a_swiss_timeout() {
        let mut clock = MatchClock::new(Format::InternationalSwiss { round_minutes: 30 }).unwrap();
        assert_eq!(clock.simultaneous(), Ruling::Tiebreak { prizes: 6 });
        assert!(clock.update(30 * MINUTE, 10, false).is_err());
    }

    #[test]
    fn international_has_three_turns_and_a_hard_stop() {
        assert!(MatchClock::new(Format::InternationalSwiss { round_minutes: 0 }).is_err());
        for swiss in [true, false] {
            let mut c = MatchClock::new(if swiss {
                Format::InternationalSwiss { round_minutes: 30 }
            } else {
                Format::InternationalElimination { round_minutes: 30 }
            })
            .unwrap();
            c.update(30 * MINUTE, 4, true).unwrap();
            let mut hard = c;
            assert_eq!(
                hard.update(45 * MINUTE, 5, false),
                Ok(if swiss { Draw } else { JudgeRequired })
            );
            for t in 5..7 {
                assert_eq!(c.end_turn(t, [3, 4]), Continue);
            }
            assert_eq!(c.end_turn(7, [4, 4]), if swiss { Draw } else { Continue });
            if !swiss {
                let mut tied = c;
                assert_eq!(tied.simultaneous(), Tiebreak { prizes: 6 });
                assert_eq!(c.after_resolution([3, 4]), Win(0));
            }
        }
    }
}
