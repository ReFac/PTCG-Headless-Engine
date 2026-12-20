//! CPU inference and the boundary between the actor's view and hidden cards.
use cardlab::{
    library::project_root,
    neural::{
        archetype::K,
        experts::CONTEXT,
        league::{Choice, League, WIDTH},
        LeafMode, Master,
    },
    Action, Catalog, Deck, Game, Phase,
};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::{fs, path::PathBuf};

#[test]
fn masked_pytorch_fixture_and_option_permutations_match_cpu_inference() {
    let net = League::load(&project_root().join("models/league.json")).unwrap();
    let mut choices: Vec<_> = (0..3)
        .map(|index| {
            let mut x = std::array::from_fn(|j| (((index + 1) * (j + 3) % 17) as f32 - 8.) / 8.);
            x[158] = 0.25;
            Choice { index, x }
        })
        .collect();
    // tools/league.py ActorCritic.forward on the frozen policy. Nine padding
    // rows filled with 123 and masked by length=3, then softmax on valid logits.
    let expected = [0.36032176, 0.14268574, 0.49699256];
    // The same padded batch with two nonzero expert gates, a different
    // opponent, and nonzero strategy features. Check output head layout too.
    let experts =
        League::load_for(&project_root().join("models/experts-zh-CN.json"), "zh-CN").unwrap();
    let mut x = [0.; CONTEXT];
    x[0] = 0.75;
    x[1] = 0.25;
    x[14] = 1.;
    for (i, v) in x.iter_mut().enumerate().skip(2 * K) {
        *v = (i % 7) as f32 / 8.;
    }
    let with_experts = [0.43647733, 0.14753975, 0.4159829];
    for _ in 0..3 {
        let (p, value) = net.evaluate(&choices);
        assert!((value - 0.32395425).abs() < 1e-5);
        assert!((p.iter().sum::<f32>() - 1.).abs() < 1e-6);
        for (prob, choice) in p.iter().zip(&choices) {
            assert!((prob - expected[choice.index]).abs() < 1e-5);
        }
        let (p, value) = experts.evaluate_with(&choices, Some(&x));
        assert!((value - 0.9636235).abs() < 1e-5);
        for (prob, choice) in p.iter().zip(&choices) {
            assert!((prob - with_experts[choice.index]).abs() < 1e-5);
        }
        choices.rotate_left(1);
    }
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn incomplete_or_corrupted_league_components_fail_closed() {
    let root = project_root().join("models");
    let path =
        Scratch(std::env::temp_dir().join(format!("league-{:016x}.json", rand::random::<u64>())));
    let en = Catalog::standard("en", Default::default()).unwrap();
    let (base, actor, hand) = (
        root.join("transfer.bin"),
        root.join("league.json"),
        root.join("hand.json"),
    );
    assert!(Master::load_league(&en, &base, &path.0, &hand).is_err());
    assert!(Master::load_league(&en, &base, &actor, &path.0).is_err());
    assert!(Master::load_league(&en, &root.join("master.bin"), &actor, &hand).is_err());
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(actor).unwrap()).unwrap();
    json["layers"][1][0] = serde_json::json!(100.);
    fs::write(&path.0, serde_json::to_vec(&json).unwrap()).unwrap();
    assert!(League::load(&path.0).is_err());
    json["layers"][1] = serde_json::json!([]);
    fs::write(&path.0, serde_json::to_vec(&json).unwrap()).unwrap();
    assert!(League::load(&path.0).is_err());
    let mut expert: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("experts-en.json")).unwrap()).unwrap();
    expert["experts"]["matrix"][0][0] = serde_json::json!(0.6);
    fs::write(&path.0, serde_json::to_vec(&expert).unwrap()).unwrap();
    assert!(League::load(&path.0).is_err());
    expert["experts"]["matrix"][0][0] = serde_json::json!(0.5);
    expert["experts"]["output"] = serde_json::json!([]);
    fs::write(&path.0, serde_json::to_vec(&expert).unwrap()).unwrap();
    assert!(League::load(&path.0).is_err());
}

fn snapshot(g: &Game<'_>) -> Vec<u8> {
    serde_json::to_vec(&g.observe()).unwrap()
}

