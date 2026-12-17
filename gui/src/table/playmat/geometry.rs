//! Card centres in table coordinates, including the hand tray below the mat.
use super::super::motion::{Spot, Zone};
use super::*;

impl Layout {
    pub(super) fn back_room(&self, places: usize) -> f32 {
        let span = places as f32 * self.bench_width(places) + (places - 1) as f32 * BENCH_GAP;
        (self.middle - span) * 0.5 - 2. * BACK_INSET
    }

    pub(super) fn back_width(&self, places: usize) -> f32 {
        (self.bench_width(places) * 0.52).clamp(30., 47.)
    }

    fn tray_card(&self, count: usize, slot: usize) -> Spot {
        let w = self.hand;
        let area = self.board_width() - 2. * HAND_PADDING;
        let x = self.board_width() * 0.5;
        let y = self.height + HAND_GAP + HAND_HEADER + w / CARD_RATIO * 0.5;
        if slot >= count {
            return Spot {
                x,
                y: y + hand_lift(0, 1),
                w,
            };
        }
        // The tray scrolls one row at a time. Each row is centred separately.
        let capacity = row_capacity(area, w);
        let j = slot % capacity;
        let n = (count - (slot - j)).min(capacity);
        let offset = j as f32 - (n - 1) as f32 * 0.5;
        Spot {
            x: x + offset * (w + card_gap(area, w, n)),
            y: y + hand_lift(j, n),
            w,
        }
    }

