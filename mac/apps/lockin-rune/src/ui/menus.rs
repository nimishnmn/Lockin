//! Right-click menus and drop-downs: one floating glass list that grows out of the pointer.

use super::kit::*;
use crate::{state::S, theme::{BAD, T}};
use std::{cell::RefCell, time::Instant};
use rune::{Anim, Color, Cursor, Curve, Easing, El, Key, Live, Spring, Transition, Tx, col, el, row};

pub use super::sheets::Modal;
#[derive(Clone)]
pub enum Item { Row { icon: &'static str, label: String, off: bool, danger: bool, on: bool, f: Do }, Line, Note(String) }
pub struct Menu {
    pub x: f32, pub y: f32, pub title: String, pub items: Vec<Item>, pub id: u64, pub w: f32,
    /// The row the arrow keys are on.
    pub sel: Option<usize>,
    /// How much of the panel is drawn: across, then down. And whether its rows show.
    wide: Live<f32>, tall: Live<f32>, words: Live<f32>,
    gone: bool,
}
thread_local! { /// The menu that just closed, while it folds away.
    static BYE: RefCell<Option<(Menu, Instant)>> = const { RefCell::new(None) }; }
/// Forgets a menu that has finished folding. Returns whether to redraw.
pub fn sweep() -> bool { let old = BYE.with_borrow_mut(|b| if b.as_ref().is_some_and(|b| b.1.elapsed().as_millis() > 260) { b.take() } else { None }); old.is_some() }
/// However a menu closes, it folds back into the line it came from.
impl Drop for Menu { fn drop(&mut self) { self.words.set(0.0); self.tall.set(3.0 / tall(&self.title, &self.items));
    if self.gone || cfg!(test) { return; }
    let m = Menu { x: self.x, y: self.y, title: std::mem::take(&mut self.title), items: std::mem::take(&mut self.items), id: self.id, w: self.w, sel: self.sel, wide: self.wide.clone(), tall: self.tall.clone(), words: self.words.clone(), gone: true };
    let _ = BYE.try_with(|b| if let Ok(mut b) = b.try_borrow_mut() { let old = b.replace((m, Instant::now())); drop(b); drop(old); });
} }
/// How tall a menu is with everything in it.
fn tall(title: &str, items: &[Item]) -> f32 { 12.0 + if title.is_empty() { 0.0 } else { 28.0 } + items.iter().map(|i| match i { Item::Row { .. } => 34.0, Item::Line => 9.0, Item::Note(_) => 26.0 }).sum::<f32>() }

pub fn item(icon: &'static str, label: impl Into<String>, f: impl Fn(&mut S, &mut Tx) + 'static) -> Item { Item::Row { icon, label: label.into(), off: false, danger: false, on: false, f: act(f) } }
impl Item {
    pub fn off(mut self, o: bool) -> Item { if let Item::Row { off, .. } = &mut self { *off = o; } self }
    pub fn on(mut self, o: bool) -> Item { if let Item::Row { on, .. } = &mut self { *on = o; } self }
    pub fn danger(mut self) -> Item { if let Item::Row { danger, .. } = &mut self { *danger = true; } self }
}
impl S {
    pub fn open_menu(&mut self, x: f32, y: f32, title: impl Into<String>, items: Vec<Item>) {
        self.tick_n += 1;
        let title = title.into();
        let line = 3.0 / tall(&title, &items);
        self.menu = Some(Menu { x, y, title, items, id: self.tick_n, w: 232.0, sel: None, wide: Live::new(0.04), tall: Live::new(line), words: Live::new(1.0), gone: false });
    }
}
impl S {
    /// The arrow keys, Return, Escape and the numbers, while a menu is open.
    pub fn menu_key(&mut self, k: &Key, back: bool, tx: &mut Tx) -> bool {
        let Some(mn) = &mut self.menu else { return false };
        let on: Vec<usize> = mn.items.iter().enumerate().filter(|(_, i)| matches!(i, Item::Row { off: false, .. })).map(|(i, _)| i).collect();
        let at = mn.sel.and_then(|x| on.iter().position(|i| *i == x));
        let n = on.len();
        if n == 0 { if *k == Key::Escape { self.menu = None; return true; } return false; }
        let to = |i: usize| Some(on[i % n]);
        match k {
            Key::Escape => { self.menu = None; return true; }
            Key::Down | Key::Tab if !(back && *k == Key::Tab) => mn.sel = to(at.map_or(0, |i| i + 1)),
            Key::Up | Key::Tab => mn.sel = to(at.map_or(n - 1, |i| i + n - 1)),
            Key::Home => mn.sel = to(0), Key::End => mn.sel = to(n - 1),
            Key::Enter => return self.menu_run(at.map(|i| on[i]), tx),
            Key::Text(c) if c == " " => return self.menu_run(at.map(|i| on[i]), tx),
            Key::Text(c) => match c.parse::<usize>() {
                Ok(d) if (1..=n).contains(&d) => return self.menu_run(Some(on[d - 1]), tx),
                Ok(_) => return true,
                // a letter goes to the next row that starts with it
                _ => { let c = c.to_lowercase(); let from = at.map_or(0, |i| i + 1); if let Some(i) = (0..n).map(|j| on[(from + j) % n]).find(|i| matches!(&mn.items[*i], Item::Row { label, .. } if label.to_lowercase().starts_with(&c))) { mn.sel = Some(i); } }
            },
            _ => return true,
        }
        if let Some(i) = mn.sel { tx.scroll_into_view(format!("menu-{}-{i}", mn.id)); }
        true
    }
    fn menu_run(&mut self, i: Option<usize>, tx: &mut Tx) -> bool {
        let f = i.and_then(|i| self.menu.as_ref().and_then(|m| match &m.items[i] { Item::Row { f, .. } => Some(f.clone()), _ => None }));
        if let Some(f) = f { self.menu = None; f(self, tx); }
        true
    }
}
/// A menu starts as a line where it was asked for, opens down (or up) into a panel, and its rows slide in.
pub fn view(s: &S, t: &T, w: f32, h: f32) -> Vec<El> {
    let bye = BYE.with_borrow(|b| b.as_ref().filter(|_| !t.calm).map(|b| draw(t, &b.0, w, h)));
    bye.into_iter().chain(s.menu.as_ref().map(|m| draw(t, m, w, h))).collect()
}
fn draw(t: &T, mn: &Menu, w: f32, h: f32) -> El {
    let tall = tall(&mn.title, &mn.items).min(h - 24.0);
    let (x, y) = (mn.x.min(w - mn.w - 12.0).max(12.0), if mn.y + tall > h - 12.0 { (mn.y - tall).max(12.0) } else { mn.y });
    let up = y < mn.y - 1.0;
    let n = mn.items.len() + 1;
    // each row waits until the panel has opened as far as it
    let slide = |e: El, i: usize| { if t.calm { return e; } let i = if up { n - i.min(n) } else { i }; let mut way = Transition::offset(-30.0, 0.0).combined(Transition::opacity()); way.insertion.opacity_window = (0.0, 0.7); e.transition(way).transition_motion(Spring::new(0.42, 0.2), Curve::tween(0.08, Easing::EASE_OUT)).enter_delay(0.17 + 0.024 * i.min(14) as f32) };
    let mut list = col().key(format!("menu-{}-rows", mn.id)).w(mn.w).max_h(tall).padding(6.0).clip_rounded(16.0 * t.round);
    if !mn.title.is_empty() { list = list.child(slide(row().h(28.0).px(10.0).center_y().child(line(mn.title.clone(), t.f(11.5, 600.0), t.muted)).key("title"), 0)); }
    let mut body = scroll_fit(&format!("menu-{}-list", mn.id));
    for (i, it) in mn.items.iter().enumerate() {
        body = body.child(slide(match it {
            Item::Line => el().key(format!("ln-{i}")).w_full().h(1.0).my(4.0).fill(t.line),
            Item::Note(n) => row().key(format!("nt-{i}")).h(26.0).px(10.0).center_y().child(line(n.clone(), t.f(11.5, 500.0), t.muted)),
            Item::Row { icon: ic, label, off, danger, on, f } => {
                let c = if *off { t.faint } else if *danger { Color::srgb(BAD) } else { t.text };
                let r = row().key(format!("menu-{}-{i}", mn.id)).role("menuitem").label(label.clone()).h(34.0).px(10.0).gap(10.0).center_y().radius(10.0)
                    .child(icon(if ic.is_empty() { "circle" } else { ic }, 15.0, if *on { t.ink } else if *danger { c } else { t.muted }).opacity(if ic.is_empty() { 0.0 } else { 1.0 })).child(line(label.clone(), t.f(13.0, 550.0), c).grow(1.0));
                let r = if *on { r.child(icon("check", 14.0, t.ink)) } else { r };
                if *off { r } else { let f = f.clone(); r.fill(if mn.sel == Some(i) { if *danger { Color::srgb(BAD).alpha(0.16) } else { t.item_hi } } else { Color::TRANSPARENT }).hover_fill(if *danger { Color::srgb(BAD).alpha(0.16) } else { t.item_hi }).cursor(Cursor::Pointer).on_press(move |s: &mut S, tx: &mut Tx| { s.menu = None; f(s, tx); }) }
            }
        }, i + 1));
    }
    let (sx, sy) = (((mn.x - x) / mn.w).clamp(0.0, 1.0), if up { 1.0 } else { 0.0 });
    // the glass is its own layer: it grows on its own and nothing fading sits around it
    let glass = floating(t, 16.0).key(format!("menu-{}-glass", mn.id)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).transition(Transition::none());
    let glass = if t.calm { glass } else { glass.origin(sx, sy).live_w_frac(mn.wide.smooth_with(Curve::tween(0.15, Easing::EASE_OUT)))
        .live_h_frac(mn.tall.smooth_with(Anim { delay: 0.12, ..Spring::new(0.36, 0.14).into() }).rest_with(Curve::tween(0.15, Easing::EASE_IN)))
        .on_drawn_layout(|s: &mut S, _| if let Some(m) = &s.menu { m.wide.set(1.0); m.tall.set(1.0); }) };
    let list = list.child(body);
    let glass = if t.calm { glass } else { glass.live_opacity(mn.words.smooth_with(Curve::tween(0.01, Easing::LINEAR)).rest_with(Anim { delay: 0.14, ..Curve::tween(0.07, Easing::LINEAR).into() })) };
    let list = if t.calm { list.transition(Transition::opacity()) } else { list.transition(Transition::none()).live_opacity(mn.words.smooth_with(Curve::tween(0.09, Easing::EASE_OUT))) };
    let all = el().key(format!("menu-{}", mn.id)).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).transition(if t.calm { Transition::opacity() } else { Transition::none() });
    let bx = el().key(format!("menu-{}-box", mn.id)).absolute(x, y).w(mn.w).transition(Transition::none()).child(glass).child(list);
    if mn.gone { return all.inert().child(bx); }
    all.hit().on_press(|s: &mut S| s.menu = None).on_secondary_press(|s: &mut S, _, _: &mut Tx| s.menu = None).on_escape(|s: &mut S, _: &mut Tx| s.menu = None).child(bx.hit())
}