// Check a genuinely different opponent hand, not a mere permutation.
fn after_pass(g: &Game<'_>, pass: usize) -> Vec<usize> {
    let mut next = g.clone();
    next.step(pass).unwrap();
    assert_ne!(next.actor(), g.actor());
    let mut hand = next.observe().hand.to_vec();
    hand.sort_unstable();
    hand
}

#[test]
fn both_catalogs_preserve_the_encoder_and_ignore_hidden_deals() {
    let root = project_root();
    let models = root.join("models");
    let base = models.join("transfer.bin");
    let actor = models.join("league.json");
    let policy = League::load(&actor).unwrap();
    for region in ["zh-CN", "en"] {
        let c = Catalog::standard(region, Default::default()).unwrap();
        let original = Master::load(&base, &c).unwrap();
        let league = Master::load_league(&c, &base, &actor, &models.join("hand.json")).unwrap();
        assert!(!league.changed_cards(&original).values().any(|&v| v));
        let path = models.join(format!("experts-{region}.json"));
        let expert = Master::load_league(
            &c,
            &base,
            &path,
            &models.join(format!("hand-{region}.json")),
        )
        .unwrap();
        let heads = League::load_for(&path, region).unwrap();
        assert!(!expert.changed_cards(&original).values().any(|&v| v));
        let decks: [Deck; 2] = ["fire", "water"].map(|kind| {
            serde_json::from_slice(
                &fs::read(root.join(format!("decks/{region}-{kind}.json"))).unwrap(),
            )
            .unwrap()
        });
        let mut g = Game::new(&c, decks.each_ref(), 842, 1024).unwrap();
        let mut hidden = ChaCha8Rng::seed_from_u64(24);
        let mut verified = false;
        while g.outcome().is_none() {
            let o = g.observe();
            if o.turn >= 2 && o.phase == Phase::Main && o.actions.len() > 1 {
                let pass = o.actions.iter().position(|x| *x == Action::End).unwrap();
                let w = g.sample_inferred(&mut hidden).unwrap();
                let mut rng = ChaCha8Rng::seed_from_u64(500);
                let mut other = rng.clone();
                let before = snapshot(&g);
                let picked = league.choose(&g, &mut rng, 8);
                if rng.get_word_pos() > 0 && after_pass(&g, pass) != after_pass(&w, pass) {
                    assert_eq!(before, snapshot(&w));
                    let tokens = original.options(&g);
                    assert_eq!(tokens.len(), o.actions.len().min(WIDTH));
                    for view in [&g, &w] {
                        let features = league.options(view);
                        assert_eq!(features.len(), tokens.len());
                        for (a, b) in tokens.iter().zip(features) {
                            assert_eq!((a.index, a.x), (b.index, b.x));
                        }
                    }
                    let (p, v) = policy.evaluate(&tokens);
                    assert_eq!(league.value(&g), v);
                    let best = league.policy(&g);
                    let j = tokens.iter().position(|x| x.index == best).unwrap();
                    assert!(p.iter().all(|&q| q <= p[j]));
                    assert_eq!(league.choose(&w, &mut other, 0), best);
                    assert_eq!(other.get_word_pos(), 0);
                    assert_eq!(league.choose(&w, &mut other, 8), picked);
                    assert_eq!(rng.get_word_pos(), other.get_word_pos());
                    let a = heads.context(&g, g.actor()).unwrap();
                    let b = heads.context(&g, 1 - g.actor()).unwrap();
                    assert_eq!(&a[..K], &b[K..2 * K]);
                    assert_eq!(&b[..K], &a[K..2 * K]);
                    assert!((a[CONTEXT - 1] + b[CONTEXT - 1]).abs() < 1e-5);
                    assert_ne!(
                        heads.evaluate_with(&tokens, Some(&a)),
                        heads.evaluate_with(&tokens, Some(&b))
                    );
                    assert_eq!(expert.value(&g), heads.evaluate_in(&g, &tokens).1);
                    assert_eq!(expert.describe_matchup(&w), expert.describe_matchup(&g));
                    assert_eq!(
                        expert.choose(&g, &mut rng, 8),
                        expert.choose(&w, &mut other, 8)
                    );
                    assert_eq!(rng.get_word_pos(), other.get_word_pos());
                    assert_eq!(before, snapshot(&g));
                    assert_eq!(before, snapshot(&w));
                    g.step(picked).unwrap();
                    g.audit(decks.each_ref()).unwrap();
                    verified = true;
                    break;
                }
            }
            g.step(Master::demonstrate(&g)).unwrap();
        }
        assert!(verified, "{region}: no eligible searched choice");
    }
}

