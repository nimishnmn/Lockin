//! The main window: sidebar (goals + views), top bar (mode switch) and the
//! Pulse / Tasks / Timer / Settings views. Every element animates in.

use crate::input::{Submitted, TextInput};
use crate::model::{fmt_duration, Lockin, View};
use crate::theme::{self, enter, grow, slide_in, ACCENT, DANGER, LINE, MUTED, SURFACE, SURFACE_2, TEXT};
use gpui::{
    actions, div, img, prelude::*, px, relative, AnimationExt, AnyElement, App, Context, Entity, FocusHandle, Focusable, FontWeight,
    MouseButton, ObjectFit, SharedString, Subscription, Window,
};
use lockin_data::store;
use serde_json::json;
use std::time::Duration;

actions!(lockin, [CloseWindow]);

pub struct Root {
    model: Entity<Lockin>,
    task_input: Entity<TextInput>,
    goal_input: Entity<TextInput>,
    adding_goal: bool,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl Root {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = Lockin::global(cx);
        let task_input = cx.new(|cx| TextInput::new("Add a task and press Enter…", cx));
        let goal_input = cx.new(|cx| TextInput::new("Goal name…", cx));
        let subs = vec![
            cx.observe(&model, |_, _, cx| cx.notify()),
            cx.subscribe(&task_input, |this, input, ev: &Submitted, cx| {
                let title = ev.0.clone();
                this.model.update(cx, |m, cx| m.add_task(&title, cx));
                input.update(cx, |i, _| i.reset());
            }),
            cx.subscribe(&goal_input, |this, input, ev: &Submitted, cx| {
                let name = ev.0.clone();
                this.model.update(cx, |m, cx| m.add_goal(&name, cx));
                input.update(cx, |i, _| i.reset());
                this.adding_goal = false;
                cx.notify();
            }),
        ];
        Root { model, task_input, goal_input, adding_goal: false, focus: cx.focus_handle(), _subs: subs }
    }

    fn sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let active = m.active_goal();
        let view = m.view;
        let goals = m.goals();
        let lockin = m.is_lockin();
        let tracking = match (&m.tracking_error, &m.last_app, m.tracking_enabled()) {
            (_, _, false) => "Tracking paused".to_string(),
            (Some(e), _, _) => e.clone(),
            (None, Some(app), _) => format!("Tracking · {app}"),
            (None, None, _) => "Tracking · waiting".to_string(),
        };
        let model = self.model.clone();

        let mut list = div().flex().flex_col().gap(px(2.));
        for (i, (id, name, color)) in goals.into_iter().enumerate() {
            let is_active = id == active;
            let model = model.clone();
            let gid = id.clone();
            let row = div()
                .id(SharedString::from(format!("goal-{id}")))
                .relative()
                .flex()
                .items_center()
                .gap(px(9.))
                .h(px(30.))
                .px(px(9.))
                .rounded(px(7.))
                .cursor_pointer()
                .text_size(px(13.))
                .text_color(if is_active { TEXT } else { MUTED })
                .when(is_active, |d| d.bg(SURFACE_2).font_weight(FontWeight::SEMIBOLD))
                .hover(|s| s.bg(SURFACE_2).text_color(TEXT))
                .on_click(move |_, _, cx| model.update(cx, |m, cx| m.set_active_goal(&gid, cx)))
                .child(div().size(px(9.)).rounded_full().bg(theme::parse_hex(&color)))
                .child(div().flex_1().truncate().child(name));
            list = list.child(slide_in(row, SharedString::from(format!("goal-in-{id}")), i));
        }

