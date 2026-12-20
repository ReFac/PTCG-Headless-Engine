//! Top-layer full-card overlay for card selection, deck searches/looks, and reveals.
//! Reading only the current and immediately previous visible observations keeps
//! replays, network games, and hidden information strictly isolated.
use super::*;
use gpui::{BoxShadow, Div, Stateful, div, rgba};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const OVERLAY_GAP: f32 = 14.;
const OVERLAY_PADDING: f32 = 22.;
const MAX_OVERLAY_WIDTH: f32 = 1260.;
const MAX_OVERLAY_HEIGHT: f32 = 820.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CardChoice {
    pub action: usize,
    pub card: usize,
    pub count: usize,
    pub caption: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CardSection {
    pub heading: String,
    /// `(card_id, count_or_position)`
    pub cards: Vec<(usize, usize)>,
    pub is_deck_remainder: bool,
    pub show_counts: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OverlayPlan {
    pub title: String,
    pub subtitle: Option<String>,
    pub interactive: bool,
    pub is_reveal: bool,
    pub choices: Vec<CardChoice>,
    pub sections: Vec<CardSection>,
    pub footer_actions: Vec<usize>,
}

fn count_map(cards: &[usize]) -> BTreeMap<usize, usize> {
    let mut map = BTreeMap::new();
    for &id in cards {
        *map.entry(id).or_insert(0) += 1;
    }
    map
}

fn grouped_pairs(cards: &[usize]) -> Vec<(usize, usize)> {
    count_map(cards).into_iter().collect()
}

fn concise_caption(raw: &str, card_name: &str) -> String {
    let label = i18n::event(raw);
    if let Some((_, dest)) = label.split_once(" → ") {
        return format!("→ {}", dest.trim());
    }
    if let Some((_, mult)) = label.split_once(" × ") {
        return format!("× {}", mult.trim());
    }
    if let Some(rest) = label.strip_prefix("选择 ") {
        let trimmed = rest.trim();
        if trimmed == card_name {
            return tr("点击选择").into();
        }
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    if label.trim() == card_name {
        return tr("点击选择").into();
    }
    label
}

fn prize_pairs(board: &Value) -> Vec<(usize, usize)> {
    list(&board["face_up_prizes"])
        .iter()
        .map(|entry| (num(&entry[0]), num(&entry[1])))
        .collect()
}

fn reveal_sections(before: Option<&Value>, after: &Value) -> Vec<CardSection> {
    let Some(before) = before else {
        return Vec::new();
    };
    let viewer = num(&after["viewer"]).min(1);
    let mut out = Vec::new();
    for seat in 0..2 {
        let own = seat == viewer;
        let old_b = &before["boards"][seat];
        let new_b = &after["boards"][seat];

        let old_rev = list(&old_b["reveals"]);
        let new_rev = list(&new_b["reveals"]);
        if new_rev.len() > old_rev.len() {
            for hand in &new_rev[old_rev.len()..] {
                let cards: Vec<_> = ids(hand)
                    .into_iter()
                    .enumerate()
                    .map(|(i, id)| (id, i + 1))
                    .collect();
                if !cards.is_empty() {
                    out.push(CardSection {
                        heading: if own {
                            "向对手展示的手牌（无基础重抽）"
                        } else {
                            "对手展示的手牌（无基础重抽）"
                        }
                        .into(),
                        cards,
                        is_deck_remainder: false,
                        show_counts: false,
                    });
                }
            }
        }

        for (key, own_heading, foe_heading) in [
            (
                "judge_reveal",
                "向对手展示的卡牌（裁判重抽）",
                "对手展示的卡牌（裁判重抽）",
            ),
            ("public_picks", "向对手展示的检索卡牌", "对手展示的检索卡牌"),
            (
                "revealed_returns",
                "向对手展示并返回牌库的卡牌",
                "对手展示并返回牌库的卡牌",
            ),
        ] {
            let old_ids = ids(&old_b[key]);
            let new_ids = ids(&new_b[key]);
            if new_ids.len() > old_ids.len() {
                let delta: Vec<_> = new_ids[old_ids.len()..]
                    .iter()
                    .enumerate()
                    .map(|(i, &id)| (id, i + 1))
                    .collect();
                if !delta.is_empty() {
                    out.push(CardSection {
                        heading: if own { own_heading } else { foe_heading }.into(),
                        cards: delta,
                        is_deck_remainder: false,
                        show_counts: false,
                    });
                }
            }
        }

        let old_top = ids(&old_b["revealed_top"]);
        let new_top = ids(&new_b["revealed_top"]);
        if !new_top.is_empty() && new_top != old_top {
            out.push(CardSection {
                heading: if own {
                    "公开的我方牌库顶"
                } else {
                    "公开的对手牌库顶"
                }
                .into(),
                cards: new_top
                    .into_iter()
                    .enumerate()
                    .map(|(i, id)| (id, i + 1))
                    .collect(),
                is_deck_remainder: false,
                show_counts: false,
            });
        }

        let old_prizes: BTreeSet<_> = prize_pairs(old_b).into_iter().collect();
        let new_prizes: Vec<_> = prize_pairs(new_b)
            .into_iter()
            .filter(|entry| !old_prizes.contains(entry))
            .collect();
        if !new_prizes.is_empty() {
            out.push(CardSection {
                heading: if own {
                    "公开的我方奖赏卡"
                } else {
                    "公开的对手奖赏卡"
                }
                .into(),
                cards: new_prizes
                    .into_iter()
                    .map(|(slot, id)| (id, slot + 1))
                    .collect(),
                is_deck_remainder: false,
                show_counts: false,
            });
        }
    }
    out
}

/// Remove the minimum number of matching card IDs from `pool`, preserving order.
fn remainder_indexed(
    pool: &[usize],
    selected_counts: &BTreeMap<usize, usize>,
) -> Vec<(usize, usize)> {
    let mut skip = selected_counts.clone();
    let mut out = Vec::new();
    for (pos, &id) in pool.iter().enumerate() {
        if let Some(left) = skip.get_mut(&id)
            && *left > 0
        {
            *left -= 1;
            continue;
        }
        out.push((id, pos + 1));
    }
    out
}

pub(super) fn build_plan(
    catalog: &Catalog,
    before: Option<&Value>,
    frame: &cardlab::client::Frame,
    routes: &[cardlab::client::Route],
    human_turn: bool,
    allow_auto_reveal: bool,
) -> Option<OverlayPlan> {
    let v = &frame.view;
    let visible_top = ids(&v["visible_top"]);
    let inspected_hand = ids(&v["inspected_hand"]);
    let searchable = ids(&v["searchable"]);
    let is_search_phase = read(&v["phase"]) == "search";
    let reveals = if allow_auto_reveal {
        reveal_sections(before, v)
    } else {
        Vec::new()
    };

    if human_turn {
        let mut seen_pairs = BTreeSet::new();
        let mut choice_actions = BTreeSet::new();
        let mut raw_choices = Vec::new();
        for route in routes {
            if let Source::Choice { action, card } = route.source
                && action < frame.labels.len()
                && seen_pairs.insert((action, card))
            {
                choice_actions.insert(action);
                raw_choices.push((action, card));
            }
        }
        raw_choices.sort_by_key(|&(action, _)| action);

        let has_view_zone = !visible_top.is_empty()
            || !inspected_hand.is_empty()
            || !searchable.is_empty()
            || is_search_phase;

        if !raw_choices.is_empty() || has_view_zone {
            let pool = if !searchable.is_empty() {
                &searchable
            } else if !visible_top.is_empty() {
                &visible_top
            } else if !inspected_hand.is_empty() {
                &inspected_hand
            } else {
                &[][..]
            };
            let pool_counts = count_map(pool);
            let mut per_card_actions: BTreeMap<usize, usize> = BTreeMap::new();
            for &(_, card) in &raw_choices {
                *per_card_actions.entry(card).or_insert(0) += 1;
            }
            let choices: Vec<CardChoice> = raw_choices
                .into_iter()
                .map(|(action, card)| {
                    let card_name = catalog
                        .cards
                        .get(card)
                        .map(|c| c.name.as_str())
                        .unwrap_or("");
                    let raw_label = &frame.labels[action];
                    let caption = if per_card_actions.get(&card).copied().unwrap_or(0) > 1 {
                        concise_caption(raw_label, card_name)
                    } else {
                        let concise = concise_caption(raw_label, card_name);
                        if concise.starts_with("→ ") || concise.starts_with("× ") {
                            concise
                        } else {
                            tr("点击选择").into()
                        }
                    };
                    CardChoice {
                        action,
                        card,
                        count: pool_counts.get(&card).copied().unwrap_or(1).max(1),
                        caption,
                    }
                })
                .collect();

            let mut sections = Vec::new();
            let chosen_ids: BTreeSet<usize> = choices.iter().map(|c| c.card).collect();
            let chosen_counts = count_map(&choices.iter().map(|c| c.card).collect::<Vec<_>>());
            if !searchable.is_empty() {
                let others: Vec<_> = grouped_pairs(&searchable)
                    .into_iter()
                    .filter(|(id, _)| !chosen_ids.contains(id))
                    .collect();
                if !others.is_empty() {
                    sections.push(CardSection {
                        heading: if choices.is_empty() {
                            "牌库中的卡牌"
                        } else {
                            "牌库中其他卡牌（不可选）"
                        }
                        .into(),
                        cards: others,
                        is_deck_remainder: !choices.is_empty() || is_search_phase,
                        show_counts: true,
                    });
                }
            } else if !visible_top.is_empty() {
                if choices.is_empty() {
                    sections.push(CardSection {
                        heading: "查看的卡牌".into(),
                        cards: visible_top
                            .iter()
                            .enumerate()
                            .map(|(i, &id)| (id, i + 1))
                            .collect(),
                        is_deck_remainder: false,
                        show_counts: false,
                    });
                } else {
                    let rest = remainder_indexed(&visible_top, &chosen_counts);
                    if !rest.is_empty() {
                        sections.push(CardSection {
                            heading: "其余查看的卡牌（不可选）".into(),
                            cards: rest,
                            is_deck_remainder: true,
                            show_counts: false,
                        });
                    }
                }
            } else if !inspected_hand.is_empty() {
                if choices.is_empty() {
                    sections.push(CardSection {
                        heading: "检视的手牌".into(),
                        cards: inspected_hand
                            .iter()
                            .enumerate()
                            .map(|(i, &id)| (id, i + 1))
                            .collect(),
                        is_deck_remainder: false,
                        show_counts: false,
                    });
                } else {
                    let rest = remainder_indexed(&inspected_hand, &chosen_counts);
                    if !rest.is_empty() {
                        sections.push(CardSection {
                            heading: "其余手牌（不可选）".into(),
                            cards: rest,
                            is_deck_remainder: true,
                            show_counts: false,
                        });
                    }
                }
            }
            sections.extend(reveals);

            let footer_actions: Vec<usize> = (0..frame.labels.len())
                .filter(|i| !choice_actions.contains(i))
                .collect();

            let title = if !searchable.is_empty() || is_search_phase {
                "检索牌库"
            } else if !inspected_hand.is_empty() {
                "检视手牌"
            } else if !visible_top.is_empty() {
                "查看卡牌"
            } else {
                "选择卡牌"
            }
            .to_owned();
            let subtitle = if !choices.is_empty() {
                Some("点击完整卡牌即可选择  ·  点「放大」查看细节".into())
            } else if !visible_top.is_empty() || !inspected_hand.is_empty() {
                Some("查看完成后点击下方按钮继续".into())
            } else {
                Some("当前牌库中没有符合条件的卡牌".into())
            };

            return Some(OverlayPlan {
                title,
                subtitle,
                interactive: true,
                is_reveal: false,
                choices,
                sections,
                footer_actions,
            });
        }
    }

    if !reveals.is_empty() {
        let title = if reveals.len() == 1 {
            reveals[0].heading.clone()
        } else {
            "展示卡牌".into()
        };
        return Some(OverlayPlan {
            title,
            subtitle: Some("点击卡牌放大查看  ·  点击空白处或「继续」关闭".into()),
            interactive: false,
            is_reveal: true,
            choices: Vec::new(),
            sections: reveals,
            footer_actions: Vec::new(),
        });
    }

    None
}

fn card_width(inner_w: f32, max_h: f32, single_row_count: usize, many_cards: bool) -> f32 {
    let min_w = if many_cards { 132. } else { 150. };
    let max_w = if single_row_count <= 5 { 204. } else { 176. };
    let count = single_row_count.max(1);
    let fit_one_row = (inner_w - OVERLAY_GAP * (count - 1) as f32) / count as f32;
    let height_limit = (max_h * CARD_RATIO).max(min_w);
    if count <= 6 {
        fit_one_row.clamp(min_w, max_w).min(height_limit)
    } else {
        let cols = ((inner_w + OVERLAY_GAP) / 160.).floor().max(1.) as usize;
        ((inner_w - OVERLAY_GAP * (cols - 1) as f32) / cols as f32)
            .clamp(min_w, 174.)
            .min(height_limit)
    }
}

impl Desktop {
    pub(super) fn choice_overlay_plan(&self) -> Option<OverlayPlan> {
        if self.page != Page::Match {
            return None;
        }
        let s = self.session.as_ref()?;
        if !self.mode.human() {
            return None;
        }
        let before = s.previous_frame().map(|f| &f.view);
        let allow_reveal = !s.is_replay() && s.live();
        build_plan(
            self.lib.c,
            before,
            s.frame(),
            s.routes(),
            s.human_turn(),
            allow_reveal,
        )
    }

    pub(crate) fn choice_overlay_blocks_playback(&self) -> bool {
        let Some(s) = self.session.as_ref() else {
            return false;
        };
        self.mode == Mode::Human
            && !s.is_replay()
            && self.overlay_dismissed_frame != Some(s.cursor())
            && self
                .choice_overlay_plan()
                .is_some_and(|plan| plan.is_reveal)
    }

    fn selectable_card(
        &self,
        frame: usize,
        choice: &CardChoice,
        width: f32,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let id = choice.card;
        let face = self.face(id);
        let mut card_wrap = col()
            .id(("choice-card", choice.action))
            .w(px(width + 6.))
            .flex_shrink_0()
            .gap(px(5.))
            .p(px(3.))
            .rounded(px(12.))
            .border_2()
            .border_color(rgb(USABLE_COLOR))
            .bg(rgba(0x0b2c2a99))
            .shadow(vec![
                BoxShadow::new(px(0.), px(0.), rgba(0x2ee89e66).into())
                    .blur_radius(px(12.))
                    .spread_radius(px(1.)),
            ]);
        let pick = hit(cx, Cmd::Act(frame, choice.action))
            .id(("choice-pick", choice.action))
            .card_tip(id, cx)
            .relative()
            .rounded(px(9.))
            .overflow_hidden()
            .cursor_pointer()
            .hover(|h| h.opacity(0.88))
            .child(face.showcase(width))
            .when(choice.count > 1, |d| {
                d.child(
                    bold(format!("×{}", choice.count), 12., skin().nav)
                        .absolute()
                        .top(px(6.))
                        .right(px(6.))
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(6.))
                        .bg(rgb(USABLE_COLOR)),
                )
            });
        let footer = row()
            .gap(px(4.))
            .px(px(2.))
            .items_center()
            .child(
                hit(cx, Cmd::Act(frame, choice.action))
                    .id(("choice-btn", choice.action))
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(6.))
                    .rounded(px(7.))
                    .bg(rgb(USABLE_COLOR))
                    .hover(|h| h.bg(rgb(0x52f5b4)))
                    .child(
                        bold(choice.caption.as_str(), 12., skin().nav)
                            .truncate()
                            .whitespace_nowrap(),
                    ),
            )
            .child(
                hit(cx, Cmd::Detail(id))
                    .id(("choice-zoom", choice.action))
                    .h(px(28.))
                    .px(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(7.))
                    .bg(rgb(skin().raised))
                    .border_1()
                    .border_color(rgb(skin().edge))
                    .hover(|h| h.border_color(rgb(skin().gold)))
                    .child(bold("放大", 11., skin().ink).whitespace_nowrap()),
            );
        card_wrap = card_wrap.child(pick).child(footer);
        card_wrap
    }

    fn static_card(
        &self,
        key: usize,
        id: usize,
        badge_num: usize,
        width: f32,
        sec: &CardSection,
        cx: &mut Cx,
    ) -> Div {
        let is_deck_remainder = sec.is_deck_remainder;
        let show_counts = sec.show_counts;
        let face = self.face(id);
        let border = if is_deck_remainder {
            UNUSABLE_COLOR
        } else {
            skin().teal
        };
        let badge_text = if show_counts {
            format!("×{badge_num}")
        } else {
            format!("#{badge_num}")
        };
        let card_body = hit(cx, Cmd::Detail(id))
            .id(("overlay-static", key))
            .card_tip(id, cx)
            .relative()
            .rounded(px(9.))
            .overflow_hidden()
            .cursor_pointer()
            .when(is_deck_remainder, |d| d.opacity(0.68))
            .hover(|h| h.opacity(0.92))
            .child(face.showcase(width))
            .when(is_deck_remainder, |d| {
                d.child(div().absolute().inset_0().bg(rgba(0x3a0f183a)))
            })
            .when(badge_num > 1 || !show_counts, |d| {
                d.child(
                    bold(badge_text, 12., WHITE)
                        .absolute()
                        .top(px(6.))
                        .right(px(6.))
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(6.))
                        .bg(rgba(0x071128d8)),
                )
            });
        let foot = row()
            .h(px(24.))
            .px(px(6.))
            .justify_between()
            .items_center()
            .rounded(px(6.))
            .bg(if is_deck_remainder {
                rgba(0x4c1d28cc)
            } else {
                rgba(0x13304dcc)
            })
            .child(
                bold(
                    if is_deck_remainder {
                        "不可选"
                    } else {
                        "点击放大"
                    },
                    11.,
                    if is_deck_remainder {
                        0xffa6b2
                    } else {
                        skin().slate
                    },
                )
                .whitespace_nowrap(),
            )
            .when(show_counts && badge_num > 0, |d| {
                d.child(label(format!("×{badge_num}"), 11., skin().ink))
            });
        col()
            .w(px(width + 6.))
            .flex_shrink_0()
            .gap(px(4.))
            .p(px(3.))
            .rounded(px(12.))
            .border_2()
            .border_color(if is_deck_remainder {
                rgba(0xf05c6eaa)
            } else {
                rgba(border << 8 | 0xb0)
            })
            .bg(if is_deck_remainder {
                rgba(0x2c101988)
            } else {
                rgba(0x0f2544aa)
            })
            .child(card_body)
            .child(foot)
    }

    pub(crate) fn choice_overlay(&self, win: &Window, cx: &mut Cx) -> Option<Stateful<Div>> {
        let s = self.session.as_ref()?;
        if matches!(self.modal, Some(Modal::Toss { .. } | Modal::Result(_)))
            || self.overlay_dismissed_frame == Some(s.cursor())
        {
            return None;
        }
        let plan = self.choice_overlay_plan()?;
        let frame = s.cursor();
        let labels = &s.frame().labels;
        let vp = win.viewport_size();
        let vp_w = f32::from(vp.width);
        let vp_h = f32::from(vp.height);
        let panel_w = (vp_w - 56.).clamp(640., MAX_OVERLAY_WIDTH);
        let max_panel_h = (vp_h - 84.).clamp(480., MAX_OVERLAY_HEIGHT);
        let inner_w = panel_w - 2. * OVERLAY_PADDING;
        let max_card_h = (max_panel_h - 195.).max(220.);

        let total_cards = plan.choices.len()
            + plan
                .sections
                .iter()
                .map(|sec| sec.cards.len())
                .sum::<usize>();
        let mut content_h = 0_f32;
        let mut body = scroll(format!("choice-overlay-{frame}"))
            .px(px(OVERLAY_PADDING))
            .pt(px(14.))
            .pb(px(14.))
            .gap(px(16.));

        if !plan.choices.is_empty() {
            let cw = card_width(inner_w, max_card_h, plan.choices.len(), total_cards > 12);
            let cols = ((inner_w + OVERLAY_GAP) / (cw + 6. + OVERLAY_GAP))
                .floor()
                .max(1.) as usize;
            let rows = plan.choices.len().div_ceil(cols);
            content_h += 32.
                + rows as f32 * (cw / CARD_RATIO + 43.)
                + rows.saturating_sub(1) as f32 * OVERLAY_GAP;
            let mut section = col().flex_shrink_0().gap(px(10.)).child(
                row()
                    .gap(px(8.))
                    .child(div().size(px(9.)).rounded_full().bg(rgb(USABLE_COLOR)))
                    .child(bold(
                        ui_format!(
                            "可选卡牌（{} 项）",
                            "Selectable cards ({})",
                            plan.choices.len()
                        ),
                        14.,
                        USABLE_COLOR,
                    )),
            );
            for row_items in plan.choices.chunks(cols) {
                let mut line = row()
                    .w_full()
                    .flex_shrink_0()
                    .justify_center()
                    .gap(px(OVERLAY_GAP));
                for item in row_items {
                    line = line.child(self.selectable_card(frame, item, cw, cx));
                }
                section = section.child(line);
            }
            body = body.child(section);
        }

        let mut static_key = 0usize;
        for sec in &plan.sections {
            let show_heading =
                plan.sections.len() > 1 || !plan.choices.is_empty() || sec.is_deck_remainder;
            let cw = card_width(
                inner_w,
                max_card_h,
                sec.cards.len(),
                sec.cards.len() > 8 || total_cards > 12,
            );
            let cols = ((inner_w + OVERLAY_GAP) / (cw + 6. + OVERLAY_GAP))
                .floor()
                .max(1.) as usize;
            let rows = sec.cards.len().div_ceil(cols);
            if content_h > 0. {
                content_h += 16.;
            }
            content_h += if show_heading { 32. } else { 0. }
                + rows as f32 * (cw / CARD_RATIO + 38.)
                + rows.saturating_sub(1) as f32 * OVERLAY_GAP;
            let mut section = col().flex_shrink_0().gap(px(10.));
            if show_heading {
                let accent = if sec.is_deck_remainder {
                    UNUSABLE_COLOR
                } else {
                    skin().teal
                };
                section = section.child(
                    row()
                        .gap(px(8.))
                        .child(div().size(px(9.)).rounded_full().bg(rgb(accent)))
                        .child(bold(i18n::event(&sec.heading), 14., accent)),
                );
            }
            for chunk in sec.cards.chunks(cols) {
                let mut line = row()
                    .w_full()
                    .flex_shrink_0()
                    .justify_center()
                    .gap(px(OVERLAY_GAP));
                for &(id, badge_num) in chunk {
                    line = line.child(self.static_card(static_key, id, badge_num, cw, sec, cx));
                    static_key += 1;
                }
                section = section.child(line);
            }
            body = body.child(section);
        }

        if plan.choices.is_empty() && plan.sections.is_empty() {
            content_h = 100.;
            body = body.child(row().justify_center().py(px(36.)).child(label(
                "这里还没有卡牌",
                15.,
                skin().muted,
            )));
        }
        let panel_h = (74. + 62. + 28. + content_h).clamp(320., max_panel_h);

        let header = row()
            .px(px(OVERLAY_PADDING))
            .pt(px(16.))
            .pb(px(10.))
            .gap(px(10.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(skin().edge))
            .child(bar(
                if plan.is_reveal {
                    skin().gold
                } else {
                    USABLE_COLOR
                },
                22.,
            ))
            .child(
                col()
                    .flex_1()
                    .gap(px(2.))
                    .child(bold(i18n::event(&plan.title), 19., WHITE).truncate())
                    .when_some(plan.subtitle.as_deref(), |d, sub| {
                        d.child(label(sub, 12., skin().slate).truncate())
                    }),
            )
            .child(button(
                cx,
                if plan.is_reveal {
                    "关闭"
                } else {
                    "收起看牌桌"
                },
                Cmd::DismissOverlay,
                Tone::Outline,
            ));

        let mut footer = row()
            .px(px(OVERLAY_PADDING))
            .py(px(12.))
            .gap(px(10.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(skin().edge))
            .bg(rgba(0x071128aa));
        if plan.is_reveal {
            footer = footer.child(spacer()).child(button(
                cx,
                "知道了 · 继续",
                Cmd::DismissOverlay,
                Tone::Primary,
            ));
        } else {
            // Keep secondary non-card actions accessible alongside primary buttons.
            let mut primary = Vec::new();
            let mut secondary = Vec::new();
            for &idx in &plan.footer_actions {
                let kind = read(&s.frame().view["actions"][idx]["action"]);
                if matches!(kind, "stop_search" | "skip" | "end" | "ready") {
                    primary.push(idx);
                } else {
                    secondary.push(idx);
                }
            }
            footer = footer.child(label(
                if plan.choices.is_empty() {
                    "点击下方按钮继续"
                } else {
                    "点击上方卡牌即可选择"
                },
                12.,
                skin().muted,
            ));
            footer = footer.child(spacer());
            for idx in secondary.into_iter().take(4) {
                footer = footer.child(button(
                    cx,
                    i18n::event(&labels[idx]),
                    Cmd::Act(frame, idx),
                    Tone::Outline,
                ));
            }
            for idx in primary {
                footer = footer.child(button(
                    cx,
                    i18n::event(&labels[idx]),
                    Cmd::Act(frame, idx),
                    Tone::Primary,
                ));
            }
        }

        let card_panel = panel()
            .id("choice-overlay-panel")
            .w(px(panel_w))
            .h(px(panel_h))
            .shadow(vec![
                BoxShadow::new(px(0.), px(16.), rgba(0x010412dd).into()).blur_radius(px(42.)),
                BoxShadow::new(
                    px(0.),
                    px(0.),
                    rgba(if plan.is_reveal {
                        0xffc74744
                    } else {
                        0x2ee89e38
                    })
                    .into(),
                )
                .blur_radius(px(28.)),
            ])
            .border_color(if plan.is_reveal {
                rgba(0xffc74799)
            } else {
                rgba(0x2ee89e99)
            })
            .child(header)
            .child(body)
            .child(footer);

        let mut backdrop = div()
            .id("choice-overlay-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x020816cc))
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.));
        if plan.is_reveal {
            backdrop = backdrop.on_click(cx.listener(|app, _, win, cx| {
                app.dispatch(Cmd::DismissOverlay, win, cx);
            }));
        }
        Some(
            backdrop.child(
                // Stop clicks inside the panel from dismissing a reveal backdrop.
                div()
                    .id("choice-overlay-stop")
                    .on_click(|_, _, _| {})
                    .child(card_panel),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cardlab::client::{Route, Target};
    use serde_json::json;

    fn make_frame(view: Value, labels: Vec<&str>) -> cardlab::client::Frame {
        serde_json::from_value(json!({
            "view": view,
            "labels": labels,
            "selected": null
        }))
        .unwrap()
    }

    #[test]
    fn search_plan_separates_selectable_and_remainder_cards_with_counts() {
        let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
        let frame = make_frame(
            json!({
                "phase": "search",
                "viewer": 0,
                "searchable": [2, 2, 5, 5, 5, 9],
                "visible_top": [],
                "inspected_hand": [],
                "actions": [{"action": "pick", "card": 2}, {"action": "stop_search"}],
                "boards": [{}, {}]
            }),
            vec!["选择 A", "结束检索"],
        );
        let routes = vec![Route {
            source: Source::Choice { action: 0, card: 2 },
            target: Target::Hand,
            action: 0,
        }];
        let plan = build_plan(lib.c, None, &frame, &routes, true, true).unwrap();
        assert_eq!(plan.title, "检索牌库");
        assert!(plan.interactive && !plan.is_reveal);
        assert_eq!(plan.choices.len(), 1);
        assert_eq!((plan.choices[0].card, plan.choices[0].count), (2, 2));
        assert_eq!(plan.sections.len(), 1);
        assert!(plan.sections[0].is_deck_remainder && plan.sections[0].show_counts);
        assert_eq!(plan.sections[0].cards, vec![(5, 3), (9, 1)]);
        assert_eq!(plan.footer_actions, vec![1]);
    }

    #[test]
    fn reveal_delta_triggers_top_layer_for_both_self_and_opponent_reveals() {
        let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
        let before = json!({
            "viewer": 0,
            "boards": [
                {"reveals": [], "public_picks": [1], "revealed_returns": [], "judge_reveal": [], "revealed_top": [], "face_up_prizes": []},
                {"reveals": [], "public_picks": [], "revealed_returns": [], "judge_reveal": [], "revealed_top": [], "face_up_prizes": []}
            ]
        });
        let frame = make_frame(
            json!({
                "phase": "main",
                "viewer": 0,
                "searchable": [],
                "visible_top": [],
                "inspected_hand": [],
                "actions": [],
                "boards": [
                    {"reveals": [], "public_picks": [1, 7], "revealed_returns": [], "judge_reveal": [], "revealed_top": [], "face_up_prizes": []},
                    {"reveals": [[3, 4]], "public_picks": [], "revealed_returns": [], "judge_reveal": [], "revealed_top": [], "face_up_prizes": []}
                ]
            }),
            vec![],
        );
        let plan = build_plan(lib.c, Some(&before), &frame, &[], false, true).unwrap();
        assert!(plan.is_reveal && !plan.interactive);
        assert_eq!(plan.sections.len(), 2);
        assert_eq!(plan.sections[0].heading, "向对手展示的检索卡牌");
        assert_eq!(plan.sections[0].cards, vec![(7, 1)]);
        assert_eq!(plan.sections[1].heading, "对手展示的手牌（无基础重抽）");
        assert_eq!(plan.sections[1].cards, vec![(3, 1), (4, 2)]);
        assert!(build_plan(lib.c, Some(&before), &frame, &[], false, false).is_none());
    }

    #[test]
    fn duplicate_card_actions_stay_distinct_and_keep_their_target_captions() {
        let lib = open_library(&cardlab::library::project_root(), "zh-CN").unwrap();
        let frame = make_frame(
            json!({
                "phase": "resolve",
                "viewer": 0,
                "searchable": [],
                "visible_top": [10],
                "inspected_hand": [],
                "actions": [
                    {"action": "resolve", "slot": 0, "index": 10},
                    {"action": "resolve", "slot": 1, "index": 10}
                ],
                "boards": [{}, {}]
            }),
            vec!["火能量 → 战斗位 喷火龙", "火能量 → 备战 1 小火龙"],
        );
        let routes = vec![
            Route {
                source: Source::Choice {
                    action: 0,
                    card: 10,
                },
                target: Target::Unit(0, 0),
                action: 0,
            },
            Route {
                source: Source::Choice {
                    action: 1,
                    card: 10,
                },
                target: Target::Unit(0, 1),
                action: 1,
            },
        ];
        let plan = build_plan(lib.c, None, &frame, &routes, true, true).unwrap();
        assert_eq!(plan.choices.len(), 2);
        assert_eq!(plan.choices[0].caption, "→ 战斗位 喷火龙");
        assert_eq!(plan.choices[1].caption, "→ 备战 1 小火龙");
        assert!(plan.sections.is_empty());
    }
}
