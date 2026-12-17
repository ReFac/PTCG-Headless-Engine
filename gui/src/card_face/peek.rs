//! GPUI positions this non-interactive tooltip inside the window and dismisses
//! it on press, scroll, drag and mouse exit. Only face-up sources opt in.
use super::*;
use crate::table::InPlay;
use gpui::WeakEntity;
use std::time::Duration;

#[derive(Clone, Copy)]
enum Subject {
    Print(usize),
    Field { seat: usize, slot: usize },
}

struct Preview {
    owner: WeakEntity<Desktop>,
    subject: Subject,
}

pub(crate) trait CardTip {
    fn card_tip(self, id: usize, cx: &Cx) -> Self;
    fn unit_tip(self, seat: usize, slot: usize, cx: &Cx) -> Self;
}

impl<E: StatefulInteractiveElement> CardTip for E {
    fn card_tip(self, id: usize, cx: &Cx) -> Self {
        attach(self, Subject::Print(id), cx)
    }
    fn unit_tip(self, seat: usize, slot: usize, cx: &Cx) -> Self {
        attach(self, Subject::Field { seat, slot }, cx)
    }
}

fn attach<E: StatefulInteractiveElement>(node: E, subject: Subject, cx: &Cx) -> E {
    let owner = cx.entity().downgrade();
    node.tooltip_show_delay(Duration::from_millis(240))
        .tooltip(move |_, cx| {
            cx.new(|_| Preview {
                owner: owner.clone(),
                subject,
            })
            .into()
        })
}

// Leave room on either side of the pointer even at the minimum window size.
fn dimensions(width: f32, height: f32) -> (f32, f32) {
    let total = (width * 0.5 - 14.).clamp(330., 626.);
    let picture = (total * 0.542)
        .min((height - 64.).max(100.) * CARD_RATIO)
        .floor();
    (total, picture)
}

impl Render for Preview {
    fn render(&mut self, win: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self.owner.upgrade() else {
            return div();
        };
        let app = owner.read(cx);
        let (id, unit) = match self.subject {
            Subject::Print(id) => (id, None),
            Subject::Field { seat, slot } => {
                // Read the visible history frame on every paint. Two identical
                // printings can have completely different HP and equipment.
                let Some(unit) = app
                    .session
                    .as_ref()
                    .and_then(|s| InPlay::at(&s.frame().view, seat, slot))
                else {
                    return div();
                };
                (unit.id, Some(unit))
            }
        };
        if id >= app.lib.c.cards.len() {
            return div();
        }
        let view = win.viewport_size();
        let (width, picture) = dimensions(view.width.into(), view.height.into());
        let face = app.face(id);
        let color = group_color(face.group);
        let in_play = unit.is_some();
        let mut details = col()
            .flex_1()
            .h_full()
            .gap(px(7.))
            .py_1()
            .overflow_hidden()
            .child(
                row()
                    .gap(px(6.))
                    .child(tag(face.group.name(), skin().nav, color))
                    .child(label(face.number, 12., skin().slate).flex_1().truncate()),
            )
            .child(
                bold(face.name, 19., WHITE)
                    .whitespace_normal()
                    .line_clamp(2)
                    .line_height(px(24.)),
            )
            .child(
                row()
                    .gap(px(7.))
                    .child(bold(face.subtype, 13., color))
                    .when(face.kind != face.subtype, |r| {
                        r.child(energy_token(face.kind, 17.)).child(label(
                            face.kind,
                            13.,
                            skin().slate,
                        ))
                    })
                    .child(spacer())
                    .when(!face.mark.is_empty(), |r| {
                        r.child(tag(face.mark, skin().slate, skin().raised).py_0())
                    }),
            )
            .child(
                div()
                    .w_full()
                    .h(px(1.))
                    .bg(rgb(skin().edge))
                    .flex_shrink_0(),
            );
        if let Some(unit) = unit {
            let condition = unit.condition();
            let (energy, tools) = unit.equipment();
            let stack = list(&unit.unit["stack"]);
            let prior = stack
                .iter()
                .rev()
                .nth(1)
                .and_then(Value::as_u64)
                .and_then(|n| app.lib.c.cards.get(n as usize));
            details = details
                .child(
                    row()
                        .justify_between()
                        .child(bold(
                            format!("HP  {} / {}", unit.remaining, unit.hp),
                            15.,
                            WHITE,
                        ))
                        .when(unit.remaining < unit.hp, |r| {
                            r.child(label(
                                ui_format!("伤害 {}", "{} damage", unit.hp - unit.remaining),
                                12.,
                                skin().danger,
                            ))
                        }),
                )
                .child(unit.health())
                .when(!condition.is_empty(), |d| {
                    d.child(bold(condition, 12., skin().gold))
                })
                .child(equipment(&app.lib, &energy, true))
                .child(equipment(&app.lib, &tools, false))
                .when_some(prior, |d, card| {
                    d.child(
                        label(
                            ui_format!("进化自  {}", "Evolves from  {}", card.name),
                            12.,
                            skin().muted,
                        )
                        .truncate(),
                    )
                });
        }
        details = details.child(face.brief(in_play));
        div()
            .w(px(width))
            .h(px(picture / CARD_RATIO + 24.))
            .p(px(11.))
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(0x46638b))
            .bg(gradient(0x162f51, skin().nav, 150.))
            .shadow_xl()
            .font_family(Theme::global(cx).font_family.clone())
            .flex()
            .gap(px(14.))
            .child(face.showcase(picture))
            .child(details)
    }
}

