//! Offline JSONL adapter to the same library, table and replay as the desktop.
use cardlab::{
    client::{
        decks::{self, Arrangement, Group, Library},
        Battle, Source, Target, Timeline, Zone,
    },
    library::{project_root, region_name},
    policy::Policy,
    Catalog, Deck,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Write},
    path::Path,
    process::ExitCode,
};

#[derive(Deserialize)]
#[serde(untagged)]
enum Id {
    Key(String),
    Index(usize),
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Search {
        #[serde(default)]
        query: String,
        group: Option<Group>,
        element: Option<String>,
        subtype: Option<String>,
        #[serde(default)]
        offset: usize,
        limit: Option<usize>,
    },
    Card {
        id: Id,
    },
    Versions {
        id: Id,
    },
    Decks {
        #[serde(default)]
        query: String,
        custom: Option<bool>,
    },
    Groups {
        seat: Option<usize>,
        #[serde(default)]
        order: Arrangement,
    },
    Choose {
        seat: usize,
        index: usize,
    },
    ReplacePrint {
        seat: Option<usize>,
        from: Id,
        to: Id,
        count: Option<usize>,
    },
    Draft {
        seat: Option<usize>,
        index: Option<usize>,
    },
    Add {
        id: Id,
    },
    Remove {
        id: Id,
    },
    Validate,
    Save {
        name: String,
        #[serde(default)]
        overwrite: bool,
    },
    Start {
        seed: Option<u64>,
        policies: Option<Box<[Option<Policy>; 2]>>,
    },
    Observe,
    Step {
        index: Option<usize>,
        frame: Option<usize>,
    },
    Drop {
        frame: usize,
        source: Source,
        target: Target,
        index: Option<usize>,
    },
    Seek {
        index: usize,
    },
    Zone {
        zone: Zone,
    },
    Concede,
}

struct Session<'a> {
    root: &'a Path,
    library: Library<'a>,
    draft: Deck,
    table: Option<Timeline<'a>>,
}

