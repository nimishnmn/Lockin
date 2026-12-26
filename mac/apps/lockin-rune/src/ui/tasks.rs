//! Tasks: seven lists, subtasks, swipes, and a trash you can restore from.

use super::{kit::*, menus::{Item, item}, sheets::Modal};
use crate::{model::{self as m, NewTask, s as st}, state::S, theme::{BAD, OK, T}};
use rune::{Color, Cursor, Curve, Easing, El, Phase, PointerEvent, Spring, TextEdit, Transition, Tx, col, el, row};
use serde_json::{Value, json};

pub fn prio_color(p: &str) -> Color { Color::srgb(match p { "extreme" => 0xf87171, "high" => 0xfbbf24, "low" => 0x8e8e9a, _ => 0x60a5fa }) }

impl S {
    /// Tick or untick; a parent with open subtasks shakes instead.
    pub fn tick_task(&mut self, id: &str, tx: &mut Tx) {
        match m::toggle_task(&mut self.store.data, id) {
            Ok(d) => { self.save(); if d && self.page != 2 { self.toast("Done", tx); } }
            Err(e) => { self.shake = id.into(); self.expanded.insert(id.into()); self.wobble(); self.oops(e, tx); }
        }
    }
    pub fn bin_task(&mut self, id: &str, tx: &mut Tx) { m::trash_task(&mut self.store.data, id); self.save(); self.toast("Moved to Deleted", tx); }
    fn add_sub(&mut self, tx: &mut Tx) {
        let Some((p, e)) = self.sub_draft.take() else { return };
        if e.text.trim().is_empty() { return; }
        self.act(tx, |d| m::create_task(d, NewTask { title: e.text.clone(), parent: Some(p.clone()), ..Default::default() }));
        self.sub_draft = Some((p, TextEdit::new("")));
    }
    pub fn task_menu(&mut self, id: &str, x: f32, y: f32) {
        let Some(t) = m::task(self.d(), id) else { return };
        let (due, done, sub, title) = (st(t, "dueDate").to_string(), m::done(t), t["parentId"].is_string(), st(t, "title").to_string());
        let (td, tm) = (m::ymd(m::today()), m::ymd(m::add(m::today(), 1)));
        let i = || id.to_string();
        let (a, b, c, d, e, f) = (i(), i(), i(), i(), i(), i());
        let to = |id: String, k: String| move |s: &mut S, tx: &mut Tx| { let (id, k) = (id.clone(), k.clone()); s.act(tx, |d| m::set_due(d, &id, &k)); };
        let mut v = vec![item("done", if done { "Mark not done" } else { "Mark done" }, move |s, tx| s.tick_task(&a, tx)), item("pencil", "Edit", move |s, tx| s.task_sheet(Some(&b), None, tx))];
        if !sub { v.push(item("sub", "Add subtask", move |s, tx| { s.expanded.insert(c.clone()); s.sub_draft = Some((c.clone(), TextEdit::new(""))); tx.focus_when_shown("in-sub-in", false); })); }
        v.extend([Item::Line, item("sun", "Due today", to(d, td.clone())).off(due == td), item("cal", "Due tomorrow", to(e, tm.clone())).off(due == tm), Item::Line, item("trash", "Delete", move |s, tx| s.bin_task(&f, tx)).danger()]);
        self.open_menu(x, y, title, v);
    }
}

