//! Locks: block an app's window by words in its title.

use super::kit::*;
use crate::{model::{self as m, s as st}, state::S, theme::T};
use rune::{El, TextEdit, Transition, Tx, col, row};

impl S {
    fn new_lock(&mut self, tx: &mut Tx) {
        let (a, k) = (self.lock_app.text.clone(), self.lock_tags.text.clone());
        if self.act(tx, |d| m::add_lock(d, &a, &k)).is_some() { self.lock_app = TextEdit::new(""); self.lock_tags = TextEdit::new(""); crate::state::reset_alert(); self.toast("Lock added", tx); }
    }
}
pub fn view(s: &S, t: &T, _w: f32) -> El {
    let locks = m::arr(s.d(), "customLocks");
    let mut recent: Vec<&str> = vec![];
    for x in m::arr(s.d(), "usageSegments").iter().rev() { let a = st(x, "appName"); if !recent.contains(&a) && !a.starts_with("Lockin") { recent.push(a); } if recent.len() == 8 { break; } }
    let form = card(t).w_full().padding(22.0).gap(13.0).child(row().gap(10.0).center_y().child(icon("shield", 17.0, t.ink)).child(tx("New lock", t.d(17.0, 600.0), t.text)))
        .child(row().w_full().gap(10.0).child(input(t, "lk-app", &s.lock_app, "App, for example Google Chrome", |s| Some(&mut s.lock_app)).grow(1.0).flex_basis(0.0).on_submit(|s: &mut S, tx: &mut Tx| s.new_lock(tx))).child(input(t, "lk-tag", &s.lock_tags, "Tags, for example youtube, shorts + funny", |s| Some(&mut s.lock_tags)).grow(1.4).flex_basis(0.0).on_submit(|s: &mut S, tx: &mut Tx| s.new_lock(tx))).child(btn(t, "lk-add", "plus", "Add", true, |s, tx| s.new_lock(tx)).h(42.0).radius(21.0)))
        .child(row().w_full().flex_wrap().gap(7.0).center_y().child(tx("Recent", t.f(12.0, 600.0), t.muted)).children(recent.into_iter().map(|a| { let n = a.to_string(); chip(t, &format!("ra-{a}"), a, s.lock_app.text == a, move |s, _| s.lock_app = TextEdit::new(n.clone())) })))
        .child(tx("Commas mean any of the words. A plus means both words. A match brings up the block screen, in either mode.", t.f(12.0, 450.0), t.muted).wrap());
    let list = if locks.is_empty() { card(t).w_full().child(empty(t, "lock", "No locks yet.")) } else { col().w_full().gap(9.0).children(locks.iter().enumerate().map(|(i, l)| {
        let id = st(l, "id").to_string();
        rise(glass(row(), t, t.panel, 18.0).key(format!("lock-{id}")).w_full().px(16.0).py(13.0).gap(14.0).center_y().motion(SOFT).child(row().size(38.0, 38.0).radius(12.0).center().fill(t.accent.alpha(0.16)).child(icon("lock", 17.0, t.ink))).child(col().w(180.0).min_w(0.0).child(line(st(l, "appName"), t.f(14.0, 650.0), t.text)))
            .child(row().grow(1.0).flex_wrap().gap(6.0).children(st(l, "keyword").split(',').map(str::trim).filter(|x| !x.is_empty()).map(|k| row().h(26.0).px(11.0).radius(13.0).center().fill(t.item_hi).child(tx(k, t.m(11.5), t.text)))))
            .child(ghost_btn(t, &format!("lx-{id}"), "trash", "Remove lock", 34.0, t.muted, move |s, tx| { m::remove(&mut s.store.data, "customLocks", &id); s.save(); s.toast("Lock removed", tx); })), i + 2, t).transition(slide(12.0).combined(Transition::opacity()))
    })) };
    scroller("locks-scroll").h_full().child(still(col()).w_full().max_w(980.0).self_center().px(28.0).pt(28.0).pb(140.0).gap(18.0).child(rise(heading(t, "Locks", &if locks.is_empty() { "Keep a distraction out".into() } else { format!("{} active", locks.len()) }), 0, t)).child(rise(form, 1, t)).child(list))
}