impl<'a> Session<'a> {
    fn table(&mut self) -> Result<&mut Timeline<'a>, String> {
        self.table.as_mut().ok_or_else(|| "请先开始对局".into())
    }

    fn resolve(&self, id: Id) -> Result<usize, String> {
        let lib = &self.library;
        let index = match id {
            Id::Index(i) => lib.c.printing(i).map(|_| i),
            Id::Key(s) => lib.index.id(&s).filter(|&i| {
                lib.c
                    .printing(i)
                    .is_some_and(|p| p.key == s || p.official_id == s)
            }),
        };
        index.ok_or_else(|| format!("无效或不属于 {} 环境的印刷编号", lib.region))
    }

    fn card(&self, i: usize) -> Value {
        let lib = &self.library;
        let mut row = json!(lib.c.printing(i));
        row["index"] = json!(i);
        row["name"] = json!(lib.c.cards[i].name);
        row["group"] = json!(lib.index.group(i));
        row["subtype"] = json!(lib.index.subtype(i));
        row["element"] = json!(lib.index.element(i));
        row
    }

    fn counted_cards(&self, entries: Vec<(usize, usize)>) -> Vec<Value> {
        entries
            .into_iter()
            .map(|(i, count)| {
                let mut card = self.card(i);
                card["count"] = json!(count);
                card
            })
            .collect()
    }

    fn deck(&self, d: &Deck) -> Value {
        let index = &self.library.index;
        let cards = self.counted_cards(index.entries(d));
        json!({"deck": d, "cards":cards, "totals":index.totals(d)})
    }

    fn run(&mut self, op: Request) -> Result<Value, String> {
        use Request::*;
        let lib = &mut self.library;
        let c = lib.c;
        match op {
            Search {
                query,
                group,
                element,
                subtype,
                offset,
                limit,
            } => {
                let found = lib.index.search_filtered(
                    &query,
                    group,
                    element.as_deref(),
                    subtype.as_deref(),
                );
                let total = found.len();
                let cards: Vec<_> = found
                    .into_iter()
                    .skip(offset)
                    .take(limit.unwrap_or(50))
                    .map(|i| self.card(i))
                    .collect();
                Ok(json!({"total": total, "cards":cards}))
            }
            Card { id } => {
                let i = self.resolve(id)?;
                let mut row = self.card(i);
                let mut rules = c.source(&c.cards[i].id).ok_or("卡牌资料不存在")?.clone();
                if let Some(obj) = rules.as_object_mut() {
                    for field in [
                        "printings",
                        "regulation_mark",
                        "id",
                        "printing_id",
                        "set",
                        "number",
                        "release_date",
                    ] {
                        obj.remove(field);
                    }
                }
                row["rules"] = rules;
                row["compiled"] = json!(c.cards[i]);
                Ok(row)
            }
            Versions { id } => {
                let i = self.resolve(id)?;
                let cards: Vec<_> = c.versions(i).iter().map(|&v| self.card(v)).collect();
                Ok(json!({"cards":cards}))
            }
            Decks { query, custom } => {
                let query = query.trim().to_lowercase();
                let entries: Vec<_> = lib.entries.iter().enumerate()
                    .filter(|(_, e)| custom.is_none_or(|x| x == e.custom)
                        && e.name.to_lowercase().contains(&query))
                    .map(|(index,e)| {
                        json!({"index": index, "name": e.name, "custom": e.custom, "deck": e.deck})
                    }).collect();
                Ok(json!({
                    "region": lib.region,
                    "entries": entries,
                    "selected": lib.selected,
                    "lineups": lib.lineups,
                }))
            }
            Groups { seat, order } => {
                let deck = match seat {
                    Some(seat) => self.library.lineups.get(seat).ok_or("无效座位")?,
                    None => &self.draft,
                };
                let groups: Vec<_> = self.library.index.groups(deck, order).into_iter()
                    .map(|group| {
                        let count: usize = group.cards.iter().map(|(_,n)| n).sum();
                        json!({"name": group.name, "count": count, "cards": self.counted_cards(group.cards)})
                    }).collect();
                Ok(json!({"groups":groups}))
            }
            Choose { seat, index } => {
                lib.choose(seat, index)?;
                Ok(self.deck(&self.library.lineups[seat]))
            }
            ReplacePrint {
                seat,
                from,
                to,
                count,
            } => {
                let from = self.resolve(from)?;
                let to = self.resolve(to)?;
                let deck = match seat {
                    Some(seat) => self.library.lineups.get_mut(seat).ok_or("无效座位")?,
                    None => &mut self.draft,
                };
                decks::replace_print(c, deck, from, to, count.unwrap_or(1))?;
                Ok(self.deck(seat.map_or(&self.draft, |s| &self.library.lineups[s])))
            }
            Draft { seat, index } => {
                self.draft = match (seat, index) {
                    (Some(i), None) => lib.lineups.get(i).ok_or("无效座位")?.clone(),
                    (None, Some(i)) => lib.entries.get(i).ok_or("套牌不存在")?.deck.clone(),
                    (None, None) => Deck::new(),
                    _ => return Err("请选择一个草稿来源".into()),
                };
                Ok(self.deck(&self.draft))
            }
            Add { id } => {
                let i = self.resolve(id)?;
                decks::add(c, &mut self.draft, i)?;
                Ok(self.deck(&self.draft))
            }
            Remove { id } => {
                let i = self.resolve(id)?;
                if !decks::remove(c, &mut self.draft, i) {
                    return Err("套牌中没有该印刷".into());
                }
                Ok(self.deck(&self.draft))
            }
            Validate => {
                decks::validate(c, &self.draft)?;
                Ok(self.deck(&self.draft))
            }
            Save { name, overwrite } => {
                let index = lib.save(self.root, &name, &self.draft, overwrite)?;
                self.draft.clone_from(&lib.entries[index].deck);
                Ok(json!({"index":index,"name":lib.entries[index].name,"deck":self.draft}))
            }
            Start { seed, policies } => {
                let policies = match policies {
                    Some(p) => *p,
                    None => [None, Some("greedy".parse()?)],
                };
                let battle = Battle::new(c, lib.lineups.each_ref(), policies, seed.unwrap_or(42))?;
                let table = self.table.insert(Timeline::open(battle));
                Ok(observe(table))
            }
            Observe => Ok(observe(self.table()?)),
            Step { index, frame } => {
                let t = self.table()?;
                if frame.is_some_and(|f| f != t.cursor()) {
                    return Err("对局帧已变化".into());
                }
                t.step(index)?;
                Ok(observe(t))
            }
            Drop {
                frame,
                source,
                target,
                index,
            } => {
                let t = self.table()?;
                let choices: Vec<_> = t.choices(frame, source, target).collect();
                let choice = match (index, choices.as_slice()) {
                    (Some(i), _) if choices.contains(&i) => i,
                    (Some(_), _) | (None, []) => return Err("当前帧没有该拖放动作".into()),
                    (None, [i]) => *i,
                    _ => return Ok(json!({"choices": choices, "cursor": t.cursor()})),
                };
                t.step(Some(choice))?;
                Ok(observe(t))
            }
            Seek { index } => {
                let t = self.table()?;
                t.seek(index);
                Ok(observe(t))
            }
            Zone { zone } => {
                let view = &self.table()?.frame().view;
                validate_zone(zone, view)?;
                let (title, groups) = zone.open(view);
                Ok(json!({"title": title, "groups": groups}))
            }
            Concede => {
                let t = self.table()?;
                t.concede()?;
                Ok(observe(t))
            }
        }
    }
}

fn validate_zone(zone: Zone, view: &Value) -> Result<(), String> {
    match zone {
        Zone::Discard(s) | Zone::Public(s) | Zone::Prizes(s) if view["boards"].get(s).is_none() => {
            Err("无效座位".into())
        }
        Zone::Unit(s, i) if view["boards"][s]["field"].get(i).is_none() => Err("无效位置".into()),
        _ => Ok(()),
    }
}

fn observe(t: &Timeline<'_>) -> Value {
    let mut frame = json!(t.frame());
    frame["cursor"] = json!(t.cursor());
    frame["latest"] = json!(t.latest());
    frame["live"] = json!(t.live());
    frame["can_advance"] = json!(t.can_advance());
    frame["routes"] = json!(t.routes());
    frame["log"] = json!(&t.battle().log()[..t.cursor()]);
    frame
}

fn serve() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let input = args.next().unwrap_or_else(|| "zh-CN".into());
    if matches!(input.as_str(), "-h" | "--help") {
        println!(
            "local-client [zh-CN|en]\nJSONL over stdin/stdout. See docs/engine/local-client.md"
        );
        return Ok(());
    }
    if args.next().is_some() {
        return Err("expected local-client [zh-CN|en]".into());
    }
    let region = region_name(&input)?;
    let root = project_root();
    let catalog = Catalog::standard(region, Default::default())?.with_printings()?;
    let mut session = Session {
        root: &root,
        library: Library::open(&root, region, &catalog)?,
        draft: Deck::new(),
        table: None,
    };
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let reply = serde_json::from_str(&line?)
            .map_err(|e| e.to_string())
            .and_then(|request| session.run(request))
            .unwrap_or_else(|error| json!({"error":error}));
        serde_json::to_writer(&mut output, &reply)?;
        writeln!(output)?;
        output.flush()?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("local-client: {e}");
            ExitCode::FAILURE
        }
    }
}