        let add_goal: AnyElement = if self.adding_goal {
            div().px(px(4.)).pt(px(4.)).child(self.goal_input.clone()).into_any_element()
        } else {
            div()
                .id("new-goal")
                .flex()
                .items_center()
                .gap(px(9.))
                .h(px(30.))
                .px(px(9.))
                .rounded(px(7.))
                .cursor_pointer()
                .text_size(px(13.))
                .text_color(ACCENT)
                .hover(|s| s.bg(theme::accent_a(0.1)))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.adding_goal = true;
                    let fh = this.goal_input.focus_handle(cx);
                    window.focus(&fh);
                    cx.notify();
                }))
                .child("+")
                .child("New goal")
                .into_any_element()
        };

        let mut nav = div().flex().flex_col().gap(px(2.));
        for (i, v) in View::ALL.into_iter().enumerate() {
            let selected = v == view;
            let model = model.clone();
            let item = div()
                .id(SharedString::from(format!("nav-{}", v.label())))
                .relative()
                .flex()
                .items_center()
                .gap(px(10.))
                .h(px(32.))
                .px(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .text_size(px(13.5))
                .text_color(if selected { TEXT } else { MUTED })
                .when(selected, |d| d.bg(theme::accent_a(0.14)).border_l_2().border_color(ACCENT))
                .hover(|s| s.bg(SURFACE_2).text_color(TEXT))
                .on_click(move |_, _, cx| model.update(cx, |m, cx| m.set_view(v, cx)))
                .child(div().w(px(16.)).text_color(if selected { ACCENT } else { MUTED }).child(v.icon()))
                .child(v.label());
            nav = nav.child(slide_in(item, SharedString::from(format!("nav-in-{}", v.label())), i + 2));
        }

        div()
            .flex()
            .flex_col()
            .w(px(220.))
            .h_full()
            .flex_none()
            .bg(theme::SIDEBAR)
            .border_r_1()
            .border_color(LINE)
            .px(px(12.))
            .pt(px(46.))
            .pb(px(14.))
            .gap(px(16.))
            .child(
                div()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .px(px(8.))
                    .text_size(px(20.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(if lockin { theme::WARN } else { ACCENT })
                    .child("LOCKIN'"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(section_label("GOALS"))
                    .child(list)
                    .child(add_goal),
            )
            .child(div().h(px(1.)).bg(LINE).mx(px(6.)))
            .child(nav)
            .child(div().flex_1())
            .child(
                div()
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(11.5))
                    .text_color(MUTED)
                    .child(div().size(px(6.)).rounded_full().bg(if m.tracking_error.is_some() { DANGER } else { ACCENT }))
                    .child(div().truncate().child(tracking)),
            )
        .into_any_element()
    }

    fn top_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let lockin = m.is_lockin();
        let view = m.view;
        let goal = m.active_goal_name();
        let mode_left = m.mode_timer_remaining();
        let model = self.model.clone();

        let segment = |label: &'static str, on: bool, target: bool| {
            let model = model.clone();
            let base = div()
                .id(label)
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .h(px(28.))
                .px(px(16.))
                .rounded(px(999.))
                .cursor_pointer()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if on { theme::hex(0x071018) } else { MUTED })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, _, cx| model.update(cx, |m, cx| m.set_mode(target, cx)))
                .child(label);
            if on {
                let fill = if target { theme::WARN } else { ACCENT };
                base.bg(fill)
                    .with_animation(
                        SharedString::from(format!("seg-{label}-{on}")),
                        gpui::Animation::new(Duration::from_millis(260)),
                        |el, t| {
                            let e = 1.0 - (1.0 - t).powi(3);
                            el.opacity(0.4 + 0.6 * e)
                        },
                    )
                    .into_any_element()
            } else {
                base.hover(|s| s.text_color(TEXT)).into_any_element()
            }
        };

        div()
            .flex()
            .items_center()
            .h(px(64.))
            .px(px(28.))
            .gap(px(14.))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(11.)).font_weight(FontWeight::BOLD).text_color(ACCENT).child(goal.to_uppercase()))
                    .child(
                        enter(
                            div().relative().text_size(px(22.)).font_weight(FontWeight::BOLD).text_color(TEXT).child(view.label()),
                            SharedString::from(format!("title-{}", view.label())),
                            0,
                        ),
                    ),
            )
            .child(div().flex_1())
            .when(mode_left > 0, |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::WARN)
                        .child(format!("Lock-in ends in {}", store::format_countdown(mode_left))),
                )
            })
            .child(
                div()
                    .flex()
                    .p(px(3.))
                    .gap(px(2.))
                    .rounded(px(999.))
                    .bg(SURFACE)
                    .border_1()
                    .border_color(LINE)
                    .child(segment("Normal", !lockin, false))
                    .child(segment("Lock-in", lockin, true)),
            )
        .into_any_element()
    }

    fn pulse(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let goal = m.active_goal();
        let apps = m.today();
        let total: i64 = apps.iter().map(|a| a.seconds).sum();
        let productive: i64 = apps.iter().filter(|a| a.rule == "productive").map(|a| a.seconds).sum();
        let unproductive: i64 = apps.iter().filter(|a| a.rule == "unproductive").map(|a| a.seconds).sum();
        let open_tasks = m.tasks().iter().filter(|t| !t.2).count();
        let max = apps.first().map(|a| a.seconds).unwrap_or(1).max(1);
        let model = self.model.clone();
        let key = |s: &str| SharedString::from(format!("pulse-{goal}-{s}"));

        let cards = div()
            .flex()
            .gap(px(14.))
            .child(enter(metric("Today", fmt_duration(total), ACCENT), key("m0"), 0))
            .child(enter(metric("Productive", fmt_duration(productive), ACCENT), key("m1"), 1))
            .child(enter(metric("Unproductive", fmt_duration(unproductive), DANGER), key("m2"), 2))
            .child(enter(metric("Open tasks", open_tasks.to_string(), theme::SECONDARY), key("m3"), 3));

        let mut rows = div().flex().flex_col().gap(px(4.));
        if apps.is_empty() {
            rows = rows.child(enter(empty("No app time yet today", "Lockin samples the app in front every few seconds."), key("empty"), 4));
        }
        for (i, a) in apps.iter().take(12).enumerate() {
            let color = match a.rule.as_str() {
                "productive" => ACCENT,
                "unproductive" => DANGER,
                _ => theme::SECONDARY,
            };
            let name = a.name.clone();
            let model = model.clone();
            let row = div()
                .id(SharedString::from(format!("app-{}", a.name)))
                .relative()
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(40.))
                .px(px(12.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|s| s.bg(SURFACE_2))
                .on_click(move |_, _, cx| model.update(cx, |m, cx| m.cycle_rule(&name, cx)))
                .child(div().w(px(150.)).truncate().text_size(px(13.)).text_color(TEXT).child(a.name.clone()))
                .child(
                    div().flex_1().h(px(8.)).rounded_full().bg(theme::hexa(0xffffff, 0.05)).child(grow(
                        div().h_full().rounded_full().bg(color),
                        SharedString::from(format!("bar-{goal}-{}", a.name)),
                        a.seconds as f32 / max as f32,
                        i,
                    )),
                )
                .child(div().w(px(64.)).text_size(px(12.5)).text_color(MUTED).child(fmt_duration(a.seconds)))
                .child(rule_chip(&a.rule));
            rows = rows.child(enter(row, key(&format!("row-{}", a.name)), i + 4));
        }

        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(cards)
            .child(enter(
                panel("Apps used today", "Click an app to mark it productive → unproductive → neutral").child(rows),
                key("apps"),
                4,
            ))
            .into_any_element()
    }

    fn tasks_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let goal = m.active_goal();
        let tasks = m.tasks();
        let any_done = tasks.iter().any(|t| t.2);
        let model = self.model.clone();
        let key = |s: &str| SharedString::from(format!("tasks-{goal}-{s}"));

        let mut list = div().flex().flex_col().gap(px(4.));
        if tasks.is_empty() {
            list = list.child(enter(empty("Nothing on the list", "Type a task above and press Enter."), key("empty"), 1));
        }
        for (i, (id, title, done)) in tasks.into_iter().enumerate() {
            let (m1, m2) = (model.clone(), model.clone());
            let (id1, id2) = (id.clone(), id.clone());
            let row = div()
                .id(SharedString::from(format!("task-{id}")))
                .relative()
                .flex()
                .items_center()
                .gap(px(12.))
                .min_h(px(40.))
                .px(px(12.))
                .rounded(px(8.))
                .bg(theme::hexa(0xffffff, 0.02))
                .hover(|s| s.bg(SURFACE_2))
                .child(
                    div()
                        .id(SharedString::from(format!("check-{id}")))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(18.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(if done { ACCENT } else { theme::hexa(0xffffff, 0.25) })
                        .when(done, |d| d.bg(ACCENT))
                        .cursor_pointer()
                        .text_size(px(11.))
                        .text_color(theme::hex(0x071018))
                        .on_click(move |_, _, cx| m1.update(cx, |m, cx| m.toggle_task(&id1, cx)))
                        .when(done, |d| d.child("✓")),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(13.5))
                        .text_color(if done { MUTED } else { TEXT })
                        .when(done, |d| d.line_through())
                        .child(title),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("del-{id}")))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .text_size(px(12.))
                        .text_color(MUTED)
                        .hover(|s| s.text_color(DANGER).bg(theme::hexa(0xff7a6b, 0.12)))
                        .on_click(move |_, _, cx| m2.update(cx, |m, cx| m.delete_task(&id2, cx)))
                        .child("Delete"),
                );
            list = list.child(enter(row, key(&format!("t-{id}")), i + 1));
        }

        let clear = if any_done {
            Some(button("clear-done", "Clear done", false).on_click({
                let model = model.clone();
                move |_, _, cx| model.update(cx, |m, cx| m.clear_done(cx))
            }))
        } else {
            None
        };

        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(enter(
                div().relative().flex().gap(px(10.)).items_center().child(self.task_input.clone()).children(clear),
                key("input"),
                0,
            ))
            .child(list)
            .into_any_element()
    }

    fn timer_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let model = self.model.clone();
        let (remaining, duration, running, presets) = self.model.update(cx, |m, _| {
            let (r, d, run) = m.timer();
            (r, d, run, store::presets(m.data()))
        });
        let progress = 1.0 - remaining as f32 / duration as f32;

        let mut chips = div().flex().gap(px(8.)).justify_center();
        for (i, (label, secs)) in presets.into_iter().enumerate() {
            let selected = secs == duration;
            let model = model.clone();
            let chip = div()
                .id(SharedString::from(format!("preset-{secs}")))
                .relative()
                .px(px(14.))
                .py(px(7.))
                .rounded(px(999.))
                .cursor_pointer()
                .text_size(px(12.5))
                .border_1()
                .border_color(if selected { ACCENT } else { LINE })
                .text_color(if selected { ACCENT } else { MUTED })
                .when(selected, |d| d.bg(theme::accent_a(0.12)))
                .hover(|s| s.text_color(TEXT).bg(SURFACE_2))
                .on_click(move |_, _, cx| model.update(cx, |m, cx| m.timer_select(secs, cx)))
                .child(label);
            chips = chips.child(enter(chip, SharedString::from(format!("chip-{secs}")), i + 2));
        }

        let toggle = {
            let model = model.clone();
            button("timer-toggle", if running { "Pause" } else { "Start" }, true)
                .on_click(move |_, _, cx| model.update(cx, |m, cx| m.timer_toggle(cx)))
        };
        let reset = {
            let model = model.clone();
            button("timer-reset", "Reset", false).on_click(move |_, _, cx| model.update(cx, |m, cx| m.timer_reset(cx)))
        };

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(22.))
            .pt(px(30.))
            .child(enter(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(14.))
                    .w(px(460.))
                    .p(px(30.))
                    .rounded(px(18.))
                    .bg(SURFACE)
                    .border_1()
                    .border_color(LINE)
                    .child(div().text_size(px(12.)).font_weight(FontWeight::BOLD).text_color(MUTED).child(if running {
                        "FOCUSING"
                    } else if remaining == 0 {
                        "DONE"
                    } else {
                        "READY"
                    }))
                    .child(
                        div()
                            .text_size(px(76.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if running { ACCENT } else { TEXT })
                            .child(store::format_countdown(remaining)),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.))
                            .rounded_full()
                            .bg(theme::hexa(0xffffff, 0.06))
                            .child(div().h_full().rounded_full().bg(ACCENT).w(relative(progress.clamp(0.0, 1.0)))),
                    )
                    .child(div().flex().gap(px(10.)).pt(px(6.)).child(toggle).child(reset)),
                "timer-card",
                0,
            ))
            .child(chips)
            .into_any_element()
    }

    fn settings_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let m = self.model.read(cx);
        let glass = m.glass();
        let interval = m.data()["settings"]["trackingIntervalSeconds"].as_i64().unwrap_or(20);
        let tracking = m.tracking_enabled();
        let alerts = m.data()["settings"]["alertEnabled"].as_bool() == Some(true);
        let folder = m.store.storage_dir.to_string_lossy().to_string();
        let model = self.model.clone();

        let toggle_row = |id: &'static str, title: &'static str, sub: &'static str, on: bool, key: &'static str, i: usize| {
            let model = model.clone();
            enter(
                setting_row(title, sub).child(switch(id, on).on_click(move |_, window, cx| {
                    model.update(cx, |m, cx| m.set_setting(key, json!(!on), cx));
                    if key == "gpuiGlass" {
                        window.set_background_appearance(if !on {
                            gpui::WindowBackgroundAppearance::Blurred
                        } else {
                            gpui::WindowBackgroundAppearance::Opaque
                        });
                    }
                })),
                SharedString::from(format!("set-{id}")),
                i,
            )
        };

        let mut interval_chips = div().flex().gap(px(6.));
        for secs in [5i64, 10, 20, 60] {
            let model = model.clone();
            let on = secs == interval;
            interval_chips = interval_chips.child(
                div()
                    .id(SharedString::from(format!("iv-{secs}")))
                    .px(px(11.))
                    .py(px(5.))
                    .rounded(px(999.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .border_1()
                    .border_color(if on { ACCENT } else { LINE })
                    .text_color(if on { ACCENT } else { MUTED })
                    .hover(|s| s.text_color(TEXT))
                    .on_click(move |_, _, cx| model.update(cx, |m, cx| m.set_setting("trackingIntervalSeconds", json!(secs), cx)))
                    .child(format!("{secs}s")),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .max_w(px(720.))
            .child(toggle_row("glass", "Glass window", "See-through, blurred window background", glass, "gpuiGlass", 0))
            .child(toggle_row("track", "Track apps", "Record the app in front for the active goal", tracking, "autoStartTracking", 1))
            .child(toggle_row(
                "alerts",
                "Alerts in Normal mode",
                "Notify when an unproductive app comes to the front",
                alerts,
                "alertEnabled",
                2,
            ))
            .child(enter(setting_row("Sample every", "How often Normal mode checks the front app (Lock-in: 0.5 s)").child(interval_chips), "set-iv", 3))
            .child(enter(
                setting_row("Data folder", "Shared with Lockin (Tauri). Run one Lockin at a time.").child(
                    div().max_w(px(300.)).truncate().text_size(px(12.)).text_color(MUTED).child(folder),
                ),
                "set-folder",
                4,
            ))
            .child(enter(
                setting_row("Menu bar", "Close the window to keep Lockin in the menu bar with no window open").child(
                    div().text_size(px(12.)).text_color(MUTED).child("⌘W close · ⌘Q quit"),
                ),
                "set-mb",
                5,
            ))
            .into_any_element()
    }
}

impl Focusable for Root {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Root {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (view, glass, wallpaper, banner) = {
            let m = self.model.read(cx);
            let banner = m.banner.as_ref().map(|b| (b.title.clone(), b.body.clone(), b.danger, b.seq));
            (m.view, m.glass(), m.wallpaper(), banner)
        };
        let content = match view {
            View::Pulse => self.pulse(cx),
            View::Tasks => self.tasks_view(cx),
            View::Timer => self.timer_view(cx),
            View::Settings => self.settings_view(cx),
        };
        let sidebar = self.sidebar(cx);
        let top = self.top_bar(cx);

        div()
            .track_focus(&self.focus)
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .relative()
            .size_full()
            .font_family(".SystemUIFont")
            .text_color(TEXT)
            .bg(if glass { theme::hexa(0x0a1118, 0.55) } else { theme::BG })
            .when_some(wallpaper, |d, path| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(img(path).size_full().object_fit(ObjectFit::Cover))
                        .child(div().absolute().inset_0().bg(theme::hexa(0x0a1118, 0.5))),
                )
            })
            .child(
                div().absolute().inset_0().flex().child(sidebar).child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .h_full()
                        .min_w_0()
                        .child(top)
                        .child(
                            div()
                                .id("content")
                                .flex_1()
                                .overflow_y_scroll()
                                .px(px(28.))
                                .pb(px(28.))
                                .child(content),
                        ),
                ),
            )
            .when_some(banner, |d, (title, body, danger, seq)| {
                d.child(
                    div().absolute().bottom(px(22.)).right(px(22.)).child(enter(
                        div()
                            .relative()
                            .w(px(340.))
                            .p(px(14.))
                            .rounded(px(12.))
                            .bg(theme::hexa(0x111a23, 0.96))
                            .border_1()
                            .border_color(if danger { DANGER } else { ACCENT })
                            .shadow_lg()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(div().text_size(px(13.5)).font_weight(FontWeight::BOLD).child(title))
                            .child(div().text_size(px(12.5)).text_color(MUTED).child(body)),
                        SharedString::from(format!("banner-{seq}")),
                        0,
                    )),
                )
            })
    }
}

