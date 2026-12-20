//! Bounded inference for local bots. Only a visible, owned observation crosses
//! the worker boundary. A late decision cannot mutate game state or the RNG.
use super::{Card, Catalog, ChaCha8Rng, Game, Observation, Policy};
use crate::game::{Board, Unit};
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{mpsc, Arc, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

type Job = Box<dyn FnOnce() + Send>;
type Reply = (usize, ChaCha8Rng);

/// One bounded pool shared across games and training generations. A stuck
/// callback cannot force the program to spawn an unbounded number of threads.
fn pool() -> &'static mpsc::SyncSender<Job> {
    static POOL: OnceLock<mpsc::SyncSender<Job>> = OnceLock::new();
    POOL.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Job>(64);
        let rx = Arc::new(Mutex::new(rx));
        for i in 0..super::workers().max(2) {
            let rx = rx.clone();
            let _ = thread::Builder::new()
                .name(format!("ptcg-ai-{i}"))
                .spawn(move || loop {
                    let next = rx.lock().unwrap().recv();
                    let Ok(job) = next else { break };
                    // A panicking policy also loses its decision, not the worker.
                    let _ = catch_unwind(AssertUnwindSafe(job));
                });
        }
        tx
    })
}

/// A watchdog belongs to one game. Time is cumulative within a turn and
/// separate per seat, excluding human thinking time, render delays and pauses.
pub struct Watchdog {
    cards: Arc<[Card]>,
    budget: Duration,
    turn: u32,
    remaining: [Duration; 2],
    late: [Option<mpsc::Receiver<Reply>>; 2],
}

impl Watchdog {
    pub fn new(catalog: &Catalog) -> Self {
        let ms = std::env::var("PTCG_AI_TIMEOUT_MS")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(10_000);
        Self::with_budget(catalog, Duration::from_millis(ms))
    }

    pub fn with_budget(catalog: &Catalog, budget: Duration) -> Self {
        Self {
            cards: Arc::clone(&catalog.cards),
            budget,
            turn: 0,
            remaining: [budget; 2],
            late: [None, None],
        }
    }

    /// Advance a single local bot decision, or apply the timeout fallback.
    pub fn step(
        &mut self,
        game: &mut Game<'_>,
        policy: Policy,
        rng: &mut ChaCha8Rng,
    ) -> Result<(), String> {
        if game.outcome().is_some() {
            return Err("match has ended".into());
        }
        if game
            .controls()
            .is_some_and(|(seat, _)| seat == game.actor())
        {
            return Err("AI cannot act for the player".into());
        }
        let mut obs = game.observe();
        if let Some(i) = game.bot_choice(self, policy, &obs, rng) {
            game.apply(obs.actions.swap_remove(i));
            Ok(())
        } else {
            game.timeout_ai_turn()
        }
    }

    /// None requires Game::timeout_ai_turn. Custom frontends can still log
    /// which index was chosen before calling Game::step themselves.
    pub fn choose(
        &mut self,
        policy: Policy,
        obs: &Observation<'_>,
        rng: &mut ChaCha8Rng,
    ) -> Option<usize> {
        // Weights::choose needs neither inference nor a random draw for a
        // forced choice. Still honor an exhausted seat or an overdue worker.
        if obs.actions.len() == 1 && matches!(policy, Policy::Trained(_) | Policy::Zero(_)) {
            self.remaining[obs.actor] = self.begin(obs)?;
            return Some(0);
        }
        self.choose_with(obs, rng, move |cards, view, rng| {
            policy.choose_cards(cards, view, rng)
        })
    }