// Group repeats without sorting by an internal catalogue ID or confusing
// physical cards with the number of energy units provided by a special card.
fn counts(ids: &[usize]) -> Vec<(usize, usize)> {
    let mut rows = Vec::new();
    for &id in ids {
        if let Some((_, n)) = rows.iter_mut().find(|(i, _)| *i == id) {
            *n += 1;
        } else {
            rows.push((id, 1));
        }
    }
    rows
}

fn equipment(lib: &Library, ids: &[usize], energy: bool) -> Div {
    let (title, color) = if energy {
        ("附着能量", 0x79edbf)
    } else {
        ("宝可梦道具", 0xc7a8ff)
    };
    let mut body = col().gap(px(2.)).flex_shrink_0().child(
        row()
            .gap(px(5.))
            .child(bold(title, 13., color))
            .child(label(
                if ids.is_empty() {
                    "无".to_string()
                } else {
                    ui_format!("{} 张", "{} cards", ids.len())
                },
                12.,
                skin().slate,
            )),
    );
    let rows = counts(ids);
    let limit = if energy { 4 } else { 3 };
    for &(id, count) in rows.iter().take(limit) {
        let Some(card) = lib.c.cards.get(id) else {
            continue;
        };
        let mut line = row().gap(px(6.)).h(px(20.)).flex_shrink_0();
        line = if energy {
            let element = lib.index.element(id);
            line.child(energy_token(
                if element.is_empty() {
                    lib.index.subtype(id)
                } else {
                    element
                },
                16.,
            ))
        } else {
            line.child(sigils::emblem("道具", 16., color))
        };
        body = body.child(
            line.child(
                label(&card.name, 13., skin().ink)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            )
            .when(count > 1, |r| {
                r.child(bold(format!("×{count}"), 13., color))
            }),
        );
    }
    if rows.len() > limit {
        body = body.child(label(
            ui_format!(
                "另有 {} 种，点附着栏查看",
                "+{} more · View attachments",
                rows.len() - limit
            ),
            12.,
            skin().muted,
        ));
    }
    body
}

impl CardFace<'_> {
    fn brief(&self, in_play: bool) -> Div {
        let mut body = col().gap_2().overflow_hidden().flex_1();
        if self.group != Group::Pokemon {
            let rules = list(&self.raw["rules"])
                .iter()
                .map(read)
                .collect::<Vec<_>>()
                .join(" ");
            let text = if rules.is_empty() {
                self.effect()
            } else {
                rules
            };
            return body.child(
                label(text, 14., skin().ink)
                    .line_height(px(21.))
                    .whitespace_normal()
                    .line_clamp(11),
            );
        }
        if in_play {
            body = body.child(
                div()
                    .w_full()
                    .h(px(1.))
                    .bg(rgb(skin().edge))
                    .flex_shrink_0(),
            );
        } else {
            body = body.child(
                row()
                    .child(bold(format!("HP  {}", num(&self.raw["hp"])), 16., WHITE))
                    .child(spacer())
                    .child(label(
                        ui_format!("撤退  {}", "Retreat  {}", num(&self.raw["retreat"])),
                        13.,
                        skin().slate,
                    )),
            );
        }
        for key in ["abilities", "attacks"] {
            for part in list(&self.raw[key]) {
                let mut cost = row().gap(px(3.));
                if key == "abilities" {
                    cost = cost.child(tag("特性", WHITE, ABILITY).py_0());
                } else if list(&part["cost"]).is_empty() {
                    cost = cost.child(label("无需能量", 12., skin().muted));
                } else {
                    for energy in list(&part["cost"]) {
                        cost = cost.child(energy_token(read(energy), 16.))
                    }
                }
                let mut title = row().gap(px(5.));
                if in_play {
                    title = title.child(cost);
                } else {
                    body = body.child(cost);
                }
                body = body.child(
                    title
                        .flex_shrink_0()
                        .child(
                            bold(read(&part["name"]), 14., skin().ink)
                                .min_w_0()
                                .flex_1()
                                .truncate(),
                        )
                        .child(bold(read(&part["damage"]), 14., skin().gold)),
                );
                let text = read(&part["text"]);
                if !in_play && !text.is_empty() {
                    body = body.child(
                        label(text, 13., skin().slate)
                            .line_height(px(19.))
                            .whitespace_normal()
                            .line_clamp(3),
                    );
                }
            }
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_counts_preserve_order_and_multiplicity() {
        assert_eq!(counts(&[4, 1, 4, 3, 1]), [(4, 2), (1, 2), (3, 1)]);
    }

    #[test]
    fn preview_fits_next_to_pointer_even_on_a_small_screen() {
        for (w, h) in [(1080., 680.), (1280., 820.), (1600., 710.), (1920., 1080.)] {
            let (width, picture) = dimensions(w, h);
            assert!(2. * width + 2. < w && picture / CARD_RATIO + 24. < h);
            assert!(picture >= 280. && width - picture >= 230.);
        }
    }
}