// ───────────────────────── small building blocks ─────────────────────────

fn section_label(text: &'static str) -> impl IntoElement {
    div().px(px(9.)).text_size(px(10.5)).font_weight(FontWeight::BOLD).text_color(MUTED).child(text)
}

fn metric(label: &'static str, value: String, color: gpui::Hsla) -> gpui::Div {
    div()
        .relative()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(6.))
        .p(px(16.))
        .rounded(px(12.))
        .bg(SURFACE)
        .border_1()
        .border_color(LINE)
        .child(div().flex().items_center().gap(px(7.)).child(div().size(px(7.)).rounded_full().bg(color)).child(
            div().text_size(px(12.)).text_color(MUTED).child(label),
        ))
        .child(div().text_size(px(26.)).font_weight(FontWeight::BOLD).text_color(TEXT).child(value))
}

fn panel(title: &'static str, sub: &'static str) -> gpui::Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(16.))
        .rounded(px(12.))
        .bg(SURFACE)
        .border_1()
        .border_color(LINE)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(px(11.5)).text_color(MUTED).child(sub)),
        )
}

fn empty(title: &'static str, sub: &'static str) -> gpui::Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.))
        .py(px(30.))
        .rounded(px(10.))
        .border_1()
        .border_dashed()
        .border_color(LINE)
        .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(MUTED).child(title))
        .child(div().text_size(px(12.)).text_color(theme::hexa(0x8796a5, 0.7)).child(sub))
}

