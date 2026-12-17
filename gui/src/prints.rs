//! Alternate printings of a single regional rules record.
use super::*;
use gpui::{Div, StyledImage, img};

impl Desktop {
    pub(super) fn print_picker(&self, side: Option<usize>, from: usize, cx: &mut Cx) -> Div {
        let c = self.lib.c;
        let versions = c.versions(from);
        let deck = side.map_or(&self.draft, |i| &self.lib.lineups[i]);
        let count = deck.get(c.deck_key(from)).copied().unwrap_or(0);
        let scope = if side.is_some() {
            "仅更改本侧对战用牌，预设保持不变"
        } else {
            "保存卡组后保留所选版本"
        };
        let heading = row()
            .gap(px(10.))
            .flex_shrink_0()
            .child(tag(
                ui_format!(
                    "{} · {} 个版本",
                    "{} · {} prints",
                    self.lib.region,
                    versions.len()
                ),
                skin().teal,
                skin().mint,
            ))
            .child(label(scope, 13., skin().slate));
        let mut list = scroll(format!("versions-{side:?}-{from}"))
            .gap(px(12.))
            .pb_3();
        for chunk in versions.chunks(3) {
            let mut line = row().gap(px(10.)).flex_shrink_0();
            for &i in chunk {
                let print = c.printing(i).expect("versions come from the print index");
                let path = self.root.join(&print.image);
                let thumbnail = if self.art.photo(i).is_none() && path.is_file() {
                    img(path)
                        .with_loading(|| {
                            row()
                                .size_full()
                                .justify_center()
                                .child(label("正在加载卡图", 12., skin().muted))
                                .into_any_element()
                        })
                        .with_fallback(|| {
                            row()
                                .size_full()
                                .justify_center()
                                .child(label("卡图读取失败", 12., skin().danger))
                                .into_any_element()
                        })
                        .w(px(138.))
                        .h(px(138. / card_face::CARD_RATIO))
                        .into_any_element()
                } else {
                    self.face(i).held(138.).into_any_element()
                };
                let copies = deck.get(&print.key).copied().unwrap_or(0);
                let current = from == i;
                let mut choice = row()
                    .justify_center()
                    .gap(px(6.))
                    .h(px(28.))
                    .flex_shrink_0();
                if current {
                    choice = choice.child(tag(
                        ui_format!("当前版本 × {copies}", "Current × {copies}"),
                        skin().teal,
                        skin().mint,
                    ));
                } else {
                    let replace = |n| Cmd::ReplacePrint(side, from, i, n);
                    choice = choice.child(
                        button(cx, "换 1 张", replace(1), Tone::Selected)
                            .px(px(10.))
                            .h(px(28.)),
                    );
                    if count > 1 {
                        choice = choice.child(
                            button(
                                cx,
                                ui_format!("换 {count} 张", "Swap {count}"),
                                replace(count),
                                Tone::Primary,
                            )
                            .px(px(10.))
                            .h(px(28.)),
                        );
                    }
                }
                line = line.child(
                    col()
                        .w(px(197.))
                        .flex_shrink_0()
                        .rounded(px(9.))
                        .border_1()
                        .p(px(9.))
                        .gap(px(5.))
                        .items_center()
                        .border_color(rgb(if current { skin().teal } else { skin().edge }))
                        .bg(rgb(if current { skin().mint } else { skin().bg }))
                        .child(
                            hit(cx, Cmd::Detail(i))
                                .card_tip(i, cx)
                                .hover(|h| h.opacity(0.86))
                                .child(thumbnail),
                        )
                        .child(
                            bold(&print.official_id, 13., skin().ink)
                                .truncate()
                                .max_w_full(),
                        )
                        .child(label(
                            print.release_date.as_deref().unwrap_or("发行日期未确认"),
                            11.,
                            skin().muted,
                        ))
                        .child(choice),
                );
            }
            list = list.child(line);
        }
        col()
            .flex_1()
            .gap(px(12.))
            .px_5()
            .child(heading)
            .child(list)
    }
}
