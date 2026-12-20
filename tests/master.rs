//! Public API checks independent of any finished student checkpoint.
use cardlab::{
    game::Reason,
    library::project_root,
    neural::{DeckPlan, Master, Model},
    Action, Catalog, Deck, Game, Phase,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::{collections::BTreeSet, fs, path::PathBuf};

// Translate the same rules identities to two local registrations. sv6-59 is
// another Finizen with different attacks and must keep its own embedding.
const LIST: [(&str, usize); 7] = [
    ("card:sv5-48", 4),
    ("card:sv5-49", 4),
    ("card:sv6-51", 4),
    ("card:sv6-136", 4),
    ("card:sv8-148", 4),
    ("card:me1-130", 4),
    ("card:sve-3", 36),
];
const OTHER_FINIZEN: &str = "card:sv6-59";

fn observation(g: &Game<'_>) -> Vec<u8> {
    serde_json::to_vec(&g.observe()).unwrap()
}

fn check_search(m: &Master, g: &Game<'_>) -> bool {
    let o = g.observe();
    if o.phase != Phase::Main || o.turn < 2 || o.actions.len() < 2 {
        return false;
    }
    let Some(pass) = o.actions.iter().position(|a| *a == Action::End) else {
        return false;
    };
    let before = observation(g);
    let mut reference = g.clone();
    reference.step(pass).unwrap();
    let policy = m.policy(g);
    assert!(policy < o.actions.len());
    let mut rng = ChaCha8Rng::seed_from_u64(730);
    assert_eq!(policy, m.choose(g, &mut rng, 0));
    assert_eq!(rng.get_word_pos(), 0);
    let choice = m.choose(g, &mut rng, 256);
    assert!(choice < o.actions.len());
    assert_eq!(observation(g), before);
    // Some moves take a high-confidence policy shortcut. Exercise an actual rollout.
    if rng.get_word_pos() == 0 {
        return false;
    }
    let mut hidden = ChaCha8Rng::seed_from_u64(91);
    let world = g.sample_inferred(&mut hidden).unwrap();
    assert_eq!(observation(&world), before);
    let mut passed = world.clone();
    passed.step(pass).unwrap();
    // Compare multisets so changing only the hand ordering cannot satisfy the test.
    let hand = |g: &Game<'_>| {
        let mut cards = g.observe().hand.to_vec();
        cards.sort_unstable();
        cards
    };
    if passed.actor() == o.actor || hand(&passed) == hand(&reference) {
        return false;
    }
    assert_eq!(policy, m.policy(&world));
    assert_eq!(m.value(g), m.value(&world));
    let mut same_rng = ChaCha8Rng::seed_from_u64(730);
    assert_eq!(choice, m.choose(&world, &mut same_rng, 256));
    assert_eq!(rng.get_word_pos(), same_rng.get_word_pos());
    assert_eq!(observation(&world), before);
    let mut real = g.clone();
    real.step(pass).unwrap();
    assert_eq!(observation(&real), observation(&reference));
    true
}