#[test]
fn regional_models_reject_another_catalog_or_a_mixed_pair_of_networks() {
    let root = project_root().join("models");
    let base = root.join("transfer.bin");
    let en = Catalog::standard("en", Default::default()).unwrap();
    let zh = Catalog::standard("zh-CN", Default::default()).unwrap();
    for (lang, c, other) in [("en", &en, &zh), ("zh-CN", &zh, &en)] {
        let actor = root.join(format!("league-{lang}.json"));
        let hand = root.join(format!("hand-{lang}.json"));
        let mut m = Master::load_league(c, &base, &actor, &hand).unwrap();
        assert_eq!(m.hand_network().unwrap().region(), Some(lang));
        assert!(m.bind(other).is_err());
        m.bind(c).unwrap();
        assert!(Master::load_league(other, &base, &actor, &hand).is_err());
        assert!(Master::load_league(c, &base, &actor, &root.join("hand.json")).is_err());
        assert!(Master::load_league(c, &base, &root.join("league.json"), &hand).is_err());
    }
}

#[test]
fn registered_models_require_their_own_encoder_and_hand_sampler() {
    let old = project_root().join("models");
    let registered = old.join("registered");
    for region in ["zh-CN", "en"] {
        let catalog = Catalog::standard(region, Default::default()).unwrap();
        let transfer = registered.join("transfer.bin");
        let hand = format!("hand-{region}.json");
        let correct = registered.join(&hand);
        for stage in ["event", "general", "planning"] {
            let actor = registered.join(format!("{stage}-{region}.json"));
            let m = Master::load_league(&catalog, &transfer, &actor, &correct).unwrap();
            assert_eq!(m.has_planning(), stage != "event");
            let other = if region == "en" { "zh-CN" } else { "en" };
            assert!(League::load_for(&actor, other).is_err());
            assert!(Master::load_league(&catalog, &transfer, &actor, &old.join(&hand)).is_err());
            assert!(
                Master::load_league(&catalog, &old.join("transfer.bin"), &actor, &correct).is_err()
            );
        }
    }
}

#[test]
fn malformed_planning_models_do_not_silently_revert_to_the_parent() {
    let source = project_root().join("models/registered/planning-en.json");
    let mut model: serde_json::Value = serde_json::from_slice(&fs::read(source).unwrap()).unwrap();
    let path =
        Scratch(std::env::temp_dir().join(format!("plan-{:016x}.json", rand::random::<u64>())));
    for key in [
        "/planning/positions",
        "/planning/layers/9",
        "/planning",
        "/registered",
        "/experts",
    ] {
        let slot = model.pointer_mut(key).unwrap();
        let old = slot.take();
        if old.is_array() {
            *slot = serde_json::json!([]);
        }
        fs::write(&path.0, serde_json::to_vec(&model).unwrap()).unwrap();
        assert!(League::load(&path.0).is_err(), "missing {key}");
        *model.pointer_mut(key).unwrap() = old;
    }
}

