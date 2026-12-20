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
    Replay,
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
    pub(crate) writer: Option<archive::Writer>,
    pub(crate) recorded: bool,
    pub(crate) names: [String; 2],
    pub(crate) decks: [String; 2],
    replay_views: Vec<Frame>,
    replay_logs: [Vec<String>; 2],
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
    pub(crate) fn with_playback_speed(mut self, prefs: &Prefs) -> Self {
        self.speed = RATES
            .iter()
            .position(|&(_, ms)| ms == prefs.playback_ms)
            .unwrap_or(1);
        self
    }

    pub(super) fn open(game: Battle<'static>, seed: u64) -> Self {
        Self {
            timeline: Feed::Local {
                game: Box::new(Timeline::spectate(game)),
                seed,
            },
            writer: None,
            recorded: false,
            names: Default::default(),
            decks: Default::default(),
            replay_views: vec![],
            replay_logs: Default::default(),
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
            writer: None,
            recorded: false,
            names: Default::default(),
            decks: Default::default(),
            replay_views: vec![],
            replay_logs: Default::default(),
            dragging: None,
            motion: None,
            playing: false,
            speed: 1,
            viewer: None,
            sound_pending: None,
            result_seen: false,
        })
    }

    pub(crate) fn from_recording(r: archive::Replay) -> Self {
        Self {
            timeline: Feed::Paired {
                history: r.history,
                log: r.log,
                state: Sync::Replay,
            },
            writer: None,
            recorded: false,
            names: r.header.names,
            decks: r.header.decks,
            replay_logs: r.logs,
            replay_views: r.other,
            dragging: None,
            motion: None,
            playing: false,
            speed: 1,
            viewer: None,
            result_seen: true,
            sound_pending: None,
        }
    }

    pub(crate) fn is_replay(&self) -> bool {
        matches!(
            self.timeline,
            Feed::Paired {
                state: Sync::Replay,
                ..
            }
        )
    }

    pub(crate) fn is_paired(&self) -> bool {
        matches!(self.timeline, Feed::Paired { .. })
    }

    fn local_game(&self) -> Result<&Timeline<'static>, String> {
        match &self.timeline {
            Feed::Local { game, .. } => Ok(game),
            Feed::Paired { .. } => Err("多人联机或回放中已禁用此功能".into()),
        }
    }

    fn local_game_mut(&mut self) -> Result<&mut Timeline<'static>, String> {
        match &mut self.timeline {
            Feed::Local { game, .. } => Ok(game),
            Feed::Paired { .. } => Err("多人联机或回放中已禁用此功能".into()),
        }
    }

    pub(crate) fn cheat_peek_hand(&self, seat: usize) -> Result<Vec<usize>, String> {
        Ok(self
            .local_game()?
            .battle()
            .cheat_hand(seat)
            .ok_or("无效座位")?
            .to_vec())
    }

    pub(crate) fn cheat_peek_prizes(&self, seat: usize) -> Result<Vec<usize>, String> {
        Ok(self
            .local_game()?
            .battle()
            .cheat_prizes(seat)
            .ok_or("无效座位")?
            .to_vec())
    }

    pub(crate) fn cheat_peek_top(&self, seat: usize, count: usize) -> Result<Vec<usize>, String> {
        self.local_game()?
            .battle()
            .cheat_deck_top(seat, count)
            .ok_or_else(|| "无效座位".into())
    }

    pub(crate) fn cheat_draw(&mut self, seat: usize, count: usize) -> Result<usize, String> {
        let game = self.local_game_mut()?;
        let actual = game.battle_mut().cheat_draw(seat, count)?;
        game.refresh_live();
        self.stop_motion();
        self.sound_pending = None;
        Ok(actual)
    }

    pub(crate) fn cheat_heal(&mut self, seat: usize) -> Result<usize, String> {
        let game = self.local_game_mut()?;
        let healed = game.battle_mut().cheat_heal(seat)?;
        game.refresh_live();
        self.stop_motion();
        Ok(healed)
    }

    pub(crate) fn cheat_force_win(&mut self, winner: usize) -> Result<(), String> {
        let game = self.local_game_mut()?;
        game.battle_mut().cheat_force_win(winner)?;
        game.refresh_live();
        self.stop_motion();
        self.result_seen = false;
        Ok(())
    }

    pub(crate) fn cheat_undo(&mut self, steps: Option<usize>) -> Result<usize, String> {
        let game = self.local_game_mut()?;
        let undone = match steps {
            Some(n) => game.undo(n)?,
            None => game.undo_to_human()?,
        };
        self.stop_motion();
        self.dragging = None;
        self.playing = false;
        self.result_seen = false;
        self.sound_pending = None;
        Ok(undone)
    }

    pub(crate) fn save_frames(&mut self) -> Result<(), String> {
        let Some(mut writer) = self.writer.take() else {
            return Ok(());
        };
        while writer.next <= self.latest() {
            self.recorded = false;
            let index = writer.next;
            let previous = index.checked_sub(1);
            let (line, angle) = match &self.timeline {
                Feed::Local { game, .. } => {
                    let frame = game.view_at(index, None).unwrap();
                    let other = game.view_at(index, Some(1 - num(&frame.view["viewer"])));
                    let angle = other.map(|o| archive::Angle {
                        other: o.clone(),
                        lines: std::array::from_fn(|seat| {
                            previous.map(|i| game.battle().seat_log(seat)[i].clone())
                        }),
                    });
                    (previous.map(|i| game.battle().log()[i].clone()), angle)
                }
                Feed::Paired { log, .. } => (previous.map(|i| log[i].clone()), None),
            };
            writer.append(self.packet_at(index, line).unwrap(), angle)?;
        }
        self.recorded = true;
        if !self.ended() {
            self.writer = Some(writer);
        }
        Ok(())
    }
    pub(crate) fn set_viewer(&mut self, viewer: Option<usize>) {
        if !self.replay_views.is_empty() {
            self.viewer = viewer;
            self.stop_motion();
            self.sound_pending = None;
        }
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
            Feed::Paired { history, .. } => self.replay_view(history.cursor(), history.frame()),
        }
    }
    fn replay_view<'a>(&'a self, i: usize, primary: &'a Frame) -> &'a Frame {
        if let Some(viewer) = self.viewer
            && num(&primary.view["viewer"]) != viewer
        {
            return self.replay_views.get(i).unwrap_or(primary);
        }
        primary
    }
    pub(crate) fn previous_frame(&self) -> Option<&Frame> {
        match &self.timeline {
            Feed::Local { game, .. } => game.view_at(self.cursor().checked_sub(1)?, self.viewer),
            Feed::Paired { history, .. } => history
                .previous_frame()
                .map(|f| self.replay_view(history.cursor() - 1, f)),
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

    pub(crate) fn log(&self) -> &[String] {
        match &self.timeline {
            Feed::Local { game, .. } => self
                .viewer
                .map_or_else(|| game.battle().log(), |seat| game.battle().seat_log(seat)),
            Feed::Paired { log, .. } => self
                .viewer
                .map_or(log.as_slice(), |i| self.replay_logs[i].as_slice()),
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
            Feed::Paired { state, .. } => matches!(state, Sync::Finished | Sync::Replay),
        }
    }

    pub(super) fn search_task(&self) -> Option<Box<dyn FnOnce() + Send>> {
        match &self.timeline {
            Feed::Local { game, .. } if game.live() => game.battle().search_task(),
            _ => None,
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

#[cfg(test)]
mod replay_tests {
    use super::*;
    use cardlab::client::Duel;
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("ptcg-replay-{:016x}", rand::random::<u64>())))
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn attach(s: &mut Session, lib: &Library, mode: Mode, names: [&str; 2]) -> Temp {
        let dir = Temp::new();
        let header = archive::Header::new(lib, mode, names.map(str::to_owned)).unwrap();
        s.writer = Some(archive::Writer::create(&dir.0, &header).unwrap());
        s.save_frames().unwrap();
        dir
    }
    #[test]
    fn pair_records_both_perspectives_while_reviewing_without_posting_hidden_views() {
        let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
        let mut duel = Duel::new(lib.c, lib.lineups.each_ref(), 21).unwrap();
        let mut clients = [0, 1].map(|seat| {
            let mut session = Session::paired(duel.frame(seat)).unwrap();
            let mut names = ["Moon", "星星"];
            names.rotate_left(seat);
            let dir = attach(&mut session, &lib, Mode::Pair, names);
            (session, dir)
        });
        for _ in 0..6 {
            duel.apply(duel.actor(), duel.revision(), Some(0)).unwrap();
            for (seat, (s, _)) in clients.iter_mut().enumerate() {
                s.receive(duel.frame(seat), false).unwrap();
                s.save_frames().unwrap();
                s.seek(0);
            }
        }
        duel.apply(0, duel.revision(), None).unwrap();
        for (seat, (s, dir)) in clients.iter_mut().enumerate() {
            s.receive(duel.frame(seat), false).unwrap();
            s.save_frames().unwrap();
            let files = archive::list_records(&dir.0, false).unwrap();
            assert_eq!(files.len(), 1);
            let saved = &files[0];
            let data = std::fs::read_to_string(&saved.path).unwrap();
            let header = saved.header.as_ref().unwrap();
            assert_eq!(header.names[0], ["Moon", "星星"][seat]);
            assert!(header.decks[1].is_empty());
            assert!(!data.contains("\"angle\":"));
            assert!(!data.contains("\"seed\":"));
            let mut r = Session::from_recording(saved.play().unwrap());
            assert_eq!(r.latest(), duel.revision());
            assert!(!r.can_concede());
            while r.can_advance() {
                r.step(None, false).unwrap();
            }
            assert_eq!(r.frame().view, duel.frame(seat).frame.view);
            assert_eq!(r.log(), s.log());
            assert!(!r.human_turn());
            assert!(r.submit(None, None, false, false).is_err());
            assert!(r.is_replay());
        }
    }
    #[test]
    fn rematch_and_replay_restore_the_chosen_rate() {
        let lib = open_library(&cardlab::library::project_root(), "en").unwrap();
        let start = |seed, prefs: &Prefs| {
            let bots = [Some("greedy".parse().unwrap()); 2];
            let game = Battle::new(lib.c, lib.lineups.each_ref(), bots, seed).unwrap();
            Session::open(game, seed).with_playback_speed(prefs)
        };
        let mut p = Prefs::default();
        assert_eq!(RATES[start(4, &p).speed], ("1×", 900));
        for (i, (_, ms)) in RATES.iter().enumerate() {
            p.playback_ms = *ms;
            let mut next = start(5 + i as u64, &p);
            next.step(None, false).unwrap();
            next.seek(0);
            assert_eq!(next.speed, i);
        }
        assert_eq!(RATES[start(12, &p).speed], ("10×", 90));
        let mut game = start(13, &p);
        let dir = attach(&mut game, &lib, Mode::Watch, ["Computer I", "Computer II"]);
        let saved = archive::list_records(&dir.0, false).unwrap();
        let replay = Session::from_recording(saved[0].play().unwrap()).with_playback_speed(&p);
        assert_eq!(RATES[replay.speed], ("10×", 90));
        p.playback_ms = 0;
        assert_eq!(RATES[start(22, &p).speed], ("1×", 900));
    }
    #[test]
    fn saving_mid_match_backfills_all_frames_and_keeps_recording() {
        let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
        let game = Battle::new(
            lib.c,
            lib.lineups.each_ref(),
            [Some("greedy".parse().unwrap()); 2],
            21,
        )
        .unwrap();
        let mut s = Session::open(game, 21);
        for _ in 0..6 {
            s.step(None, false).unwrap();
        }
        s.seek(2);
        let dir = attach(&mut s, &lib, Mode::Watch, ["Computer I", "Computer II"]);
        assert_eq!(s.cursor(), 2);
        s.seek(6);
        s.step(None, false).unwrap();
        s.save_frames().unwrap();
        let records = archive::list_records(&dir.0, false).unwrap();
        assert_eq!(records.len(), 1);
        let mut replay = Session::from_recording(records[0].play().unwrap());
        assert_eq!(replay.latest(), 7);
        for i in 0..=7 {
            s.seek(i);
            replay.seek(i);
            assert_eq!(s.frame().view, replay.frame().view);
        }
    }
    #[test]
    fn recorded_computers_preserve_both_cameras_after_a_seek() {
        let lib = open_library(&cardlab::library::project_root(), "en").unwrap();
        let bots = [0, 1].map(|_| Some("greedy".parse().unwrap()));
        let game = Battle::new(lib.c, lib.lineups.each_ref(), bots, 56).unwrap();
        let mut s = Session::open(game, 56);
        let dir = attach(&mut s, &lib, Mode::Watch, ["Computer I", "Computer II"]);
        for _ in 0..14 {
            s.step(None, false).unwrap();
            s.save_frames().unwrap();
        }
        s.seek(2);
        s.step(None, false).unwrap();
        s.save_frames().unwrap();
        let files = archive::list_records(&dir.0, false).unwrap();
        let mut replay = Session::from_recording(files[0].play().unwrap());
        assert_eq!(replay.latest(), 14);
        for i in [0, 4, 8, 14] {
            s.seek(i);
            replay.seek(i);
            for camera in [None, Some(0), Some(1)] {
                s.set_viewer(camera);
                replay.set_viewer(camera);
                assert_eq!(s.frame().view, replay.frame().view);
                assert_eq!(s.log(), replay.log());
                assert_eq!(s.cues(), replay.cues());
            }
        }
    }
    #[test]
    fn human_recording_respects_opt_in_and_rejects_changed_files() {
        let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
        let game = Battle::new(
            lib.c,
            lib.lineups.each_ref(),
            [None, Some("greedy".parse().unwrap())],
            9,
        )
        .unwrap();
        let mut s = Session::open(game, 9);
        s.save_frames().unwrap();
        assert!(!s.recorded);
        let dir = attach(&mut s, &lib, Mode::Human, ["A", "Computer"]);
        for _ in 0..4 {
            if s.human_turn() {
                s.submit(None, Some(0), false, false).unwrap();
            } else {
                s.step(None, false).unwrap();
            }
            s.save_frames().unwrap();
        }
        s.submit(None, None, false, false).unwrap();
        s.save_frames().unwrap();
        let files = archive::list_records(&dir.0, false).unwrap();
        let replay = files[0].play().unwrap();
        assert_eq!(replay.history.latest(), 5);
        assert!(replay.other.is_empty());
        std::fs::write(&files[0].path, b"broken").unwrap();
        assert!(files[0].check().is_err());
        assert!(
            archive::list_records(&dir.0, false).unwrap()[0]
                .play()
                .is_err()
        );
    }

    #[test]
    fn single_player_cheats_and_undo_work_locally_and_are_blocked_when_paired() {
        let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
        let decks = [&lib.entries[0].deck, &lib.entries[1].deck];
        let mut local = Session::open(
            Battle::new(lib.c, decks, [None, Some(cardlab::policy::Policy::Greedy)], 77).unwrap(),
            77,
        );
        assert!(!local.is_paired());
        assert!(local.cheat_undo(Some(1)).is_err());
        // Advance past opening toss / first choice into Setup where hands are dealt.
        for _ in 0..8 {
            if local.cheat_peek_hand(0).unwrap().len() >= 7 {
                break;
            }
            if local.human_turn() {
                local.submit(None, Some(0), false, false).unwrap();
            } else {
                local.step(None, false).unwrap();
            }
        }
        let first_hand = local.cheat_peek_hand(0).unwrap();
        let opp_hand = local.cheat_peek_hand(1).unwrap();
        assert!(!opp_hand.is_empty());
        assert_eq!(local.cheat_peek_prizes(1).unwrap().len(), 6);
        assert_eq!(local.cheat_peek_top(1, 5).unwrap().len(), 5);
        let before = local.latest();
        if local.human_turn() {
            local.submit(None, Some(0), false, false).unwrap();
        } else {
            local.step(None, false).unwrap();
        }
        assert_eq!(local.latest(), before + 1);
        assert_eq!(local.cheat_undo(Some(1)).unwrap(), 1);
        assert_eq!(local.latest(), before);
        assert_eq!(local.cheat_peek_hand(0).unwrap(), first_hand);
        assert_eq!(local.cheat_draw(0, 1).unwrap(), 1);
        assert_eq!(local.cheat_peek_hand(0).unwrap().len(), first_hand.len() + 1);
        assert!(local.cheat_heal(0).is_ok());
        assert!(local.cheat_force_win(0).is_ok());
        assert!(local.ended());

        let duel = cardlab::client::Duel::new(lib.c, decks, 1).unwrap();
        let mut paired = Session::paired(duel.frame(0)).unwrap();
        assert!(paired.is_paired());
        assert!(paired.cheat_peek_hand(1).is_err());
        assert!(paired.cheat_peek_prizes(1).is_err());
        assert!(paired.cheat_peek_top(1, 5).is_err());
        assert!(paired.cheat_draw(0, 1).is_err());
        assert!(paired.cheat_heal(0).is_err());
        assert!(paired.cheat_force_win(0).is_err());
        assert!(paired.cheat_undo(Some(1)).is_err());
    }
}