// Retain one decision from a completed legal game. Its label comes from
// the acting seat's actual outcome, including on the second player's turn.
fn lesson<'a>(c: &'a Catalog, m: &Master) -> (Game<'a>, usize, [i8; 2]) {
    let deck: Deck = LIST
        .iter()
        .map(|&(id, n)| (c.lookup(id).unwrap().id.clone(), n))
        .collect();
    let mut g = Game::new(c, [&deck; 2], 842, 1024).unwrap();
    let mut sample = None;
    while g.outcome().is_none() {
        let pick = Master::demonstrate(&g);
        if sample.is_none() && check_search(m, &g) {
            sample = Some((g.clone(), pick));
        }
        g.step(pick).unwrap();
    }
    g.audit([&deck; 2]).unwrap();
    let outcome = g.outcome().unwrap();
    assert!(matches!(
        outcome.reason,
        Reason::EmptyField | Reason::DeckOut | Reason::Prizes
    ));
    let (position, pick) = sample.expect("no searched decision with distinct hidden hands");
    (position, pick, outcome.reward())
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn bilingual_training_rebinds_one_shared_table_and_rejects_corruption() {
    let zh = Catalog::standard("zh-CN", Default::default()).unwrap();
    let en = Catalog::standard("en", Default::default()).unwrap();
    let teacher = Model::load(project_root().join("models/neural.json")).unwrap();
    let mut student = Master::bootstrap(&teacher, &zh, &[&zh, &en]).unwrap();
    let union: BTreeSet<_> = [&zh, &en]
        .into_iter()
        .flat_map(|c| c.cards.iter().map(move |x| c.canonical_id(&x.id).unwrap()))
        .collect();
    assert_eq!(student.count(), union.len());
    assert!(student.parameters() > teacher.parameter_count());
    assert_ne!(
        zh.lookup(LIST[0].0).unwrap().id,
        en.lookup(LIST[0].0).unwrap().id
    );
    let file = Scratch(
        std::env::temp_dir().join(format!("ptcg-student-{:016x}.bin", rand::random::<u64>())),
    );
    student.save(&file.0).unwrap();
    let initial = Master::load(&file.0, &zh).unwrap();
    assert!(!student.changed_cards(&initial).values().any(|&x| x));
    let expected: BTreeSet<_> = LIST.iter().map(|&(id, _)| id.to_owned()).collect();
    let (g, pick, reward) = lesson(&zh, &student);
    {
        let mut batch = student.batch();
        assert!(student.card_gradients(&batch).is_empty());
        let loss = student.imitate(&g, pick, reward, &mut batch);
        assert!(loss.is_finite());
        assert_eq!(batch.examples, 1);
        assert_eq!(
            student
                .card_gradients(&batch)
                .into_iter()
                .collect::<BTreeSet<_>>(),
            expected
        );
        let mut opt = student.optimizer();
        student.update(&mut opt, &batch, 1);
        // Re-score this demonstration with the new weights. The second
        // gradient is discarded and never fed back to the optimizer.
        let updated_loss = student.imitate(&g, pick, reward, &mut batch);
        assert!(
            updated_loss < loss,
            "{updated_loss} after one step, was {loss}"
        );
    }
    student.save(&file.0).unwrap();
    let bytes = fs::read(&file.0).unwrap();
    let mut rebound = Master::load(&file.0, &en).unwrap();
    let changes = rebound.changed_cards(&initial);
    for key in &expected {
        assert!(changes[key.as_str()], "no update for {key}");
    }
    assert!(!changes[OTHER_FINIZEN]);
    let (english, action, result) = lesson(&en, &rebound);
    let mut english_batch = rebound.batch();
    assert!(rebound
        .imitate(&english, action, result, &mut english_batch)
        .is_finite());
    assert_eq!(
        rebound
            .card_gradients(&english_batch)
            .into_iter()
            .collect::<BTreeSet<_>>(),
        expected
    );
    rebound.bind(&zh).unwrap();
    assert_eq!(student.policy(&g), rebound.policy(&g));
    rebound.save(&file.0).unwrap();
    assert!(fs::read(&file.0).unwrap() == bytes);

    let mut bad = bytes;
    bad.truncate(bad.len() - 4);
    fs::write(&file.0, &bad).unwrap();
    assert!(Master::load(&file.0, &en).is_err());
    bad.extend_from_slice(&f32::NAN.to_le_bytes());
    fs::write(&file.0, &bad).unwrap();
    assert!(Master::load(&file.0, &zh).is_err());
}

#[test]
fn priorities_follow_the_registered_line_and_energy_only() {
    let c = Catalog::standard("en", Default::default()).unwrap();
    let id = |key: &str| c.cards.iter().position(|card| card.id == key).unwrap();
    let [base, middle, ex, dark, water, a, b] = [
        "sv5-102", "sv5-103", "sv5-104", "sve-7", "sve-3", "sv5-48", "sv6-59",
    ]
    .map(id);
    let plan = |ids: &[usize]| DeckPlan::new(&c.cards, ids);
    assert_eq!(c.cards[a].name, c.cards[b].name);
    let short = plan(&[base, dark, a]);
    let long = plan(&[ex, base, middle, ex, dark, ex, ex, a]);
    assert!(long.priority(base) > short.priority(base));
    assert!(long.priority(middle) > short.priority(middle));
    assert!(plan(&[ex, dark]).priority(ex) > plan(&[ex, water]).priority(ex));
    assert!(long.priority(ex) > plan(&[ex, dark]).priority(ex));
    assert_eq!(short.priority(a), long.priority(a));
    assert_eq!(long.priority(b), 0.);
    let reversed: Vec<_> = long.ids().iter().rev().copied().collect();
    let reordered = plan(&reversed);
    assert_eq!(long.ids(), reordered.ids());
    assert_eq!(long.priority(base), reordered.priority(base));
    assert_eq!(short.priority(ex), 0.);
}

#[test]
fn transfer_trains_only_the_shared_head_and_preserves_both_languages() {
    use serde_json::{json, Value};
    use std::io::Write;

    // The transfer header contains the second network. The binary body
    // includes the entire original network, including both readouts.
    fn checkpoint(model: &Master, file: &Scratch) -> (Value, Vec<u8>) {
        model.save(&file.0).unwrap();
        let mut bytes = fs::read(&file.0).unwrap();
        let end = bytes.iter().position(|&b| b == b'\n').unwrap();
        let header = serde_json::from_slice(&bytes[..end]).unwrap();
        bytes.drain(..=end);
        (header, bytes)
    }

    let zh = Catalog::standard("zh-CN", Default::default()).unwrap();
    let en = Catalog::standard("en", Default::default()).unwrap();
    let teacher = Model::load(project_root().join("models/neural.json")).unwrap();
    let mut model = Master::bootstrap(&teacher, &zh, &[&zh, &en]).unwrap();
    let file = Scratch(
        std::env::temp_dir().join(format!("ptcg-transfer-{:016x}.bin", rand::random::<u64>())),
    );
    let (base, frozen) = checkpoint(&model, &file);
    let parameters = model.parameters();
    assert!(!model.has_transfer());
    model.enable_transfer(451).unwrap();
    assert!(model.has_transfer());
    assert!(model.parameters() > parameters);
    let initial = checkpoint(&model, &file).0;

    // Train from both regions in a single batch, as the replay trainer does.
    // lesson also verifies rollouts on two indistinguishable hidden worlds.
    let mut batch = model.batch();
    let (first, a, r) = lesson(&zh, &model);
    let mut before = model.imitate(&first, a, r, &mut batch);
    model.bind(&en).unwrap();
    let (second, b, s) = lesson(&en, &model);
    before += model.imitate(&second, b, s, &mut batch);
    assert_eq!(batch.examples, 2);
    assert!(model.card_gradients(&batch).is_empty());
    let mut optimizer = model.optimizer();
    model.update(&mut optimizer, &batch, 2);
    assert!(model.enable_transfer(999).is_err());
    let (trained, body) = checkpoint(&model, &file);
    assert!(body == frozen, "training rewrote frozen parameters");
    for key in ["ids", "games", "seed", "teacher"] {
        assert_eq!(trained[key], base[key]);
    }
    assert_eq!(trained["shared"]["tokens"], json!([]));
    assert_eq!(trained["shared"]["games"], 2);
    assert!(initial["shared"]["weights"] != trained["shared"]["weights"]);

    let mut loaded = Master::load(&file.0, &en).unwrap();
    assert!(loaded.has_transfer());
    assert_eq!(loaded.parameters(), model.parameters());
    assert_eq!(loaded.policy(&second), model.policy(&second));
    let mut check = loaded.batch();
    let mut after = loaded.imitate(&second, b, s, &mut check);
    loaded.bind(&zh).unwrap();
    model.bind(&zh).unwrap();
    assert_eq!(loaded.policy(&first), model.policy(&first));
    after += loaded.imitate(&first, a, r, &mut check);
    assert!(after < before, "shared loss was {before}, now {after}");
    let (round_trip, original) = checkpoint(&loaded, &file);
    assert!(round_trip == trained && original == frozen);

    // Leave the binary body valid to isolate each invalid header.
    let reject = |header: Value| {
        let mut out = fs::File::create(&file.0).unwrap();
        serde_json::to_writer(&mut out, &header).unwrap();
        out.write_all(b"\n").unwrap();
        out.write_all(&frozen).unwrap();
        drop(out);
        assert!(Master::load(&file.0, &zh).is_err());
        assert!(Master::load_transfer(&file.0, &zh).is_err());
    };
    let mut invalid = trained.clone();
    invalid["shared"]["tokens"] = json!([null]);
    reject(invalid);
    let mut invalid = trained.clone();
    invalid["shared"]["weights"][0] = json!(1.0e6);
    reject(invalid);
    let mut invalid = trained;
    invalid["shared"] = Value::Null;
    reject(invalid);
}

#[test]
fn only_transfer_inference_can_play_cards_added_after_training() {
    let zh = Catalog::standard("zh-CN", Default::default()).unwrap();
    let en = Catalog::standard("en", Default::default()).unwrap();
    let teacher = Model::load(project_root().join("models/neural.json")).unwrap();
    // A checkpoint trained with just one catalog must still be able to
    // play a legal English list whose only Basic has no learned vector.
    let mut model = Master::bootstrap(&teacher, &zh, &[&zh]).unwrap();
    let file =
        Scratch(std::env::temp_dir().join(format!("ptcg-cold-{:016x}.bin", rand::random::<u64>())));
    model.save(&file.0).unwrap();
    assert!(Master::load_transfer(&file.0, &zh).is_err());
    model.enable_transfer(73).unwrap();
    model.save(&file.0).unwrap();
    assert!(Master::load(&file.0, &en).is_err());
    assert!(model.bind(&en).is_err());
    let mut loaded = Master::load_transfer(&file.0, &en).unwrap();
    let seen: BTreeSet<_> = zh
        .cards
        .iter()
        .map(|x| zh.canonical_id(&x.id).unwrap())
        .collect();
    let expected: Vec<_> = en
        .cards
        .iter()
        .enumerate()
        .filter(|(_, x)| !seen.contains(en.canonical_id(&x.id).unwrap()))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(loaded.unembedded_indices().collect::<Vec<_>>(), expected);
    let starter = expected
        .into_iter()
        .map(|i| &en.cards[i])
        .find(|x| x.basic() && !x.ace())
        .unwrap();
    let energy = en.lookup("card:sve-3").unwrap();
    let deck: Deck = [(starter.id.clone(), 4), (energy.id.clone(), 56)].into();
    let mut g = Game::new(&en, [&deck; 2], 830, 1024).unwrap();
    let mut rng = ChaCha8Rng::seed_from_u64(3);
    let mut guard = cardlab::neural::TurnGuard::default();
    while g.outcome().is_none() {
        assert!(loaded.value(&g).is_finite());
        let pick = loaded.choose(&g, &mut rng, 4);
        g.step(guard.check(&g, pick)).unwrap();
    }
    assert_ne!(g.outcome().unwrap().reason, Reason::StepLimit);
    g.audit([&deck; 2]).unwrap();
    loaded.bind(&zh).unwrap();
    assert_eq!(loaded.unembedded_indices().count(), 0);
}