    fn begin(&mut self, obs: &Observation<'_>) -> Option<Duration> {
        if obs.turn != self.turn {
            self.turn = obs.turn;
            self.remaining = [self.budget; 2];
        }
        let seat = obs.actor;
        let budget = std::mem::take(&mut self.remaining[seat]);
        if budget.is_zero() || obs.actions.is_empty() {
            return None;
        }
        // Do not queue more jobs behind an unresponsive model. Each job owns
        // a unique reply channel so an old answer can never reach a new turn.
        if let Some(rx) = &self.late[seat] {
            if matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                return None;
            }
            self.late[seat] = None;
        }
        Some(budget)
    }

    /// Run a custom local scorer under the same deadline as the built-in policies.
    pub fn choose_with<F>(
        &mut self,
        obs: &Observation<'_>,
        rng: &mut ChaCha8Rng,
        scorer: F,
    ) -> Option<usize>
    where
        F: FnOnce(&[Card], &Observation<'_>, &mut ChaCha8Rng) -> usize + Send + 'static,
    {
        let seat = obs.actor;
        let budget = self.begin(obs)?;
        let pool = pool();
        let start = Instant::now();
        let (tx, rx) = mpsc::channel();
        let cards = self.cards.clone();
        let mut local_rng = rng.clone();
        let infer = owned(obs.clone(), move |view| {
            if start.elapsed() < budget {
                let index = scorer(&cards, view, &mut local_rng);
                let _ = tx.send((index, local_rng));
            }
        });
        pool.try_send(Box::new(infer)).ok()?;
        match rx.recv_timeout(budget.saturating_sub(start.elapsed())) {
            Ok((i, next)) if i < obs.actions.len() && start.elapsed() < budget => {
                self.remaining[seat] = budget.saturating_sub(start.elapsed());
                *rng = next;
                Some(i)
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.late[seat] = Some(rx);
                None
            }
            _ => None,
        }
    }
}

// Observation borrows slices of the two seats. Own just those slices, moving
// the already-cloned non-borrowed fields through the struct update. No Game,
// hidden deck order or raw pointer is sent to the potentially stuck scorer.
struct Slices {
    field: Vec<Unit>,
    discard: Vec<usize>,
    reveals: Vec<Vec<usize>>,
    judge_reveal: Vec<usize>,
    public_picks: Vec<usize>,
    revealed_returns: Vec<usize>,
}
impl Slices {
    fn take(b: Board<'_>) -> (Self, Board<'static>) {
        let slices = Self {
            field: b.field.to_vec(),
            discard: b.discard.to_vec(),
            reveals: b.reveals.to_vec(),
            judge_reveal: b.judge_reveal.to_vec(),
            public_picks: b.public_picks.to_vec(),
            revealed_returns: b.revealed_returns.to_vec(),
        };
        (
            slices,
            Board {
                field: &[],
                discard: &[],
                reveals: &[],
                judge_reveal: &[],
                public_picks: &[],
                revealed_returns: &[],
                ..b
            },
        )
    }

