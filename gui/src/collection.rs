use super::*;
use card_face::Tiles;
use gpui::{Div, Stateful, div, relative, rgba};

const PAGE_SIZE: usize = 18;

#[derive(Clone, Copy)]
pub(super) enum EditorPane {
    Catalog,
    Draft,
}

struct EditorCard {
    from: EditorPane,
    id: usize,
}

impl EditorPane {
    // Use the same element for click and drag so a cancelled drag does not open
    // the card inspector. The quantity buttons stay outside this hitbox.
    pub(super) fn details(self, id: usize, width: f32, cx: &mut Cx) -> Stateful<Div> {
        let desktop = cx.entity();
        hit(cx, Cmd::Detail(id))
            .cursor_grab()
            .on_drag(EditorCard { from: self, id }, move |card, offset, _, cx| {
                drag_preview(cx, &desktop, Some(card.id), width, offset)
            })
    }

    fn command(self, card: &EditorCard) -> Option<Cmd> {
        match (card.from, self) {
            (Self::Catalog, Self::Draft) => Some(Cmd::Add(card.id)),
            (Self::Draft, Self::Catalog) => Some(Cmd::Remove(card.id)),
            _ => None,
        }
    }

    fn panel(self, cx: &Cx) -> Div {
        let desktop = cx.entity();
        panel()
            .drag_over::<EditorCard>(move |style, card, _, cx| {
                let Some(cmd) = self.command(card) else {
                    return style;
                };
                if let Cmd::Add(i) = cmd {
                    let app = desktop.read(cx);
                    // Preview the same copy and deck limits as the + button.
                    if decks::add(app.lib.c, &mut app.draft.clone(), i).is_err() {
                        return style.border_color(rgb(skin().danger)).bg(rgb(skin().lilac));
                    }
                }
                style.border_color(rgb(skin().teal)).bg(rgb(skin().mint))
            })
            .on_drop(cx.listener(move |app, card: &EditorCard, win, cx| {
                if let Some(cmd) = self.command(card) {
                    app.dispatch(cmd, win, cx)
                }
            }))
    }
}

impl Desktop {
    fn side_name(&self, side: usize) -> &str {
        match (self.mode.human(), side) {
            (true, 0) => self.player(),
            (true, _) => "Computer",
            (_, 0) => "Computer I",
            _ => "Computer II",
        }
    }
    pub(super) fn composition(&self, deck: &Deck) -> Div {
        let counts = self.lib.index.totals(deck);
        let total: usize = counts.iter().sum();
        let mut bar = row()
            .w_full()
            .h(px(6.))
            .rounded_full()
            .overflow_hidden()
            .bg(rgb(skin().edge));
        let mut legend = row().gap(px(13.));
        for (g, count) in GROUPS.into_iter().zip(counts) {
            let color = group_color(g);
            if count > 0 {
                bar = bar.child(
                    div()
                        .h_full()
                        .w(relative(count as f32 / 60.))
                        .bg(rgb(color)),
                )
            }
            legend = legend.child(
                row()
                    .gap(px(5.))
                    .child(div().size(px(7.)).rounded_full().bg(rgb(color)))
                    .child(label(
                        format!("{}  {count}", tr(g.name())),
                        12.,
                        skin().slate,
                    )),
            );
        }
        col()
            .gap(px(8.))
            .flex_shrink_0()
            .child(bar)
            .child(legend.child(spacer()).child(bold(
                format!("{total} / 60"),
                13.,
                if total == 60 {
                    skin().teal
                } else {
                    skin().muted
                },
            )))
    }