#[test]
fn distilled_leaves_require_the_matching_teacher_and_training_pool() {
    let root = project_root().join("models/registered");
    let tmp =
        Scratch(std::env::temp_dir().join(format!("leaf-{:016x}.json", rand::random::<u64>())));
    for (region, other) in [("zh-CN", "en"), ("en", "zh-CN")] {
        let c = Catalog::standard(region, Default::default()).unwrap();
        let actor = |stage| root.join(format!("{stage}-{region}.json"));
        let leaf = actor("leaf");
        let mut m = Master::load_league(
            &c,
            &root.join("transfer.bin"),
            &actor("planning"),
            &actor("hand"),
        )
        .unwrap();
        assert!(m.set_leaf_mode(LeafMode::Distilled).is_err());
        assert!(m
            .install_leaf(&root.join(format!("leaf-{other}.json")))
            .is_err());
        let mut weights: serde_json::Value =
            serde_json::from_slice(&fs::read(&leaf).unwrap()).unwrap();
        for (key, replacement) in [
            ("/teacher_fnv1a64", serde_json::json!("wrong")),
            ("/training_fnv1a64", serde_json::json!("wrong")),
            ("/layers/0/0", serde_json::json!(200.)),
            ("/layers/2", serde_json::json!([])),
        ] {
            let old = weights.pointer_mut(key).unwrap().take();
            *weights.pointer_mut(key).unwrap() = replacement;
            fs::write(&tmp.0, serde_json::to_vec(&weights).unwrap()).unwrap();
            assert!(m.install_leaf(&tmp.0).is_err(), "accepted invalid {key}");
            *weights.pointer_mut(key).unwrap() = old;
        }
        assert!(m.set_leaf_mode(LeafMode::Distilled).is_err());
        assert!(m.install_response(&actor("rival")).is_err());
        m.install_leaf(&leaf).unwrap();
        assert!(m
            .install_response(&root.join(format!("rival-{other}.json")))
            .is_err());
        m.install_response(&actor("rival")).unwrap();
        m.set_leaf_mode(LeafMode::Distilled).unwrap();
        m.install_hand(m.hand_network().unwrap().clone()).unwrap();
        assert!(m.set_leaf_mode(LeafMode::Distilled).is_err());
        m.install_leaf(&leaf).unwrap();
        m.install_league(League::load(&actor("general")).unwrap())
            .unwrap();
        assert!(m.set_leaf_mode(LeafMode::Distilled).is_err());
        assert!(m.install_leaf(&leaf).is_err());
        m.install_league(League::load(&actor("event")).unwrap())
            .unwrap();
        assert!(m.set_leaf_mode(LeafMode::Planning).is_err());
        assert!(m.install_leaf(&leaf).is_err());
    }
}

fn check_leaf_modes(m: &mut Master, g: &Game<'_>, world: &Game<'_>, decks: &[Deck; 2]) {
    let x = m.leaf_inputs(g);
    assert_eq!(x, m.leaf_inputs(world));
    assert_eq!(x[0], m.leaf_value(g)); // Installing a student does not enable it.
    let teacher = m.value(g);
    let raw = m.policy(g);
    let mut finished = g.clone();
    while finished.outcome().is_none() {
        let pass = finished
            .legal()
            .iter()
            .position(|a| *a == Action::End)
            .unwrap_or(0);
        finished.step(pass).unwrap();
    }
    assert_eq!(
        finished.outcome().unwrap().reason,
        cardlab::game::Reason::DeckOut
    );
    let expected = f32::from(finished.outcome().unwrap().reward()[finished.actor()]);
    assert_eq!(expected, -1.);
    for mode in [LeafMode::Legacy, LeafMode::Planning, LeafMode::Distilled] {
        m.set_leaf_mode(mode).unwrap();
        assert_eq!(m.leaf_value(&finished), expected);
        assert_eq!(m.value(&finished), expected);
        let v = m.leaf_value(g);
        assert_eq!(v, m.leaf_value(world));
        assert!((-1.0..=1.0).contains(&v));
        assert_eq!(m.value(g), teacher);
        match mode {
            LeafMode::Legacy => assert_eq!(v, x[0]),
            LeafMode::Planning => assert_eq!(v, teacher),
            LeafMode::Distilled => assert_ne!(v, x[0]),
        }
        for (gumbel, short) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut rng = ChaCha8Rng::seed_from_u64(501);
            let mut same = rng.clone();
            assert_eq!(m.choose_with_search(g, &mut rng, 0, gumbel, short), raw);
            assert_eq!(rng.get_word_pos(), 0);
            let pick = m.choose_with_search(g, &mut rng, 8, gumbel, short);
            assert_eq!(
                pick,
                m.choose_with_search(world, &mut same, 8, gumbel, short)
            );
            assert!(rng.get_word_pos() > 0, "the search must sample a world");
            assert_eq!(rng.get_word_pos(), same.get_word_pos());
            let mut branch = g.clone();
            branch.step(pick).unwrap();
            branch.audit(decks.each_ref()).unwrap();
        }
    }
    m.set_leaf_mode(LeafMode::Legacy).unwrap();
}