    pub(in crate::table) fn anchor(&self, view: &Value, zone: Zone) -> Spot {
        let cx = self.board_width() * 0.5;
        let cy = self.height * 0.5;
        let sign = |seat| if seat == self.bottom { 1. } else { -1. };
        let half = |seat| cy + sign(seat) * (DIVIDER + self.side) * 0.5;
        let bench_y = |seat| half(seat) + sign(seat) * (self.active / CARD_RATIO + ROW_GAP) * 0.5;
        let places = |seat: usize| Field::from_board(&view["boards"][seat]).places;
        let active_y =
            |seat, n| half(seat) - sign(seat) * (self.bench_width(n) / CARD_RATIO + ROW_GAP) * 0.5;
        match zone {
            Zone::Prize(seat, index) => {
                let w = self.prize_width();
                Spot {
                    x: cx - sign(seat) * (cx - self.rail * 0.5) + (index % 2) as f32 * (w + 5.)
                        - (w + 5.) * 0.5,
                    y: half(seat) + 11. + ((index / 2) as f32 - 1.) * (w / CARD_RATIO + 4.),
                    w,
                }
            }
            Zone::Deck(seat) | Zone::Discard(seat) => {
                let w = self.pile_width();
                let toward_centre = if matches!(zone, Zone::Deck(_)) {
                    -1.
                } else {
                    1.
                };
                Spot {
                    x: cx + sign(seat) * (cx - self.rail * 0.5),
                    y: half(seat) + sign(seat) * toward_centre * (w / CARD_RATIO + PILE_GAP) * 0.5,
                    w,
                }
            }
            Zone::Active(seat) => Spot {
                x: cx,
                y: active_y(seat, places(seat)),
                w: self.active,
            },
            Zone::Bench(seat, index) => {
                let n = places(seat);
                let w = self.bench_width(n);
                let offset = index.min(n - 1) as f32 - (n - 1) as f32 * 0.5;
                Spot {
                    x: cx + offset * (w + BENCH_GAP),
                    y: bench_y(seat),
                    w,
                }
            }
            Zone::Hand(seat, slot) if seat == num(&view["viewer"]) => {
                self.tray_card(list(&view["hand"]).len(), slot)
            }
            Zone::Hand(seat, _) => {
                // A hidden hand never exposes a slot. On a narrow board its
                // only visible representation is the count in the player label.
                let n = places(seat);
                let w = self.back_width(n);
                let room = self.back_room(n);
                if room >= BACK_MIN_ROOM && num(&view["boards"][seat]["hand_count"]) > 0 {
                    Spot {
                        x: self.rail + 1. + BACK_INSET + room * 0.5,
                        y: bench_y(seat) - (BACK_DROP + BACK_GAP + BACK_CAPTION) * 0.5,
                        w,
                    }
                } else {
                    Spot {
                        x: self.rail + 1. + self.flank() - 10. - self.label_width() * 0.5,
                        y: active_y(seat, n) + 22.,
                        w,
                    }
                }
            }
            Zone::Stadium | Zone::StadiumPartner => {
                let w = self.stadium_width();
                let paired = view["stadium_partner"].is_u64();
                Spot {
                    x: self.rail
                        + STADIUM_INSET
                        + w * 0.5
                        + if paired {
                            (w + 3.) * if zone == Zone::Stadium { -0.25 } else { 0.25 }
                        } else {
                            0.
                        },
                    y: cy - if paired { STADIUM_CAPTION * 0.5 } else { 0. },
                    w: if paired { (w - 3.) * 0.5 } else { w },
                }
            }
            Zone::Middle => Spot {
                x: cx,
                y: cy,
                w: self.active,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.01, "{a} != {b}");
    }

    #[test]
    fn mirrored_anchors_follow_the_live_rows_and_piles() {
        for (width, height) in [(1056., 517.), (1416., 782.), (2536., 1322.)] {
            for inspector in [true, false] {
                let m = Layout::fit(width, height, inspector);
                for n in [3, 5, 8] {
                    let b = json!({"field_limit": n + 1});
                    let v = json!({"boards": [b, b]});
                    let at = |zone| m.anchor(&v, zone);
                    let centre = at(Zone::Middle);
                    let deck = at(Zone::Deck(0));
                    let discard = at(Zone::Discard(0));
                    near(deck.x + at(Zone::Deck(1)).x, m.board_width());
                    near(deck.y + at(Zone::Deck(1)).y, m.height);
                    near(discard.y - deck.y, deck.w / CARD_RATIO + PILE_GAP);
                    near(discard.y + at(Zone::Discard(1)).y, m.height);
                    let active = at(Zone::Active(0));
                    near(active.x, centre.x);
                    near(active.y + at(Zone::Active(1)).y, m.height);
                    let first = at(Zone::Bench(0, 0));
                    let last = at(Zone::Bench(0, n - 1));
                    near(first.x + last.x, m.board_width());
                    near(last.x - first.x, (n - 1) as f32 * (first.w + BENCH_GAP));
                    near(
                        first.y - active.y,
                        (active.w + first.w) * 0.5 / CARD_RATIO + ROW_GAP,
                    );
                    assert!(first.x - first.w * 0.5 > m.rail);
                    assert!(last.y + last.w * 0.5 / CARD_RATIO <= m.height - MAT_INSET + 0.01);
                    let stadium = at(Zone::Stadium);
                    near(stadium.x - stadium.w * 0.5, m.rail + STADIUM_INSET);
                    near(stadium.y, centre.y);
                }
            }
        }
    }

    #[test]
    fn visible_hand_tracks_the_viewer_overlap_and_last_partial_row() {
        let m = Layout::fit(1056., 882., true);
        let area = m.board_width() - 2. * HAND_PADDING;
        let capacity = row_capacity(area, m.hand);
        let v = json!({"viewer":1, "hand":vec![1; capacity + 1]});
        let card = |slot| m.anchor(&v, Zone::Hand(1, slot));
        let centre = card(usize::MAX);
        let first = card(0);
        let last = card(capacity - 1);
        near(first.x + last.x, m.board_width());
        near(first.y, last.y);
        assert!(first.y > centre.y && centre.y > m.height);
        assert!(card(1).x - first.x < first.w);
        near(card(capacity).x, centre.x);
        near(card(capacity).y, centre.y);
        near(
            m.anchor(&Value::Null, Zone::Hand(0, usize::MAX)).x,
            centre.x,
        );
    }

    #[test]
    fn hidden_hand_uses_the_fan_or_the_count_during_bench_reduction() {
        let b = json!({"hand_count": 12, "needs_promotion": true, "field_limit": 4,
            "field": vec![json!({}); 8]});
        let v = json!({"viewer":0, "boards":[{}, b]});
        for (width, inspector) in [(1056., true), (1896., false)] {
            let m = Layout::fit(width, 782., inspector);
            let at = |zone| m.anchor(&v, zone);
            let backs = at(Zone::Hand(1, usize::MAX));
            near(backs.x, at(Zone::Hand(1, 0)).x);
            let bench = at(Zone::Bench(1, 0));
            near(bench.w, m.bench_width(8));
            if inspector {
                assert!(backs.x < at(Zone::Active(1)).x);
                assert!(backs.y > at(Zone::Active(1)).y);
            } else {
                assert!(backs.x > m.rail && backs.x < bench.x);
                assert!((backs.y - bench.y).abs() < backs.w);
            }
        }
    }
}