fn rule_chip(rule: &str) -> impl IntoElement {
    let (label, color) = match rule {
        "productive" => ("Productive", ACCENT),
        "unproductive" => ("Unproductive", DANGER),
        _ => ("Neutral", MUTED),
    };
    div()
        .w(px(92.))
        .flex()
        .justify_center()
        .py(px(3.))
        .rounded(px(999.))
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .bg(color.opacity(0.12))
        .child(label)
}

fn button(id: &'static str, label: &'static str, primary: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(34.))
        .px(px(18.))
        .rounded(px(9.))
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .when(primary, |d| d.bg(ACCENT).text_color(theme::hex(0x071018)).hover(|s| s.bg(theme::hex(0x5be0a4))))
        .when(!primary, |d| d.bg(SURFACE_2).text_color(TEXT).border_1().border_color(LINE).hover(|s| s.bg(theme::hex(0x223040))))
        .child(label)
}

fn setting_row(title: &'static str, sub: &'static str) -> gpui::Div {
    div()
        .relative()
        .flex()
        .items_center()
        .gap(px(16.))
        .p(px(14.))
        .rounded(px(12.))
        .bg(SURFACE)
        .border_1()
        .border_color(LINE)
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(px(12.)).text_color(MUTED).child(sub)),
        )
}

fn switch(id: &'static str, on: bool) -> gpui::Stateful<gpui::Div> {
    let knob = div().size(px(16.)).rounded_full().bg(theme::hex(0xffffff));
    div()
        .id(id)
        .flex()
        .items_center()
        .w(px(38.))
        .h(px(22.))
        .px(px(3.))
        .rounded_full()
        .cursor_pointer()
        .bg(if on { ACCENT } else { theme::hexa(0xffffff, 0.14) })
        .child(knob.with_animation(
            SharedString::from(format!("knob-{id}-{on}")),
            gpui::Animation::new(Duration::from_millis(220)),
            move |el, t| {
                let e = 1.0 - (1.0 - t).powi(3);
                let (from, to) = if on { (0.0, 16.0) } else { (16.0, 0.0) };
                el.ml(px(from + (to - from) * e))
            },
        ))
}