#[test]
fn planning_uses_public_history_and_is_invariant_to_actual_hidden_cards() {
    let root = project_root();
    let models = root.join("models/registered");
    for (region, event) in [("zh-CN", "fuzhou"), ("en", "en-event")] {
        let c = Catalog::standard(region, Default::default()).unwrap();
        let actor = models.join(format!("planning-{region}.json"));
        let mut policy = League::load_for(&actor, region).unwrap();
        let mut m = Master::load_league(
            &c,
            &models.join("transfer.bin"),
            &actor,
            &models.join(format!("hand-{region}.json")),
        )
        .unwrap();
        let decks: [Deck; 2] = ["01", "04"].map(|rank| {
            let p = root.join(format!("decks/{event}/{rank}.json"));
            serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
        });
        let mut g = Game::new(&c, decks.each_ref(), 171, 1024).unwrap();
        while g.turn() == 0 {
            let i = g
                .legal()
                .iter()
                .position(|a| *a == Action::Ready)
                .unwrap_or(0);
            g.step(i).unwrap();
        }
        let setup = policy.observation(&g, m.hand_network()).unwrap();
        assert_eq!(setup[12..], [[0.; 32]; 4]);
        let end = |g: &Game| g.legal().iter().position(|a| *a == Action::End).unwrap();
        let count = g.observe().hand.len();
        g.step(end(&g)).unwrap();
        let x = policy.observation(&g, m.hand_network()).unwrap();
        assert_eq!(x[12][6], 1.); // End, from the previous actor.
        assert_eq!(x[12][13..16], [-1., 0.25, count as f32 / 20.]);
        assert_eq!(x[13..], [[0.; 32]; 3]);
        let choices = m.options(&g);
        let context = policy.context(&g, g.actor()).unwrap();
        let score = |obs| policy.evaluate_position(&choices, Some(&context), Some(obs));
        let (probs, value) = score(&x);
        assert_eq!(m.value(&g), value);
        let mut no_history = x;
        no_history[12].fill(0.);
        assert_ne!(score(&no_history), (probs, value));

        let before = snapshot(&g);
        let world = g.sample_world(&mut ChaCha8Rng::seed_from_u64(892)).unwrap();
        assert_ne!(after_pass(&g, end(&g)), after_pass(&world, end(&world)));
        assert_eq!(policy.observation(&world, m.hand_network()), Some(x));
        assert_eq!(m.value(&world), value);
        m.install_leaf(&models.join(format!("leaf-{region}.json")))
            .unwrap();
        check_leaf_modes(&mut m, &g, &world, &decks);
        m.install_response(&models.join(format!("rival-{region}.json")))
            .unwrap();
        let mut rng = ChaCha8Rng::seed_from_u64(271);
        let mut same = rng.clone();
        assert_eq!(m.choose(&g, &mut rng, 0), m.policy(&g));
        assert_eq!(rng.get_word_pos(), 0);
        let pick = m.choose(&g, &mut rng, 32);
        assert_eq!(pick, m.choose(&world, &mut same, 32));
        assert!(rng.get_word_pos() > 0);
        assert_eq!(rng.get_word_pos(), same.get_word_pos());
        let mut branch = g.clone();
        branch.step(pick).unwrap();
        branch.audit(decks.each_ref()).unwrap();
        assert_eq!(before, snapshot(&g));
        policy.use_belief(false);
        m.use_planning_belief(false);
        let masked = policy.observation(&g, m.hand_network()).unwrap();
        let mut expected = x;
        expected[9..12].fill([0.; 32]);
        expected[0][30] = 0.;
        assert_eq!(masked, expected);
        assert_ne!(masked, x);
        assert_ne!(m.value(&g), value);
        assert_eq!(
            m.value(&g),
            policy
                .evaluate_position(&choices, Some(&context), Some(&masked))
                .1
        );
        // Keep only the most recent four declarations. Recompute both age
        // and relative seat from the new observer's point of view.
        for _ in 0..4 {
            g.step(end(&g)).unwrap();
        }
        let recent = policy.observation(&g, m.hand_network()).unwrap();
        for (i, row) in recent[12..].iter().enumerate() {
            assert_eq!(row[13], if i % 2 == 0 { -1. } else { 1. });
            assert_eq!(row[14], (i + 1) as f32 / 4.);
        }
    }
}
