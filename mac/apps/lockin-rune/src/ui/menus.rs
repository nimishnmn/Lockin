//! Right-click menus and drop-downs: one floating glass list that grows out of the pointer.

use super::kit::*;
use crate::{state::S, theme::{BAD, T}};
use rune::{Color, Cursor, Curve, Easing, El, Spring, Transition, Tx, col, el, row};

pub use super::sheets::Modal;
#[derive(Clone)]
pub enum Item { Row { icon: &'static str, label: String, off: bool, danger: bool, on: bool, f: Do }, Line, Note(String) }
pub struct Menu { pub x: f32, pub y: f32, pub title: String, pub items: Vec<Item>, pub id: u64, pub w: f32 }

pub fn item(icon: &'static str, label: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Item { Item::Row { icon, label: label.into(), off: false, danger: false, on: false, f: act(f) } }
impl Item {
    pub fn off(mut self, o: bool) -> Item { if let Item::Row { off, .. } = &mut self { *off = o; } self }
    pub fn on(mut self, o: bool) -> Item { if let Item::Row { on, .. } = &mut self { *on = o; } self }
    pub fn danger(mut self) -> Item { if let Item::Row { danger, .. } = &mut self { *danger = true; } self }
}
impl S {
    pub fn open_menu(&mut self, x: f32, y: f32, title: impl Into<String>, items: Vec<Item>) {
        self.tick_n += 1;
        self.menu = Some(Menu { x, y, title: title.into(), items, id: self.tick_n, w: 232.0 });
    }
}
pub fn view(s: &S, t: &T, w: f32, h: f32) -> Option<El> {
    let mn = s.menu.as_ref()?;
    let tall: f32 = 12.0 + if mn.title.is_empty() { 0.0 } else { 30.0 } + mn.items.iter().map(|i| match i { Item::Row { .. } => 34.0, Item::Line => 9.0, Item::Note(_) => 26.0 }).sum::<f32>();
    let tall = tall.min(h - 24.0);
    let (x, y) = (mn.x.min(w - mn.w - 12.0).max(12.0), if mn.y + tall > h - 12.0 { (mn.y - tall).max(12.0) } else { mn.y });
    let mut list = floating(t, 16.0).w(mn.w).max_h(tall).padding(6.0);
    if !mn.title.is_empty() { list = list.child(row().h(28.0).px(10.0).center_y().child(line(mn.title.clone(), t.f(11.5, 600.0), t.muted))); }
    let mut body = scroll_fit(&format!("menu-{}-list", mn.id));
    for (i, it) in mn.items.iter().enumerate() {
        body = body.child(match it {
            Item::Line => el().w_full().h(1.0).my(4.0).fill(t.line),
            Item::Note(n) => row().h(26.0).px(10.0).center_y().child(line(n.clone(), t.f(11.5, 500.0), t.muted)),
            Item::Row { icon: ic, label, off, danger, on, f } => {
                let c = if *off { t.faint } else if *danger { Color::srgb(BAD) } else { t.text };
                let r = row().key(format!("menu-{}-{i}", mn.id)).role("menuitem").label(label.clone()).h(34.0).px(10.0).gap(10.0).center_y().radius(10.0)
                    .child(icon(if ic.is_empty() { "circle" } else { ic }, 15.0, if *on { t.ink } else if *danger { c } else { t.muted }).opacity(if ic.is_empty() { 0.0 } else { 1.0 })).child(line(label.clone(), t.f(13.0, 550.0), c).grow(1.0));
                let r = if *on { r.child(icon("check", 14.0, t.ink)) } else { r };
                if *off { r } else { let f = f.clone(); r.fill(Color::TRANSPARENT).hover_fill(if *danger { Color::srgb(BAD).alpha(0.16) } else { t.item_hi }).cursor(Cursor::Pointer).on_press(move |s: &mut S, tx: &mut Tx| { s.menu = None; f(s, tx); }) }
            }
        });
    }
    Some(el().key(format!("menu-{}", mn.id)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).hit().on_press(|s: &mut S| s.menu = None).on_secondary_press(|s: &mut S, _, _: &mut Tx| s.menu = None).on_escape(|s: &mut S, _: &mut Tx| s.menu = None)
        .transition(Transition::none())
        .child(list.child(body).key(format!("menu-{}-box", mn.id)).absolute(x, y).origin(((mn.x - x) / mn.w).clamp(0.0, 1.0), if y < mn.y - 1.0 { 1.0 } else { 0.0 }).hit()
            .transition(pop(Transition::scale(0.9))).transition_motion(Spring::new(0.28, 0.2), Curve::tween(0.11, Easing::EASE_OUT))))
}
#[allow(unused)] fn _c() -> El { col() }