    pub(super) fn layout_choice(&self, cx: &mut Cx) -> Div {
        row()
            .p(px(3.))
            .bg(rgb(skin().bg))
            .rounded(px(9.))
            .flex_shrink_0()
            .child(option(cx, "卡面", Cmd::Grid(true), self.grid))
            .child(option(cx, "列表", Cmd::Grid(false), !self.grid))
    }
    fn card_grid(&self, cards: &[(usize, usize)], area: f32, mode: Tiles, cx: &mut Cx) -> Div {
        let gap = 10.;
        let columns = ((area + gap) / 140.).floor().max(1.) as usize;
        let width = ((area + gap) / columns as f32 - gap).floor().min(186.);
        let mut grid = col().gap(px(gap)).flex_shrink_0().py(px(5.));
        for (row_idx, chunk) in cards.chunks(columns).enumerate() {
            let mut line = row().gap(px(gap)).flex_shrink_0();
            for (col_idx, &(i, count)) in chunk.iter().enumerate() {
                line = line.child(
                    div()
                        .id(("tile", row_idx * columns + col_idx))
                        .child(self.face(i).tile(i, width, count, mode, cx)),
                );
            }
            grid = grid.child(line);
        }
        grid
    }
    fn card_line(
        &self,
        i: usize,
        n: usize,
        editor: Option<EditorPane>,
        seat: Option<usize>,
        cx: &mut Cx,
    ) -> impl IntoElement {
        let edit = editor.is_some();
        let library = matches!(editor, Some(EditorPane::Catalog));
        let card = &self.lib.c.cards[i];
        let ix = &self.lib.index;
        let mut line = row()
            .id(("card-line", i))
            .w_full()
            .h(px(45.))
            .flex_shrink_0()
            .gap(px(6.))
            .border_b_1()
            .border_color(rgb(skin().edge))
            .hover(|s| s.bg(rgb(skin().raised)));
        let details = match editor {
            Some(pane) => pane.details(i, 90., cx),
            None => hit(cx, Cmd::Detail(i)),
        }
        .card_tip(i, cx)
        .flex()
        .items_center()
        .flex_1()
        .min_w_0()
        .h_full()
        .gap(px(10.))
        .child(self.face(i).thumbnail())
        .child(
            col()
                .flex_1()
                .child(bold(&card.name, 14., skin().ink).truncate())
                .when(edit && !library, |d| {
                    d.child(label(ix.printing(i), 11., skin().muted).truncate())
                }),
        )
        .when(library || !edit, |d| {
            d.child(label(ix.printing(i), 11., skin().muted).whitespace_nowrap())
        })
        .child(
            label(ix.subtype(i), 12., skin().muted)
                .whitespace_nowrap()
                .min_w(px(32.))
                .text_right(),
        );
        line = line.child(details);
        if !library && self.lib.c.versions(i).len() > 1 {
            line = line.child(
                button(cx, "换图", Cmd::Prints(seat, i), Tone::Selected)
                    .h(px(24.))
                    .px(px(5.)),
            );
        }
        if edit && !library {
            line = line.child(
                button(cx, "−", Cmd::Remove(i), Tone::Plain)
                    .size(px(27.))
                    .px_0(),
            );
        }
        if n > 0 || !library {
            line = line.child(
                bold(
                    if edit {
                        n.to_string()
                    } else {
                        format!("× {n}")
                    },
                    14.,
                    skin().ink,
                )
                .w(px(if edit { 22. } else { 44. }))
                .text_center(),
            );
        }
        if edit {
            line = line.child(
                button(cx, "＋", Cmd::Add(i), Tone::Selected)
                    .size(px(27.))
                    .px_0(),
            );
        }
        line
    }
    pub(super) fn deck_list(
        &self,
        deck: &Deck,
        key: String,
        area: Option<(usize, f32)>,
        cx: &mut Cx,
    ) -> impl IntoElement {
        let edit = area.is_none();
        let mut body = scroll(key).px(px(15.)).pb(px(14.));
        if deck.is_empty() {
            return body.child(
                col()
                    .py(px(46.))
                    .items_center()
                    .gap_2()
                    .child(bold("还没有卡牌", 16., skin().slate))
                    .child(label("从卡牌库拖入卡牌，或点击 ＋ 添加", 13., skin().muted)),
            );
        }
        let ix = &self.lib.index;
        let order = if edit {
            self.arrangement
        } else {
            Arrangement::Category
        };
        for decks::DeckGroup { name, cards } in ix.groups(deck, order) {
            let Some(&(first, _)) = cards.first() else {
                continue;
            };
            let accent = match order {
                Arrangement::Set => skin().teal,
                Arrangement::Element if !ix.element(first).is_empty() => element_color(name),
                _ => group_color(ix.group(first)),
            };
            let total: usize = cards.iter().map(|(_, n)| n).sum();
            body = body.child(
                row()
                    .flex_shrink_0()
                    .mt(px(11.))
                    .mb(px(3.))
                    .gap(px(8.))
                    .child(div().w(px(3.)).h(px(14.)).rounded_full().bg(rgb(accent)))
                    .child(bold(name, 13., skin().slate))
                    .child(label(
                        ui_format!("{total} 张", "{total} cards"),
                        12.,
                        skin().muted,
                    )),
            );
            if let Some((seat, space)) = area.filter(|_| self.grid) {
                body = body.child(self.card_grid(&cards, space, Tiles::Deck(seat), cx));
            } else {
                for (i, n) in cards {
                    body = body.child(self.card_line(
                        i,
                        n,
                        edit.then_some(EditorPane::Draft),
                        area.map(|(seat, _)| seat),
                        cx,
                    ));
                }
            }
        }
        body
    }

