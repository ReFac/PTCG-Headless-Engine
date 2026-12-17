//! The same history drives rendering and replay. A paired session has no
//! simulation or hidden opponent state; only the server can advance it.
use super::*;
use cardlab::client::{Cue, Frame, PeerFrame, Route};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sync {
    Ready,
    Pending { drop: bool },
    Disconnected,
    Finished,
}

enum Feed {
    Local {
        game: Box<Timeline<'static>>,
        seed: u64,
    },
    Paired {
        history: History,
        log: Vec<String>,
        state: Sync,
    },
}

impl Feed {
    fn seek(&mut self, n: usize) {
        match self {
            Self::Local { game, .. } => game.seek(n),
            Self::Paired { history, .. } => history.seek(n),
        }
    }
}

pub(crate) struct Session {
    timeline: Feed,
    pub(super) dragging: Option<drag::Lift>,
    pub(super) motion: Option<motion::Motion>,
    pub(super) playing: bool,
    pub(super) speed: usize,
    result_seen: bool,
    viewer: Option<usize>,
    sound_pending: Option<(bool, bool)>,
}

impl std::ops::Deref for Session {
    type Target = History;

    fn deref(&self) -> &History {
        match &self.timeline {
            Feed::Local { game, .. } => game,
            Feed::Paired { history, .. } => history,
        }
    }
}

impl Session {
    pub(super) fn open(game: Battle<'static>, seed: u64) -> Self {
        Self {
            timeline: Feed::Local {
                game: Box::new(Timeline::spectate(game)),
                seed,
            },
            dragging: None,
            motion: None,
            playing: true,
            speed: 1,
            viewer: None,
            sound_pending: None,
            result_seen: false,
        }
    }

    pub(crate) fn paired(first: PeerFrame) -> Result<Self, String> {
        if first.revision != 0 {
            return Err("联机对局缺少初始画面".into());
        }
        Ok(Self {
            timeline: Feed::Paired {
                history: History::open(first),
                log: Vec::new(),
                state: Sync::Ready,
            },
            dragging: None,
            motion: None,
            playing: false,
            speed: 1,
            viewer: None,
            sound_pending: None,
            result_seen: false,
        })
    }

    pub(crate) fn set_viewer(&mut self, viewer: Option<usize>) {
        if let Feed::Local { game, .. } = &self.timeline
            && game.view_at(self.cursor(), viewer).is_some()
        {
            self.viewer = viewer;
            self.stop_motion();
            self.sound_pending = None;
        }
    }

    pub(crate) fn frame(&self) -> &Frame {
        match &self.timeline {
            Feed::Local { game, .. } => game
                .view_at(self.cursor(), self.viewer)
                .unwrap_or_else(|| game.frame()),
            Feed::Paired { history, .. } => history.frame(),
        }
    }
    pub(crate) fn previous_frame(&self) -> Option<&Frame> {
        match &self.timeline {
            Feed::Local { game, .. } => game.view_at(self.cursor().checked_sub(1)?, self.viewer),
            Feed::Paired { history, .. } => history.previous_frame(),
        }
    }

    pub(super) fn seek(&mut self, n: usize) {
        self.sound_pending = None;
        self.stop_motion();
        self.playing = false;
        self.dragging = None;
        self.timeline.seek(n);
    }

    pub(crate) fn seed(&self) -> Option<u64> {
        match self.timeline {
            Feed::Local { seed, .. } => Some(seed),
            Feed::Paired { .. } => None,
        }
    }

    pub(super) fn log(&self) -> &[String] {
        match &self.timeline {
            Feed::Local { game, .. } => self
                .viewer
                .map_or_else(|| game.battle().log(), |seat| game.battle().seat_log(seat)),
            Feed::Paired { log, .. } => log,
        }
    }

    pub(crate) fn showing_outcome(&self) -> bool {
        !self.frame().view["outcome"].is_null()
    }

    // Wait for the last attack and any open inspector. Scrubbing the timeline
    // or receiving the result while reviewing must never move the cursor.
    pub(crate) fn take_result(&mut self) -> bool {
        if self.result_seen || self.motion.is_some() || !self.live() || !self.showing_outcome() {
            return false;
        }
        self.result_seen = true;
        true
    }

