//! Validate the dynamic view at the network boundary before it reaches
//! index-based card rendering, gestures or animation allocation.
use cardlab::client::{Cue, PeerFrame, Source, Target};
use serde_json::Value;

const INVALID: &str = "联机局面无效或与本地卡库不兼容";

fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn bounded(v: &Value, n: usize) -> bool {
    v.as_u64().is_some_and(|i| i < n as u64)
}
fn target(t: Target) -> bool {
    match t {
        Target::Active(seat) => seat < 2,
        Target::Unit(seat, slot) => seat < 2 && slot < 9,
        _ => true,
    }
}

pub fn frame(packet: &PeerFrame, revision: usize, n: usize) -> Result<(), String> {
    if packet.frame.view["viewer"] != 0
        || (packet.frame.view["actor"] != 0 && !packet.frame.labels.is_empty())
    {
        return Err(INVALID.into());
    }
    recorded_frame(packet, revision, n)
}

/// Stored computer games may include the active view for either player.
pub fn recorded_frame(packet: &PeerFrame, revision: usize, n: usize) -> Result<(), String> {
    let f = &packet.frame;
    let view = &f.view;
    let valid_cards = |v: &Value| list(v).iter().all(|id| bounded(id, n));
    let actions = f.labels.len();
    if packet.revision != revision
        || revision > 1024
        || !bounded(&view["viewer"], 2)
        || !bounded(&view["actor"], 2)
        || list(&view["boards"]).len() != 2
        || (!view["stadium"].is_null() && !bounded(&view["stadium"][1], n))
        || (!view["stadium_partner"].is_null() && !bounded(&view["stadium_partner"], n))
        || ["hand", "searchable", "visible_top", "inspected_hand"]
            .iter()
            .any(|&k| !valid_cards(&view[k]))
        || f.cues().len() > 128
        || list(&view["hand"]).len() > 60
    {
        return Err(INVALID.into());
    }
    for board in list(&view["boards"]) {
        if !bounded(&board["field_limit"], 10)
            || list(&board["field"]).len() > 9
            || !bounded(&board["hand_count"], 61)
            || [
                "discard",
                "public_picks",
                "revealed_top",
                "judge_reveal",
                "revealed_returns",
            ]
            .iter()
            .any(|&k| !valid_cards(&board[k]))
            || list(&board["reveals"]).iter().any(|v| !valid_cards(v))
            || list(&board["face_up_prizes"])
                .iter()
                .any(|v| !bounded(&v[0], 6) || !bounded(&v[1], n))
        {
            return Err(INVALID.into());
        }
        for unit in list(&board["field"]) {
            if list(&unit["stack"]).is_empty()
                || ["stack", "energy", "extra_tools"]
                    .iter()
                    .any(|&k| !valid_cards(&unit[k]))
                || (!unit["tool"].is_null() && !bounded(&unit["tool"], n))
            {
                return Err(INVALID.into());
            }
        }
    }
    for r in &packet.routes {
        if r.action >= actions
            || !target(r.target)
            || match r.source {
                Source::Choice { action, card } => action >= actions || card >= n,
                Source::Unit(i) => i >= 9,
                Source::Hand(i) => i >= 60,
                Source::Prize(i) => i >= 6,
                Source::Stadium => false,
            }
        {
            return Err(INVALID.into());
        }
    }
    for c in f.cues() {
        let valid = match *c {
            Cue::Play {
                seat,
                card,
                target: dest,
                ..
            } => seat < 2 && card < n && target(dest),
            Cue::Attack { seat } => seat < 2,
            Cue::Damage {
                seat,
                slot,
                after_slot,
                ..
            } => seat < 2 && slot < 9 && after_slot < 9,
            Cue::Draw { seat, count } => seat < 2 && count <= 120,
            Cue::Knockout {
                seat, slot, card, ..
            } => seat < 2 && slot < 9 && card < n,
        };
        if !valid {
            return Err(INVALID.into());
        }
    }
    Ok(())
}