    fn deck_category(entry: &decks::DeckEntry) -> &'static str {
        if entry.custom {
            "custom"
        } else if matches!(entry.group.as_str(), "新手预组" | "示例卡组") {
            "starter"
        } else if matches!(entry.group.as_str(), "福州赛事" | "Las Vegas 赛事") {
            "tournament"
        } else {
            "subway"
        }
    }

    fn chooser(&self, side: Option<usize>, cx: &mut Cx) -> impl IntoElement {
        let (filter, active_cat) = if side.is_some() {
            (&self.picker_filter, self.picker_group)
        } else {
            (&self.filter, self.deck_group)
        };
        let q = filter.read(cx).value().trim().to_lowercase();
        let selected = side.map_or(self.draft_base, |s| {
            (!self.blind[s]).then_some(self.lib.selected[s])
        });
        let has_subway = self
            .lib
            .entries
            .iter()
            .any(|e| Self::deck_category(e) == "subway");
        let has_tournament = self
            .lib
            .entries
            .iter()
            .any(|e| Self::deck_category(e) == "tournament");
        let has_custom =
            self.lib.entries.iter().any(|e| e.custom) || !self.lib.custom_groups.is_empty();
        let mk_cmd = |cat: Option<&'static str>| {
            if side.is_some() {
                Cmd::PickerGroup(cat)
            } else {
                Cmd::DeckGroup(cat)
            }
        };
        let mut chips = row()
            .flex_shrink_0()
            .flex_wrap()
            .gap(px(4.))
            .px(px(9.))
            .pb(px(6.))
            .child(
                option(cx, "全部", mk_cmd(None), active_cat.is_none())
                    .h(px(26.))
                    .px(px(8.)),
            );
        for (show, key, title) in [
            (has_custom, "custom", "自定义"),
            (true, "starter", "新手预组"),
            (has_subway, "subway", "20.0 社区"),
            (has_tournament, "tournament", "赛事 32 强"),
        ] {
            if !show {
                continue;
            }
            chips = chips.child(
                option(cx, title, mk_cmd(Some(key)), active_cat == Some(key))
                    .h(px(26.))
                    .px(px(8.)),
            );
        }

        let mut rows = scroll(format!("picker-{side:?}-{active_cat:?}-{q}"))
            .px(px(9.))
            .pb(px(12.));
        let mut any = false;
        if let Some(s) = side
            && active_cat.is_none_or(|c| c == "tournament" || c == "subway")
            && (q.is_empty() || "随机卡组 random top 32 20.0".contains(&q))
        {
            rows = rows.child(
                option(
                    cx,
                    if self.format_key == "zh-CN-20.0" {
                        ui_format!(
                            "?   随机卡组   ·   从全部 {} 套 20.0 社区卡组抽取",
                            "?   Random deck   ·   All {} 20.0 community decks",
                            self.lib.tournament_pool().count()
                        )
                    } else {
                        ui_format!(
                            "?   随机卡组   ·   仅从 32 强抽取",
                            "?   Random deck   ·   Top 32 only"
                        )
                    },
                    Cmd::Blind(s),
                    self.blind[s],
                )
                .h(px(43.))
                .flex_shrink_0(),
            );
            any = true;
        }

        let mut groups: std::collections::BTreeMap<(u8, String), Vec<(usize, &decks::DeckEntry)>> =
            std::collections::BTreeMap::new();
        for (i, d) in self.lib.entries.iter().enumerate() {
            let cat = Self::deck_category(d);
            if active_cat.is_some_and(|want| want != cat) {
                continue;
            }
            if !q.is_empty()
                && !d.name.to_lowercase().contains(&q)
                && !d.group.to_lowercase().contains(&q)
            {
                continue;
            }
            let tier = match cat {
                "custom" if d.group != "未分组" => 0,
                "custom" => 1,
                "starter" if d.group == "新手预组" => 2,
                "starter" => 3,
                "subway" => 4,
                _ => 5,
            };
            let group_label = if d.custom && d.group == "未分组" {
                "自定义 · 未分组".to_owned()
            } else {
                d.group.clone()
            };
            groups
                .entry((tier, group_label))
                .or_default()
                .push((i, d));
        }

        // Also expose empty custom groups in Editor so users can see & delete them.
        if side.is_none() && active_cat.is_none_or(|c| c == "custom") {
            for g in &self.lib.custom_groups {
                if !q.is_empty() && !g.to_lowercase().contains(&q) {
                    continue;
                }
                groups.entry((0, g.clone())).or_default();
            }
        }

        // Put larger 20.0 archetypes near the top while keeping custom/starter/event order clean.
        let mut ordered: Vec<_> = groups.into_iter().collect();
        ordered.sort_by(|((ta, ga), la), ((tb, gb), lb)| {
            ta.cmp(tb).then_with(|| {
                if *ta == 4 {
                    lb.len().cmp(&la.len()).then_with(|| ga.cmp(gb))
                } else {
                    ga.cmp(gb)
                }
            })
        });

        for ((_, heading), items) in ordered {
            any = true;
            let custom_idx = (side.is_none() && !self.lib.is_default_group(&heading))
                .then(|| self.lib.custom_groups.iter().position(|g| g == &heading))
                .flatten();
            rows = rows.child(
                row()
                    .flex_shrink_0()
                    .items_center()
                    .px(px(9.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .gap(px(6.))
                    .child(bold(tr(&heading), 12., skin().teal).truncate())
                    .child(label(items.len().to_string(), 11., skin().muted))
                    .child(spacer())
                    .when_some(custom_idx, |r, idx| {
                        r.child(
                            button(cx, "删除", Cmd::DeleteGroup(idx), Tone::Plain)
                                .h(px(20.))
                                .px(px(5.)),
                        )
                    }),
            );
            for (i, d) in items {
                let cmd = side.map_or(Cmd::Switch(Switch::Draft(Some(i))), |s| Cmd::Choose(s, i));
                let active = Some(i) == selected;
                let front = lobby::featured(&self.lib, &d.deck, &d.name)
                    .first()
                    .copied();
                rows = rows.child(
                    hit(cx, cmd)
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .gap(px(8.))
                        .py(px(7.))
                        .px(px(6.))
                        .rounded(px(7.))
                        .when(active, |d| d.bg(rgb(skin().mint)))
                        .hover(|s| s.bg(rgb(skin().raised)))
                        .when_some(front, |row, id| {
                            row.child(self.face(id).thumbnail().id(("cover", id)).card_tip(id, cx))
                        })
                        .child(
                            bold(
                                d.name.as_str(),
                                13.,
                                if active { skin().teal } else { skin().ink },
                            )
                            .whitespace_normal()
                            .flex_1()
                            .min_w_0(),
                        )
                        .when(side.is_some(), |r| {
                            let [a, b, c] = self.lib.index.totals(&d.deck);
                            r.child(label(
                                ui_format!(
                                    "宝可梦 {a}   训练家 {b}   能量 {c}",
                                    "Pokémon {a}   Trainers {b}   Energy {c}"
                                ),
                                12.,
                                skin().muted,
                            ))
                        })
                        .when(active, |r| r.child(bold("✓", 14., skin().teal))),
                );
            }
        }
        col()
            .flex_1()
            .min_h_0()
            .child(chips)
            .child(rows.when(!any, |r| {
                r.child(label("没有匹配的卡组", 13., skin().muted).p_3())
            }))
    }

    fn browse_cards(&self, area: f32, cx: &mut Cx) -> impl IntoElement {
        let input_text = self.query.read(cx).value();
        let ids =
            self.lib
                .index
                .search_filtered(&input_text, self.group, self.element, self.subtype);
        let pages = ids.len().div_ceil(PAGE_SIZE).max(1);
        let n = self.page_no.min(pages - 1);
        let mut body = scroll(format!(
            "catalog-{n}-{:?}-{:?}-{:?}-{input_text}-{}",
            self.group, self.subtype, self.element, self.grid
        ));
        let cards = ids
            .iter()
            .skip(n * PAGE_SIZE)
            .take(PAGE_SIZE)
            .map(|&i| {
                let count = self
                    .draft
                    .get(self.lib.c.deck_key(i))
                    .copied()
                    .unwrap_or_default();
                (i, count)
            })
            .collect::<Vec<_>>();
        if self.grid {
            body = body.child(self.card_grid(&cards, area, Tiles::Catalog, cx));
        } else {
            for (i, count) in cards {
                body = body.child(self.card_line(i, count, Some(EditorPane::Catalog), None, cx));
            }
        }
        if ids.is_empty() {
            body = body.child(label("没有匹配的卡牌，请更换关键词或分类", 14., skin().muted).py_5())
        }
        let mut groups = row().gap(px(5.)).flex_shrink_0().child(option(
            cx,
            "全部",
            Cmd::Group(None),
            self.group.is_none(),
        ));
        for g in GROUPS {
            groups = groups.child(option(
                cx,
                g.name(),
                Cmd::Group(Some(g)),
                self.group == Some(g),
            ));
        }
        let mut types = row().flex_shrink_0().gap(px(4.)).flex_wrap();
        if self.group == Some(Group::Trainer) || self.group == Some(Group::Energy) {
            let fields: &[&str] = if self.group == Some(Group::Trainer) {
                &["物品", "支援者", "道具", "竞技场"]
            } else {
                &["基本能量", "特殊能量"]
            };
            for &s in fields {
                let active = self.subtype == Some(s);
                types = types.child(option(cx, s, Cmd::Type((!active).then_some(s)), active));
            }
        } else {
            types = types
                .child(option(cx, "属性", Cmd::Element(None), self.element.is_none()).px(px(7.)));
            for e in SYMBOLS {
                let active = self.element == Some(e);
                let color = element_color(e);
                types = types.child(
                    hit(cx, Cmd::Element((!active).then_some(e)))
                        // An active element and the reset button both clear the filter.
                        .id(e)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(7.))
                        .w(px(if e == "无色" { 39. } else { 29. }))
                        .h(px(29.))
                        .bg(rgb(if active { color } else { skin().bg }))
                        .hover(|s| s.bg(rgb(skin().raised)))
                        .child(bold(e, 12., if active { skin().nav } else { color })),
                );
            }
        }
        let footer = row()
            .flex_shrink_0()
            .gap(px(8.))
            .child(label(
                ui_format!("{} 个印刷版本", "{} prints", ids.len()),
                12.,
                skin().muted,
            ))
            .child(spacer())
            .child(button(cx, "上一页", Cmd::Browse(n.saturating_sub(1)), Tone::Plain).id("prev"))
            .child(label(format!("{} / {pages}", n + 1), 12., skin().slate))
            .child(
                button(
                    cx,
                    "下一页",
                    Cmd::Browse((n + 1).min(pages - 1)),
                    Tone::Plain,
                )
                .id("next"),
            );
        EditorPane::Catalog
            .panel(cx)
            .flex_1()
            .h_full()
            .gap(px(11.))
            .p(px(15.))
            .child(
                row()
                    .flex_shrink_0()
                    .child(bold("卡牌库", 17., skin().ink))
                    .child(label("拖到右侧添加", 12., skin().muted).ml(px(10.)))
                    .child(spacer())
                    .child(self.layout_choice(cx)),
            )
            .child(input(&self.query).disabled(self.modal.is_some()))
            .child(groups)
            .child(types)
            .child(body)
            .child(footer)
    }
    pub(super) fn editor(&self, width: f32, cx: &mut Cx) -> impl IntoElement {
        let draft_width = ((width - 40.) * 0.315).clamp(351., 470.);
        let area = width - 40. - 30. - 236. - draft_width - 34.;
        let left = panel()
            .h_full()
            .w(px(236.))
            .flex_shrink_0()
            .child(
                col()
                    .p(px(14.))
                    .gap(px(10.))
                    .flex_shrink_0()
                    .child(bold("我的卡组", 17., skin().ink))
                    .child(button(
                        cx,
                        "＋  新建卡组",
                        Cmd::Switch(Switch::Draft(None)),
                        Tone::Primary,
                    ))
                    .child(button(
                        cx,
                        "导入文本",
                        Cmd::OpenImport,
                        Tone::Outline,
                    ))
                    .child(
                        row()
                            .gap(px(5.))
                            .child(
                                input(&self.new_group)
                                    .disabled(self.modal.is_some())
                                    .flex_1()
                                    .min_w_0(),
                            )
                            .child(
                                button(cx, "新建", Cmd::CreateGroup, Tone::Selected)
                                    .h(px(30.))
                                    .px(px(8.)),
                            ),
                    )
                    .child(input(&self.filter).disabled(self.modal.is_some())),
            )
            .child(self.chooser(None, cx));
        let is_custom_draft = self
            .draft_base
            .and_then(|i| self.lib.entries.get(i))
            .is_some_and(|e| e.custom);
        let valid = decks::validate(self.lib.c, &self.draft);
        let dirty = self.dirty(cx);
        let mut footer = col()
            .px(px(16.))
            .py(px(12.))
            .gap(px(8.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(skin().edge));
        if !dirty && self.draft_base.is_some() {
            let actions = if self.mode == Mode::Pair {
                row().child(button(cx, "设为联机卡组", Cmd::UseDraft(0), Tone::Selected).flex_1())
            } else {
                row()
                    .gap(px(9.))
                    .child(button(cx, "设为左侧卡组", Cmd::UseDraft(0), Tone::Selected).flex_1())
                    .child(button(cx, "设为右侧卡组", Cmd::UseDraft(1), Tone::Selected).flex_1())
            };
            footer = footer.child(actions);
        } else {
            footer = footer.child(label(
                i18n::event(valid.as_ref().err().map_or("符合标准赛制", String::as_str)),
                13.,
                if valid.is_ok() {
                    skin().teal
                } else {
                    skin().muted
                },
            ));
        }
        let mut arrangement = row().gap(px(6.)).child(label("分组", 12., skin().muted));
        for (key, title) in [
            (Arrangement::Category, "类别"),
            (Arrangement::Element, "属性"),
            (Arrangement::Set, "系列"),
        ] {
            arrangement = arrangement
                .child(option(cx, title, Cmd::Arrange(key), self.arrangement == key).h(px(27.)));
        }
        let draft = EditorPane::Draft
            .panel(cx)
            .h_full()
            .w(px(draft_width))
            .flex_shrink_0()
            .child(
                col()
                    .p(px(15.))
                    .gap(px(11.))
                    .border_b_1()
                    .border_color(rgb(skin().edge))
                    .flex_shrink_0()
                    .child(
                        row()
                            .child(bold("当前卡组", 17., skin().ink))
                            .child(label("拖回卡牌库移除", 12., skin().muted).ml(px(10.)))
                            .child(spacer())
                            .when(dirty, |d| {
                                d.child(label("未保存", 12., skin().muted).mr_2())
                            })
                            .child(button(cx, "保存", Cmd::Save, Tone::Primary)),
                    )
                    .child(input(&self.name).disabled(self.modal.is_some()))
                    .when(is_custom_draft, |d| {
                        let current_group = self
                            .draft_base
                            .and_then(|i| self.lib.entries.get(i))
                            .map(|e| e.group.as_str())
                            .unwrap_or("未分组");
                        let mut chips = row().flex_wrap().gap(px(4.)).child(
                            option(
                                cx,
                                "未分组",
                                Cmd::SetDeckGroupTo(None),
                                current_group == "未分组",
                            )
                            .h(px(24.))
                            .px(px(7.)),
                        );
                        for (idx, g) in self.lib.custom_groups.iter().enumerate() {
                            chips = chips.child(
                                option(
                                    cx,
                                    g.clone(),
                                    Cmd::SetDeckGroupTo(Some(idx)),
                                    current_group == g,
                                )
                                .h(px(24.))
                                .px(px(7.)),
                            );
                        }
                        d.child(
                            col()
                                .gap(px(5.))
                                .child(
                                    row()
                                        .gap(px(6.))
                                        .child(
                                            input(&self.custom_group)
                                                .disabled(self.modal.is_some())
                                                .flex_1()
                                                .min_w_0(),
                                        )
                                        .child(button(cx, "设置分组", Cmd::SetDeckGroup, Tone::Outline)),
                                )
                                .child(chips),
                        )
                    })
                    .child(self.composition(&self.draft))
                    .child(arrangement),
            )
            .child(self.deck_list(
                &self.draft,
                format!("draft-{:?}-{:?}", self.draft_base, self.arrangement),
                None,
                cx,
            ))
            .child(footer);
        row()
            .flex_1()
            .min_h_0()
            .gap(px(15.))
            .p(px(20.))
            .child(left)
            .child(self.browse_cards(area, cx))
            .child(draft)
    }

    fn import_deck_panel(&self, cx: &mut Cx) -> Div {
        let preview = self.import_preview.as_ref();
        let mut status = col().gap_1().flex_shrink_0();
        if let Some(res) = preview {
            status = status.child(bold(
                ui_format!(
                    "已识别 {} / 60 张{}",
                    "Recognized {} / 60 cards{}",
                    res.total,
                    if res.missing.is_empty() {
                        ""
                    } else {
                        " · 存在未匹配行"
                    }
                ),
                13.,
                if res.missing.is_empty() && res.total == 60 {
                    skin().teal
                } else {
                    skin().gold
                },
            ));
            if !res.missing.is_empty() {
                status = status.child(
                    label(
                        format!("未匹配：{}", res.missing.join("  |  ")),
                        12.,
                        skin().danger,
                    )
                    .whitespace_normal(),
                );
            }
            if !res.warnings.is_empty() {
                status = status.child(
                    label(
                        format!("提示：{}", res.warnings.join("  |  ")),
                        12.,
                        skin().gold,
                    )
                    .whitespace_normal(),
                );
            }
        } else {
            status = status.child(label(
                "支持 PTCGL / Limitless 文本格式（例如：4 Dreepy ASC 158，或 2 Psychic Energy SVE 5），自动匹配当前卡池。",
                12.,
                skin().muted,
            ).whitespace_normal());
        }
        col()
            .flex_1()
            .px_5()
            .pb_5()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_h(px(260.))
                    .child(
                        gpui_component::input::Textarea::new(&self.import_text)
                            .h(px(320.)),
                    ),
            )
            .child(status)
            .child(
                row()
                    .gap_2()
                    .flex_shrink_0()
                    .child(button(cx, "粘贴剪贴板", Cmd::ImportPaste, Tone::Dark))
                    .child(spacer())
                    .child(button(cx, "取消", Cmd::Close, Tone::Plain))
                    .child(button(cx, "解析并导入", Cmd::ImportApply, Tone::Primary)),
            )
    }

    pub(super) fn overlay(&self, modal: &Modal, win: &Window, cx: &mut Cx) -> impl IntoElement {
        let is_zone = matches!(
            modal,
            Modal::Cards(..) | Modal::Prints(..) | Modal::Preview(_)
        );
        let versions = match modal {
            Modal::Prints(_, id) => self.lib.c.versions(*id).len(),
            _ => 0,
        };
        let zone_width = if matches!(modal, Modal::Preview(_) | Modal::Cards(..)) {
            (f32::from(win.viewport_size().width) - 72.).min(1200.)
        } else if versions == 2 {
            456.
        } else {
            660.
        };
        let height = if matches!(modal, Modal::Preferences) {
            590.
        } else if matches!(modal, Modal::Preview(_)) {
            920.
        } else if matches!(modal, Modal::Cards(..)) {
            820.
        } else if (1..=3).contains(&versions) {
            434.
        } else {
            640.
        };
        let (title, body, large) = match modal {
            Modal::Preferences => (
                "设置".to_owned(),
                self.preferences(win, cx).into_any_element(),
                true,
            ),
            Modal::ImportDeck => (
                "导入文本卡组".to_owned(),
                self.import_deck_panel(cx).into_any_element(),
                true,
            ),
            Modal::Toss {
                heads,
                called,
                winner,
                start,
            } => return self.toss_screen(*heads, *called, *winner, *start, win, cx),
            Modal::Gallery(i) => self.gallery_detail(*i, win, cx),
            Modal::Opening => (
                "开局判定".to_owned(),
                self.opening_choice(cx).into_any_element(),
                false,
            ),
            Modal::Result(start) => return self.result_screen(*start, win, cx),
            Modal::Pairing => (
                "Player VS Player".to_owned(),
                self.pair_status(cx).into_any_element(),
                false,
            ),
            Modal::Prints(side, from) => (
                ui_format!(
                    "选择卡图  ·  {}",
                    "Prints  ·  {}",
                    self.lib.c.cards[*from].name
                ),
                self.print_picker(*side, *from, cx).into_any_element(),
                true,
            ),
            Modal::Settings(side) => (
                ui_format!("{} · 选择策略", "{} · Strategy", self.side_name(*side)),
                self.strategies(*side, cx).into_any_element(),
                false,
            ),
            Modal::Preview(side) => {
                let id = self.lib.selected[*side];
                let deck = &self.lib.lineups[*side];
                (
                    format!(
                        "{}  ·  {}",
                        self.side_name(*side),
                        self.lib.entries[id].name
                    ),
                    col()
                        .flex_1()
                        .child(
                            row()
                                .px_4()
                                .gap_5()
                                .pb_2()
                                .flex_shrink_0()
                                .child(self.composition(deck).flex_1())
                                .child(self.layout_choice(cx)),
                        )
                        .child(self.deck_list(
                            deck,
                            format!("lineup-{side}-{id}-{}", self.grid),
                            Some((*side, zone_width - 36.)),
                            cx,
                        ))
                        .into_any_element(),
                    true,
                )
            }
            Modal::Pick(side) => (
                ui_format!(
                    "选择卡组  ·  {}",
                    "Choose deck  ·  {}",
                    self.side_name(*side)
                ),
                col()
                    .flex_1()
                    .child(div().px_5().pb_2().child(input(&self.picker_filter)))
                    .child(self.chooser(Some(*side), cx))
                    .into_any_element(),
                true,
            ),
            Modal::Detail(i, parent, text) => {
                return self.face(*i).zoom(win, parent.is_some(), *text, cx);
            }
            Modal::Cards(name, groups) => {
                let mut items = scroll("visible-cards").px_5().pb_4();
                if groups.is_empty() {
                    items = items.child(label("这里还没有卡牌", 14., skin().muted));
                }
                for (index, (heading, cards)) in groups.iter().enumerate() {
                    let mut section = col().id(("section", index)).flex_shrink_0();
                    if !heading.is_empty() {
                        section =
                            section.child(bold(i18n::event(heading), 13., skin().teal).py_2());
                    }
                    let numbered = cards
                        .iter()
                        .enumerate()
                        .map(|(n, &i)| (i, n + 1))
                        .collect::<Vec<_>>();
                    section =
                        section.child(self.card_grid(&numbered, zone_width - 46., Tiles::Zone, cx));
                    items = items.child(section);
                }
                (i18n::event(name), items.into_any_element(), true)
            }
            Modal::Drop { frame, actions } => (
                "选择操作".to_string(),
                self.drop_actions(*frame, actions, cx).into_any_element(),
                false,
            ),
            Modal::Confirm(what) => {
                let target;
                let (title, detail, yes) = match what {
                    Confirmation::Discard(_) => (
                        "放弃未保存的更改？",
                        "切换后，当前卡组的草稿将被替换。",
                        "放弃更改",
                    ),
                    Confirmation::Leave
                        if self.session.as_ref().is_some_and(Session::is_replay) =>
                    {
                        (
                            "回到记录列表？",
                            "关闭回放不会删除已保存的记录。",
                            "返回记录",
                        )
                    }
                    Confirmation::Leave
                        if self.session.as_ref().is_some_and(|s| {
                            s.recorded && (s.ended() || self.mode != Mode::Pair)
                        }) =>
                    {
                        (
                            "返回对战中心？",
                            "已保存的对战记录会保留，可以稍后回放。",
                            "返回",
                        )
                    }
                    Confirmation::Leave if self.mode == Mode::Pair && self.connection.is_some() => {
                        (
                            "离开联机对局？",
                            "离开后无法恢复连接。若尚未分出胜负，建议先认输，让本局以完整结果保存。",
                            "离开",
                        )
                    }
                    Confirmation::Leave => (
                        "离开对局？",
                        "已关闭自动保存，本局离开后将无法回放。",
                        "离开",
                    ),
                    Confirmation::Concede => (
                        "确认认输？",
                        "认输后将结束本局，仍可回看已发生的动作。",
                        "确认认输",
                    ),
                    Confirmation::Replace(index) => {
                        target = ui_format!(
                            "保存后将替换自定义卡组「{}」。",
                            "Saving will replace the custom deck “{}”.",
                            self.lib.entries[*index].name
                        );
                        ("覆盖同名卡组？", target.as_str(), "确认覆盖")
                    }
                };
                (
                    title.to_owned(),
                    col()
                        .px_6()
                        .pb_5()
                        .gap_5()
                        .child(label(detail, 14., skin().slate).whitespace_normal())
                        .child(
                            row()
                                .justify_end()
                                .gap_2()
                                .child(button(cx, "取消", Cmd::Close, Tone::Outline).id("cancel"))
                                .child(button(cx, yes, Cmd::Confirm(*what), Tone::Red)),
                        )
                        .into_any_element(),
                    false,
                )
            }
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x03091bcc))
            .flex()
            .items_center()
            .justify_center()
            .child(
                panel()
                    .id("modal")
                    .shadow_lg()
                    .w(px(if matches!(modal, Modal::Opening) {
                        500.
                    } else if matches!(modal, Modal::Preferences) {
                        864.
                    } else if matches!(modal, Modal::Pairing) {
                        548.
                    } else if is_zone {
                        zone_width
                    } else if large {
                        555.
                    } else {
                        418.
                    }))
                    .when(large, |d| {
                        d.h(px((f32::from(win.viewport_size().height) - 90.).min(height)))
                    })
                    .child(
                        row()
                            .px_5()
                            .py_4()
                            .gap_2()
                            .flex_shrink_0()
                            .child(bold(title, 18., skin().ink).truncate().flex_1())
                            .child(button(
                                cx,
                                if matches!(modal, Modal::Pairing) {
                                    "取消连接"
                                } else if matches!(modal, Modal::Prints(Some(_), _)) {
                                    "返回牌表"
                                } else {
                                    "关闭"
                                },
                                Cmd::Close,
                                Tone::Plain,
                            )),
                    )
                    .child(body),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Cmd, EditorCard, EditorPane::*};

    #[test]
    fn dragging_between_editor_panes_uses_the_exact_card_and_ignores_same_pane_drops() {
        let catalog = EditorCard {
            from: Catalog,
            id: 23,
        };
        let draft = EditorCard {
            from: Draft,
            id: 47,
        };
        assert!(matches!(Draft.command(&catalog), Some(Cmd::Add(23))));
        assert!(matches!(Catalog.command(&draft), Some(Cmd::Remove(47))));
        assert!(Catalog.command(&catalog).is_none());
        assert!(Draft.command(&draft).is_none());
    }
}