    pub(crate) fn ended(&self) -> bool {
        match &self.timeline {
            Feed::Local { game, .. } => game.battle().ended(),
            Feed::Paired { state, .. } => *state == Sync::Finished,
        }
    }

    pub(super) fn can_advance(&self) -> bool {
        match &self.timeline {
            Feed::Local { game, .. } => game.can_advance(),
            Feed::Paired { history, .. } => !history.live(),
        }
    }

    pub(super) fn can_concede(&self) -> bool {
        self.live()
            && match &self.timeline {
                Feed::Local { game, .. } => !game.battle().ended(),
                Feed::Paired { state, .. } => *state == Sync::Ready,
            }
    }

    pub(super) fn status(&self) -> Option<&'static str> {
        let Feed::Paired { state, .. } = self.timeline else {
            return None;
        };
        match state {
            Sync::Disconnected => Some("连接已断开"),
            Sync::Pending { .. } => Some("正在提交"),
            Sync::Ready if num(&self.frame().view["actor"]) != 0 => Some("等待好友行动"),
            _ => None,
        }
    }

    pub(super) fn human_turn(&self) -> bool {
        self.live()
            && match &self.timeline {
                Feed::Local { game, .. } => game.battle().human_turn(),
                Feed::Paired { state, .. } => {
                    *state == Sync::Ready && num(&self.frame().view["actor"]) == 0
                }
            }
    }

    pub(super) fn routes(&self) -> &[Route] {
        if self.human_turn() {
            History::routes(self)
        } else {
            &[]
        }
    }

    pub(super) fn can_drag(&self, source: Source) -> bool {
        self.human_turn() && History::can_drag(self, source)
    }

    pub(super) fn choices(
        &self,
        frame: usize,
        source: Source,
        target: Target,
    ) -> impl Iterator<Item = usize> + '_ {
        History::choices(self, frame, source, target).filter(|_| self.human_turn())
    }

    // Do not apply the move optimistically. Until the next authenticated
    // revision, both click and drag routes stay locked.
    pub(super) fn submit(
        &mut self,
        connection: Option<&pair::Connection>,
        choice: Option<usize>,
        drop: bool,
        animate: bool,
    ) -> Result<(), String> {
        if !self.can_concede() || (choice.is_some() && !self.human_turn()) {
            return Err("当前不能提交操作".into());
        }
        match &mut self.timeline {
            Feed::Local { game, .. } => {
                if let Some(i) = choice {
                    game.step(Some(i))?;
                    self.transition(animate, drop);
                } else {
                    game.concede()?;
                    self.stop_motion();
                }
                self.playing = !self.ended();
            }
            Feed::Paired { history, state, .. } => {
                let peer = &connection.ok_or("连接已断开")?.peer;
                peer.submit(history.latest(), choice)?;
                *state = Sync::Pending { drop };
                self.dragging = None;
                self.stop_motion();
            }
        }
        Ok(())
    }

    pub(crate) fn disconnect(&mut self) {
        if let Feed::Paired { state, .. } = &mut self.timeline {
            *state = Sync::Disconnected;
            self.dragging = None;
            self.stop_motion();
        }
    }

    pub(crate) fn receive(&mut self, mut next: PeerFrame, animate: bool) -> Result<(), String> {
        let Feed::Paired {
            history,
            log,
            state,
        } = &mut self.timeline
        else {
            return Err("当前不是联机对局".into());
        };
        let line = next.line.take().ok_or("联机记录缺少操作说明")?;
        let drop = matches!(state, Sync::Pending { drop: true });
        let ended = !next.frame.view["outcome"].is_null();
        history.push(next)?;
        log.push(line);
        *state = if ended { Sync::Finished } else { Sync::Ready };
        if self.live() {
            self.transition(animate, drop);
        }
        Ok(())
    }

    pub(super) fn step(&mut self, choice: Option<usize>, animate: bool) -> Result<(), String> {
        match &mut self.timeline {
            Feed::Local { game, .. } => game.step(choice)?,
            Feed::Paired { history, .. } if !history.live() && choice.is_none() => {
                history.seek(history.cursor() + 1);
            }
            _ => return Err("只能回看已收到的对局记录".into()),
        }
        self.transition(animate, false);
        if self.live() && !self.can_advance() {
            self.playing = false;
        }
        Ok(())
    }

    // Consume sounds once per forward transition. Rendering extra frames or
    // scrubbing history cannot re-trigger a sample. No timing feeds back to AI.
    pub(crate) fn play_sounds(&mut self, audio: &Audio, catalog: &Catalog, dice: bool) {
        use cardlab::cards::Kind;
        let Some((animate, drop)) = self.sound_pending.take() else {
            return;
        };
        let Some(prev) = self.previous_frame() else {
            return;
        };
        let old = &prev.view;
        let v = &self.frame().view;
        let speed = if self.playing { self.speed } else { 1 };
        let delay = |ms: usize| {
            if animate {
                ms * RATES[speed].1 as usize / 900
            } else {
                0
            }
        };
        let mut draws = 0;
        let mut strike = false;
        let mut ko = false;
        let mut hit = false;
        for &cue in self.cues() {
            match cue {
                Cue::Play {
                    seat, card, target, ..
                } => {
                    if old["turn"] == 0 && num(&old["viewer"]) != seat {
                        continue;
                    }
                    let Some(c) = catalog.cards.get(card) else {
                        continue;
                    };
                    let sound = match c.kind {
                        Kind::Energy(_) | Kind::Special(_) => Sound::Energy,
                        Kind::Stadium(_) => Sound::Stadium,
                        Kind::Tool(_) => Sound::Equip,
                        Kind::Trainer(_) => Sound::Trainer,
                        Kind::Pokemon(_) if matches!(target, Target::Unit(..)) => Sound::Evolution,
                        Kind::Pokemon(_) => Sound::Play,
                    };
                    audio.after(sound, if drop { 0 } else { delay(326) });
                }
                Cue::Draw { count, .. } => draws = draws.max(count),
                Cue::Attack { .. } => strike = true,
                Cue::Damage { .. } => hit = true,
                Cue::Knockout { .. } => ko = true,
            }
        }
        if strike {
            audio.play(Sound::Strike);
        }
        let impact = if strike { delay(222) } else { 0 };
        if ko {
            audio.after(Sound::Knockout, impact);
        } else if hit {
            audio.after(Sound::Hit, impact);
        }
        for i in 0..draws.min(7) {
            audio.after(Sound::Draw, impact + i * delay(65).max(25));
        }
        if !list(&v["coins"]).is_empty() {
            audio.play(Sound::toss(dice));
        }
        let mut prizes = 0;
        let (mut healed, mut status) = (false, false);
        for seat in 0..2 {
            let a = &old["boards"][seat];
            let b = &v["boards"][seat];
            prizes += num(&a["prize_count"]).saturating_sub(num(&b["prize_count"]));
            for (was, now) in list(&a["field"]).iter().zip(list(&b["field"])) {
                if was["stack"] != now["stack"] {
                    continue;
                }
                healed |= num(&was["damage"]) > num(&now["damage"]);
                status |= was["status"]["special"] != now["status"]["special"]
                    || was["status"]["burned"] != now["status"]["burned"]
                    || was["status"]["poisoned"] != now["status"]["poisoned"];
            }
        }
        if prizes > 0 {
            for i in 0..prizes.min(3) {
                audio.after(Sound::Prize, impact + delay(150) + i * delay(120).max(75));
            }
        }
        if healed {
            audio.after(Sound::Heal, impact);
        }
        if status {
            audio.after(Sound::Status, impact);
        }
        if let Some(index) = prev.selected {
            match read(&old["actions"][index]["action"]) {
                "power" | "use_stadium" => audio.play(Sound::Power),
                "retreat" | "promote" => audio.play(Sound::Switch),
                "resolve" if !hit && draws == 0 && prizes == 0 && !ko => audio.play(Sound::Tap),
                _ => {}
            }
        }
    }
    fn transition(&mut self, animate: bool, drop: bool) {
        self.dragging = None;
        self.sound_pending = Some((animate, drop));
        self.motion = if animate {
            motion::Motion::new(self, if self.playing { self.speed } else { 1 })
        } else {
            None
        };
        if drop && let Some(motion) = &mut self.motion {
            motion.land_drop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardlab::client::Duel;

    fn fixture(region: &'static str) -> Duel<'static> {
        let lib = open_library(&cardlab::library::project_root(), region).unwrap();
        Duel::new(lib.c, lib.lineups.each_ref(), 42).unwrap()
    }

    #[test]
    fn both_views_follow_the_server_and_a_scrubbed_cursor_stays_put() {
        let mut game = fixture("zh-CN");
        let mut screens = [0, 1].map(|seat| Session::paired(game.frame(seat)).unwrap());
        for (seat, s) in screens.iter().enumerate() {
            assert_eq!(s.human_turn(), seat == game.actor());
            assert!(s.seed().is_none() && !s.can_advance());
        }
        let first_actor = game.actor();
        game.apply(first_actor, 0, Some(0)).unwrap();
        for (seat, s) in screens.iter_mut().enumerate() {
            s.receive(game.frame(seat), true).unwrap();
            assert_eq!(s.cursor(), 1);
            assert_eq!(s.log().len(), 1);
            assert!(s.motion.is_some());
            assert_eq!(
                s.previous_frame().unwrap().selected,
                (seat == first_actor).then_some(0)
            );
            assert!(s.step(None, true).is_err());
            assert!(s.receive(game.frame(seat), true).is_err());
            assert_eq!(s.log().len(), 1);
        }
        screens[1].seek(0);
        game.apply(game.actor(), 1, Some(0)).unwrap();
        for (seat, s) in screens.iter_mut().enumerate() {
            s.receive(game.frame(seat), true).unwrap();
            assert_eq!(s.latest(), 2);
            assert_eq!(s.log().len(), 2);
        }
        assert!(screens[0].live());
        let paused = &mut screens[1];
        assert_eq!(paused.cursor(), 0);
        assert!(paused.motion.is_none());
        assert!(!paused.human_turn() && !paused.can_concede() && paused.routes().is_empty());
        paused.step(None, true).unwrap();
        paused.step(None, true).unwrap();
        assert!(paused.live() && !paused.can_advance());
        assert_eq!(paused.frame().view, game.frame(1).frame.view);
        assert_eq!(game.revision(), 2);
    }

    #[test]
    fn outcome_arriving_during_review_waits_for_live_and_only_opens_once() {
        let mut game = fixture("zh-CN");
        let mut session = Session::paired(game.frame(0)).unwrap();
        assert!(!session.take_result());
        game.apply(game.actor(), 0, Some(0)).unwrap();
        session.receive(game.frame(0), true).unwrap();
        session.seek(0);
        game.apply(1, 1, None).unwrap();
        session.receive(game.frame(0), true).unwrap();
        assert!(session.ended());
        assert!(!session.take_result());
        assert_eq!(session.cursor(), 0);
        session.seek(session.latest());
        assert!(session.take_result());
        assert!(!session.take_result());
        session.seek(0);
        session.seek(session.latest());
        assert!(session.showing_outcome());
        assert!(!session.take_result());
    }

    #[test]
    fn pending_and_disconnected_players_cannot_resubmit_or_drag() {
        let mut game = fixture("en");
        let [left, right] = [0, 1].map(|seat| game.frame(seat));
        game.apply(game.actor(), 0, Some(0)).unwrap();
        let actor = game.actor();
        let initial = if actor == 0 { left } else { right };
        let current = game.frame(actor);
        let source = current.routes[0].source;
        let mut s = Session::paired(initial).unwrap();
        s.receive(current, true).unwrap();
        assert!(s.human_turn() && s.can_drag(source));
        if let Feed::Paired { state, .. } = &mut s.timeline {
            *state = Sync::Pending { drop: true };
        }
        assert!(!s.human_turn() && !s.can_concede() && !s.can_drag(source));
        assert!(s.submit(None, Some(0), false, true).is_err());
        s.disconnect();
        assert!(!s.can_concede() && s.routes().is_empty());
        assert!(s.motion.is_none());
        s.seek(0);
        s.step(None, true).unwrap();
        assert!(!s.human_turn() && !s.can_drag(source));
        assert_eq!(s.log().len(), 1);
    }
}