pub fn view(s: &S, t: &T, w: f32) -> El {
    let tab = s.pref_str("tab", "today").to_string();
    let list = m::tab_list(s.d(), &tab);
    let done = list.iter().filter(|x| m::done(x)).count();
    let sub = match tab.as_str() { "deleted" => format!("{} in the trash", list.len()), _ if list.is_empty() => "All clear".into(), _ => format!("{done} of {} done", list.len()) };
    let act = if tab == "deleted" { btn(t, "empty", "trash", "Empty trash", false, |s, _| s.modal = Some(Modal::confirm("Empty the trash?", "Every task in here goes for good.", "Empty trash", |s, tx| { m::empty_trash(&mut s.store.data); s.toast("Trash emptied", tx); }))).opacity(if list.is_empty() { 0.4 } else { 1.0 }) } else { btn(t, "tasks-new", "plus", "New task", true, |s, tx| s.task_sheet(None, None, tx)) };
    let tabs = frost(row().key("tabs").h(42.0).padding(4.0).radius(21.0), t).border(1.0, t.line).center_y().children(m::TABS.map(|(id, label)| {
        let on = id == tab;
        let n = m::tab_count(s.d(), id);
        let mut b = row().key(format!("tab-{id}")).h_full().px(14.0).gap(7.0).radius(17.0).center();
        if on { b = b.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(17.0).fill(t.accent.alpha(0.22)).border(1.0, t.accent.alpha(0.6)).matched("tab-pill").matched_motion(GLIDE)); }
        press(b.child(tx(label, t.f(13.0, 600.0), if on { t.text } else { t.muted }).key("lb")).children((n > 0).then(|| tx(n.to_string(), t.m(11.0), if on { t.ink } else { t.faint }))), label, move |s, _| { s.set_pref("tab", json!(id)); s.sub_draft = None; }).checked(on)
    }));
    let body = if list.is_empty() { rise(card(t).w_full().child(empty(t, if tab == "deleted" { "trash" } else { "todo" }, match tab.as_str() { "deleted" => "Trash is empty.", "completed" => "No completed tasks yet.", "today" => "Nothing due today. Nice.", "tomorrow" => "Nothing for tomorrow yet.", "week" => "Nothing else this week.", "month" => "Nothing else this month.", _ => "No tasks yet. Add your first one." })), 2, t) }
        else { still(col()).w_full().gap(8.0).children(list.iter().enumerate().map(|(i, x)| task_row(s, t, x, &tab, i))) };
    scroller("tasks-scroll").h_full().child(still(col()).w_full().max_w(980.0).self_center().px(28.0).pt(28.0).pb(140.0).gap(18.0)
        .child(rise(row().w_full().justify_between().center_y().child(heading(t, "Tasks", &sub)).child(act), 0, t))
        .child(rise(row().key("tabs-row").w_full().child(if w < 900.0 { row().w_full().scroll_x().child(tabs) } else { tabs }), 1, t))
        .child(body.key(format!("list-{tab}"))))
}