    fn bind(&self, b: Board<'static>) -> Board<'_> {
        Board {
            field: &self.field,
            discard: &self.discard,
            reveals: &self.reveals,
            judge_reveal: &self.judge_reveal,
            public_picks: &self.public_picks,
            revealed_returns: &self.revealed_returns,
            ..b
        }
    }
}

fn owned(
    o: Observation<'_>,
    f: impl FnOnce(&Observation<'_>) + Send + 'static,
) -> impl FnOnce() + Send + 'static {
    let [(left, a), (right, b)] = o.boards.map(Slices::take);
    let hand = o.hand.to_vec();
    let coins = o.coins.to_vec();
    let drawn = o.drawn_this_turn.to_vec();
    let played = o.played_this_turn.to_vec();
    let powers = o.used_powers.to_vec();
    let data: Observation<'static> = Observation {
        boards: [a, b],
        hand: &[],
        coins: &[],
        drawn_this_turn: &[],
        played_this_turn: &[],
        used_powers: &[],
        ..o
    };
    move || {
        let [a, b] = data.boards;
        f(&Observation {
            boards: [left.bind(a), right.bind(b)],
            hand: &hand,
            coins: &coins,
            drawn_this_turn: &drawn,
            played_this_turn: &played,
            used_powers: &powers,
            ..data
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{learned::PRIOR, Deck};
    use rand::{RngCore, SeedableRng};

    fn fixture() -> (&'static Catalog, Game<'static>) {
        let catalog = crate::game::tests::catalog();
        let deck: Deck = serde_json::from_str(include_str!("../../decks/en-fire.json")).unwrap();
        let game = Game::new(catalog, [&deck, &deck], 42, 1024).unwrap();
        (catalog, game)
    }

    #[test]
    fn blocked_callback_cannot_hold_the_turn_or_replace_the_rng() {
        let (catalog, game) = fixture();
        let mut w = Watchdog::with_budget(catalog, Duration::from_millis(350));
        let mut rng = ChaCha8Rng::seed_from_u64(42);
        let mut reference = rng.clone();
        let mut obs = game.observe();
        let original = obs.actor;
        let (started, entered) = mpsc::channel();
        let (release, blocker) = mpsc::channel();
        let start = Instant::now();
        let choice = w.choose_with(&obs, &mut rng, move |_, _, local| {
            local.next_u64();
            started.send(()).unwrap();
            blocker.recv_timeout(Duration::from_secs(8)).unwrap();
            1
        });
        assert_eq!(choice, None);
        assert!(start.elapsed() < Duration::from_secs(4));
        entered
            .try_recv()
            .expect("scorer started before the deadline");
        // A stalled callback must not enqueue more work for that seat or
        // block the other seat. An old reply is ignored even on later turns.
        obs.turn += 1;
        assert_eq!(w.choose(Policy::Greedy, &obs, &mut rng), None);
        obs.actor = 1 - original;
        assert_eq!(w.choose_with(&obs, &mut rng, |_, _, _| 0), Some(0));
        release.send(()).unwrap();
        obs.actor = original;
        let waiter = w.late[original].as_ref().unwrap();
        assert_eq!(waiter.recv_timeout(Duration::from_secs(3)).unwrap().0, 1);
        // We drained the late answer ourselves. Wait until its sender drops,
        // otherwise the receiver can momentarily look like an in-flight job.
        assert!(matches!(
            waiter.recv_timeout(Duration::from_secs(3)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        obs.turn += 1;
        assert_eq!(w.choose_with(&obs, &mut rng, |_, _, _| 0), Some(0));
        assert_eq!(rng.next_u64(), reference.next_u64());
    }

    #[test]
    fn invalid_response_exhausts_only_the_responsible_seats_budget() {
        let (c, g) = fixture();
        let mut w = Watchdog::with_budget(c, Duration::from_secs(5));
        let mut rng = ChaCha8Rng::seed_from_u64(0);
        let mut obs = g.observe();
        assert_eq!(w.choose_with(&obs, &mut rng, |_, _, _| usize::MAX), None);
        assert_eq!(w.choose(Policy::Random, &obs, &mut rng), None);
        obs.actor = 1 - obs.actor;
        assert!(w.choose(Policy::Random, &obs, &mut rng).is_some());
    }

    #[test]
    fn moving_observations_to_workers_preserves_visibility_actions_and_random_stream() {
        let (catalog, mut game) = fixture();
        let mut direct = ChaCha8Rng::seed_from_u64(67);
        let mut guarded = direct.clone();
        let mut w = Watchdog::with_budget(catalog, Duration::from_secs(10));
        let policies = [
            Policy::Random,
            Policy::Greedy,
            Policy::Trained(PRIOR),
            Policy::Zero(Default::default()),
        ];
        for i in 0..64 {
            let obs = game.observe();
            if obs.outcome.is_some() {
                break;
            }
            let expected = serde_json::json!(obs);
            owned(obs.clone(), move |copy| {
                assert_eq!(serde_json::json!(copy), expected)
            })();
            let policy = policies[i % policies.len()];
            let reference = policy.choose(catalog, &obs, &mut direct);
            assert_eq!(w.choose(policy, &obs, &mut guarded), Some(reference));
            game.step(reference).unwrap();
        }
        assert_eq!(direct.next_u64(), guarded.next_u64());
    }
}