fn task_row(s: &S, t: &T, x: &Value, tab: &str, i: usize) -> El {
    let id = st(x, "id").to_string();
    let c = |f: fn(&mut S, &str, &mut Tx)| { let id = id.clone(); move |s: &mut S, tx: &mut Tx| f(s, &id, tx) };
    let (td, dn) = (m::ymd(m::today()), m::done(x));
    let due = st(x, "dueDate");
    let late = !dn && due < td.as_str();
    let subs = m::subs(s.d(), &id);
    let open = s.expanded.contains(&id);
    let col_p = prio_color(st(x, "priority"));
    let gone = tab == "deleted";
    let name = tx(st(x, "title"), t.f(14.5, 620.0), if dn { t.muted } else if late || st(x, "priority") == "extreme" { Color::srgb(BAD).mix(t.text, 0.25) } else { t.text }).truncate_fade().min_w(0.0).shrink();
    let name = if dn { name.strike(0, st(x, "title").len(), None) } else { name };
    let mut top = row().w_full().gap(9.0).center_y().child(name);
    if let Some(r) = Some(m::describe_repeat(&x["repeat"], m::starts_on(s.d()))).filter(|r| !r.is_empty()) { top = top.child(row().h(20.0).px(8.0).gap(5.0).radius(10.0).center_y().fill(t.item_hi).child(icon("repeat", 11.0, t.muted)).child(tx(r, t.f(10.5, 600.0), t.muted))); }
    if late { top = top.child(icon("alert", 14.0, Color::srgb(BAD))); }
    let mut mid = col().grow(1.0).min_w(0.0).gap(3.0).child(top);
    if !st(x, "notes").is_empty() { mid = mid.child(line(st(x, "notes"), t.f(12.0, 450.0), t.muted)); }
    if !subs.is_empty() {
        let d = subs.iter().filter(|q| m::done(q)).count();
        mid = mid.child(row().w_full().pt(3.0).gap(9.0).center_y().child(el().w(130.0).h(4.0).radius(2.0).fill(t.item_hi).child(el().h(4.0).radius(2.0).w_frac(d as f32 / subs.len() as f32).fill(if d == subs.len() { Color::srgb(OK) } else { t.accent }).motion(SOFT))).child(tx(format!("{d}/{} · {}%", subs.len(), d * 100 / subs.len()), t.m(10.5), t.muted)));
    }
    let head = row().w_full().px(14.0).py(12.0).gap(12.0).center_y().child(if gone { icon("trash", 18.0, t.faint) } else { check(t, &format!("ck-{id}"), dn, 24.0, col_p, c(|s, i, tx| s.tick_task(i, tx))) }).child(mid);
    let head = if gone {
        head.child(btn(t, &format!("rs-{id}"), "restore", "Restore", false, c(|s, i, tx| { m::restore_task(&mut s.store.data, i); s.save(); s.toast("Task restored", tx); })))
            .child(ghost_btn(t, &format!("pg-{id}"), "x", "Delete for good", 32.0, Color::srgb(BAD), c(|s, i, _| { let i = i.to_string(); s.modal = Some(Modal::confirm("Delete this task for good?", "It can't be restored after this.", "Delete", move |s, _| m::purge_task(&mut s.store.data, &i))) })))
    } else {
        head.child(tx(m::due_text(due), t.f(12.5, 600.0), if dn { t.faint } else if late { Color::srgb(BAD) } else if due == td { t.ink } else { t.muted }))
            .child(ghost_btn(t, &format!("ed-{id}"), "pencil", "Edit", 30.0, t.faint, c(|s, i, tx| s.task_sheet(Some(i), None, tx))))
            .child(ghost_btn(t, &format!("ex-{id}"), "down", "Subtasks", 30.0, t.muted, c(|s, i, tx| { if !s.expanded.remove(i) { s.expanded.insert(i.into()); if m::subs(s.d(), i).is_empty() { s.sub_draft = Some((i.into(), TextEdit::new(""))); tx.focus_when_shown("in-sub-in", false); } } })).rotate(if open { std::f32::consts::PI } else { 0.0 }).motion(GLIDE))
    };
    let (a, b, z) = (id.clone(), id.clone(), id.clone());
    let head = if gone { head } else {
        head.hit().on_double_press(move |s: &mut S, tx: &mut Tx| s.task_sheet(Some(&a), None, tx)).on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.task_menu(&b, e.window_x, e.window_y))
            // sideways drag: right far enough ticks it, left bins it
            .on_drag(move |s: &mut S, d, tx| match d.phase {
                Phase::Down => {}
                Phase::Move => { let dx = d.dx; if s.swipe.is_none() && dx.abs() > 8.0 && dx.abs() > d.dy.abs() * 1.5 { s.swipe = Some(z.clone()); } if s.swipe.as_deref() == Some(&z) { s.drag.set([dx * if dx.abs() > 80.0 { 0.9 } else { 1.0 }, 0.0]); tx.live_only(); } }
                Phase::Up => if s.swipe.take().is_some() { let dx = d.dx; s.drag.set([0.0, 0.0]); if d.cancelled() {} else if dx >= 92.0 { s.tick_task(&z, tx) } else if dx <= -92.0 { s.bin_task(&z, tx) } },
            })
    };
    let shell = glass(col(), t, t.panel, 18.0).w_full().child(el().pin(Some(0.0), Some((18.0 * t.round).clamp(12.0, 19.0)), None, Some((18.0 * t.round).clamp(12.0, 19.0))).ml(if t.round > 1.0 { 1.5 } else { 0.0 }).w(3.0).radius(1.5).fill(col_p.alpha(if dn { 0.25 } else { 0.95 }))).child(head);
    let shell = if gone { shell } else { shell.child(el().w_full().clip_rounded(18.0).animated_height_auto(open, SOFT).children(open.then(|| subtasks(s, t, &id, &subs)))) };
    let shell = if s.shake == id { shell.live_offset(s.nudge.smooth(WOBBLE)) } else if s.swipe.as_deref() == Some(&id) { shell.live_offset(&s.drag) } else { shell };
    let under = (s.swipe.as_deref() == Some(&id)).then(|| row().pin(Some(1.0), Some(1.0), Some(1.0), Some(1.0)).radius(18.0).px(22.0).justify_between().center_y().linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, Color::srgb(OK).alpha(0.32)), (1.0, Color::srgb(BAD).alpha(0.32))]).child(icon("done", 20.0, Color::srgb(OK))).child(icon("trash", 20.0, Color::srgb(BAD))));
    el().key(format!("task-{id}")).w_full().motion(Spring::new(0.42, 0.14)).children(under).child(rise(shell.key("shell").hover_scale(1.008), i + 2, t))
        // (no fade here: a fading group would take the frost off the glass inside it)
        .transition(Transition::asymmetric(Transition::offset(0.0, 0.0), Transition::offset(1400.0, 0.0).fade_last(0.02))).transition_motion(Spring::new(0.45, 0.14), Curve::tween(0.24, Easing::EASE_IN))
}
/// A tick box that draws its tick.
pub fn check(t: &T, key: &str, on: bool, z: f32, c: Color, f: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let ok = Color::srgb(OK);
    press(row().key(key.to_string()).size(z, z).radius(z / 2.0).center().fill(if on { ok } else { c.alpha(0.08) }).hover_fill(if on { ok } else { c.alpha(0.26) }).border(1.8, if on { ok } else { c.alpha(0.85) }).hover_scale(1.1)
        .children(on.then(|| icon_w("check", z * 0.62, 3.0, if t.dark { Color::srgb(0x08130c) } else { Color::WHITE }).key("tick").transition(Transition::draw().combined(Transition::scale(0.5))).transition_motion(Spring::new(0.34, 0.3), Curve::tween(0.1, Easing::EASE_OUT)))), if on { "Mark not done" } else { "Mark done" }, f).checked(on)
}
fn subtasks(s: &S, t: &T, id: &str, subs: &[&Value]) -> El {
    let mut c = col().key("subs").w_full().pl(50.0).pr(14.0).pb(12.0).gap(4.0);
    for x in subs {
        let (a, b, d) = (st(x, "id").to_string(), st(x, "id").to_string(), st(x, "id").to_string());
        let dn = m::done(x);
        let n = line(st(x, "title"), t.f(13.0, 550.0), if dn { t.muted } else { t.text }).grow(1.0);
        c = c.child(row().key(format!("sub-{a}")).w_full().h(34.0).px(8.0).gap(10.0).radius(11.0).center_y().fill(Color::TRANSPARENT).hover_fill(t.item).cursor(Cursor::Default)
            .child(check(t, &format!("sk-{a}"), dn, 19.0, t.muted, move |s, tx| s.tick_task(&a, tx))).child(if dn { n.strike(0, st(x, "title").len(), None) } else { n }).child(ghost_btn(t, &format!("sd-{b}"), "x", "Delete subtask", 26.0, t.faint, move |s, tx| s.bin_task(&b, tx)))
            .on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.task_menu(&d, e.window_x, e.window_y)).transition(Transition::offset(-12.0, 0.0).combined(Transition::opacity())));
    }
    let p = id.to_string();
    match &s.sub_draft {
        Some((k, e)) if k == id => c.child(row().w_full().gap(8.0).center_y().child(input(t, "sub-in", e, "Subtask, then Return", |s| s.sub_draft.as_mut().map(|x| &mut x.1)).h(36.0).py((36.0 - 14.0 * t.fs * 1.36) / 2.0).autofocus().on_submit(|s: &mut S, tx: &mut Tx| s.add_sub(tx))).child(ghost_btn(t, "sub-x", "check", "Finished adding", 32.0, t.muted, |s, tx| { s.add_sub(tx); s.sub_draft = None; }))),
        _ => c.child(row().child(press(row().key("sub-add").h(32.0).px(10.0).gap(8.0).radius(10.0).center_y().fill(Color::TRANSPARENT).hover_fill(t.item).child(icon("plus", 14.0, t.ink)).child(tx("Add subtask", t.f(12.5, 600.0), t.muted)), "Add subtask", move |s, tx| { s.sub_draft = Some((p.clone(), TextEdit::new(""))); tx.focus_when_shown("in-sub-in", false); }))),
    }
}
