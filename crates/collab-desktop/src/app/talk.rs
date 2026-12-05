//! The talkback controls (C6): your mic first (it starts muted), push to talk, a mute for all you
//! hear, and for each person a talking light, a volume and a mute for you; with `mic.manage` (the
//! host) a mic mute per person and for everyone.
use super::{BUTTON, BUTTON_ON, Collab, DIM, LINE, NO, OK, OK_TEXT, TEXT, eid};
use crate::caret::caret_text;
use collab_core::net::now_ms;
use collab_core::text::{MAX_VOLUME, volume_percent};
use collab_desktop::ui::Focus;
use gpui::{
    Context, CursorStyle, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Stateful, Styled, div, prelude::*, px, rgb,
};
use weirdnet_audio_engine::talkback::ACTIVE_LEVEL;
use weirdnet_collab::Decision;
use weirdnet_songnotes::{ProjectId, ProjectView, UserId, perm};

impl Collab {
    /// Keep talkback on the selected project and in step with the room.
    pub(super) fn talk_tick(&mut self, cx: &mut Context<Self>) {
        let Some(t) = &self.talk else { return };
        let link = t.link().clone();
        link.follow(self.selected.clone());
        if self.log {
            let sw = link.switch();
            let v = link.view();
            let mic = if sw.live() {
                "live"
            } else if sw.forced_mute() {
                "forced"
            } else if sw.muted() {
                "muted"
            } else {
                "held"
            };
            let hear: Vec<String> = link
                .bus()
                .stats()
                .iter()
                .map(|s| {
                    format!(
                        "{} level {:.3} played {} underruns {}",
                        collab_desktop::text::short_id(&UserId::parse(&s.id).unwrap_or_else(|_| self.net.me())),
                        s.level,
                        s.played,
                        s.underruns
                    )
                })
                .collect();
            println!(
                "talk: mic {mic} can_talk {} sent {} speakers {} hear [{}]",
                v.can_talk,
                v.sent,
                v.state.as_ref().map_or(0, |s| s.speakers.len()),
                hear.join("; ")
            );
        }
        self.net_task(cx, async move { link.tick(now_ms()).await }, |_, _, _| {});
    }

    /// Redraw when the room, the switch or who is talking changed.
    pub(super) fn talk_redraw(&mut self, cx: &mut Context<Self>) {
        let Some(t) = &self.talk else { return };
        let l = t.link();
        let sw = l.switch();
        let talking: Vec<String> = l.bus().stats().into_iter().filter(|s| s.level >= ACTIVE_LEVEL).map(|s| s.id).collect();
        let mut v = l.view();
        v.sent = 0;
        let sig = format!("{v:?}{}{}{}{}{talking:?}", sw.muted(), sw.forced_mute(), sw.push_to_talk(), sw.live());
        if sig != self.talk_sig {
            self.talk_sig = sig;
            cx.notify();
        }
    }

    fn can_manage(hosted: bool, v: &ProjectView) -> bool {
        hosted || v.right(perm::MIC_MANAGE).is_some_and(|e| e.decision == Decision::Allowed)
    }

    fn mute_mic(&mut self, id: &ProjectId, user: Option<UserId>, muted: bool, cx: &mut Context<Self>) {
        let Some(t) = &self.talk else { return };
        let (link, pid) = (t.link().clone(), id.clone());
        self.net_task(cx, async move { link.mute_mic(&pid, user, muted, now_ms()).await }, |this, r, _| {
            if let Err(code) = r {
                this.say(format!("Could not change the mic: {code}"));
            }
        });
    }

    fn set_pressed(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(tb) = &self.talk {
            tb.link().switch().set_pressed(on);
        }
        cx.notify();
    }

    pub(super) fn talk_panel(&self, mut main: Stateful<Div>, id: &ProjectId, hosted: bool, v: &ProjectView, cx: &mut Context<Self>) -> Stateful<Div> {
        main = main.child(Self::heading("Talkback"));
        let Some(t) = &self.talk else {
            return main.child(div().text_sm().text_color(rgb(DIM)).child("Talkback is off (no audio device, or COLLAB_AUDIO=off)."));
        };
        let l = t.link();
        let (sw, view) = (l.switch(), l.view());
        let mut row = div().flex().flex_row().flex_wrap().items_center().gap_2();
        let muted = sw.muted();
        row = row.child(self.button("mic-toggle", if muted { "Unmute mic" } else { "Mute mic" }, if muted { BUTTON } else { OK }, cx, |t, _| {
            if let Some(tb) = &t.talk {
                let s = tb.link().switch();
                s.set_muted(!s.muted());
                let m = if s.muted() { "Mic muted" } else { "Mic unmuted" };
                t.say(m);
            }
        }));
        let state = if !view.can_talk {
            if view.error.is_some() { "Mic: talkback not reachable" } else { "Mic: your role only listens" }
        } else if t.mic_device().is_none() {
            "Mic: no capture device"
        } else if sw.forced_mute() {
            "Mic: muted by the host"
        } else if muted {
            "Mic: muted"
        } else if sw.push_to_talk() {
            if sw.live() { "Mic: talking (held)" } else { "Mic: hold to talk" }
        } else {
            "Mic: open"
        };
        row = row.child(div().id("mic-state").w(px(190.0)).text_sm().text_color(rgb(if sw.live() { OK_TEXT } else { DIM })).child(state));
        let ptt = sw.push_to_talk();
        row = row.child(self.button(
            "ptt-toggle",
            if ptt { "Push to talk: on" } else { "Push to talk: off" },
            if ptt { BUTTON_ON } else { BUTTON },
            cx,
            |t, _| {
                if let Some(tb) = &t.talk {
                    let s = tb.link().switch();
                    s.set_push_to_talk(!s.push_to_talk());
                    s.set_pressed(false);
                }
            },
        ));
        row = row.child(self.button(
            "listen-toggle",
            if self.talk_deaf { "Unmute talkback" } else { "Mute talkback" },
            if self.talk_deaf { NO } else { BUTTON },
            cx,
            |t, _| {
                t.talk_deaf = !t.talk_deaf;
                if let Some(tb) = &t.talk {
                    tb.link().bus().set_all_muted(t.talk_deaf);
                }
            },
        ));
        if Self::can_manage(hosted, v) {
            let all = view.state.as_ref().is_some_and(|s| s.all_muted);
            let pid = id.clone();
            row = row.child(self.button(
                "mute-all",
                if all { "Unmute everyone" } else { "Mute everyone" },
                if all { NO } else { BUTTON },
                cx,
                move |t, cx| t.mute_mic(&pid, None, !all, cx),
            ));
        }
        if ptt {
            row = row.child(
                div()
                    .id("hold-to-talk")
                    .px_2()
                    .py(px(3.0))
                    .rounded_md()
                    .text_sm()
                    .bg(rgb(if sw.live() { OK } else { BUTTON }))
                    .text_color(rgb(TEXT))
                    .cursor(CursorStyle::PointingHand)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.set_pressed(true, cx);
                        }),
                    )
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.set_pressed(false, cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, cx| this.set_pressed(false, cx)))
                    .child("Hold to talk"),
            );
        }
        main = main.child(row);
        if let Some(e) = t.mic_error() {
            let line = if e.contains("no audio") {
                "No mic found; you can listen.".to_string()
            } else {
                format!("The mic did not open ({e}); you can listen.")
            };
            main = main.child(div().text_sm().text_color(rgb(DIM)).child(line));
        }
        main
    }

    pub(super) fn talk_person(&self, mut row: Div, id: &ProjectId, hosted: bool, v: &ProjectView, user: &UserId, cx: &mut Context<Self>) -> Div {
        let Some(t) = &self.talk else { return row };
        if user == &self.net.me() {
            return row;
        }
        let l = t.link();
        let view = l.view();
        let st = view.state.as_ref();
        let level = l.bus().stats().into_iter().find(|s| s.id == user.as_str()).map(|s| s.level).unwrap_or(0.0);
        let (word, color) = match st.and_then(|s| s.speaker(user)) {
            _ if st.is_some_and(|s| s.forced_mute(user)) => ("mic muted by host", NO),
            None => ("no mic", DIM),
            Some(sp) if !sp.live => ("mic off", DIM),
            Some(_) if level >= ACTIVE_LEVEL => ("● talking", OK_TEXT),
            Some(_) => ("mic on", OK_TEXT),
        };
        row = row.child(div().id(eid(format!("talk-{user}"))).w(px(120.0)).text_sm().text_color(rgb(color)).child(word));
        let gain = self.gain(user);
        let off = gain == 0.0;
        let u = user.clone();
        row = row.child(self.button(
            eid(format!("hear-{user}")),
            if off { "Unmute for me" } else { "Mute for me" },
            if off { NO } else { BUTTON },
            cx,
            move |t, _| {
                let g = if t.gain(&u) == 0.0 { 1.0 } else { 0.0 };
                t.set_gain(&u, g);
            },
        ));
        for (label, step) in [("−", -0.25f32), ("+", 0.25)] {
            let u = user.clone();
            row = row.child(self.button(eid(format!("vol{}-{user}", if step < 0.0 { "down" } else { "up" })), label, BUTTON, cx, move |t, _| {
                let g = (t.gain(&u) + step).clamp(0.0, 2.0);
                t.set_gain(&u, g);
            }));
        }
        row = row.child(self.volume_slider(user, gain, cx)).child(self.volume_field(user, gain, cx));
        if Self::can_manage(hosted, v) && user != &v.host {
            let muted = st.is_some_and(|s| s.muted.contains(user));
            let (pid, u) = (id.clone(), user.clone());
            row = row.child(self.button(
                eid(format!("hostmute-{user}")),
                if muted { "Unmute mic" } else { "Mute mic" },
                if muted { NO } else { BUTTON },
                cx,
                move |t, cx| t.mute_mic(&pid, Some(u.clone()), !muted, cx),
            ));
        }
        row
    }

    /// The volume as a typed percentage: click it, type, Enter applies (held to 0 to 200%), Escape leaves it.
    fn volume_field(&self, user: &UserId, gain: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let open = self.ui.focus == Focus::Volume && self.ui.volume_for.as_deref() == Some(user.as_str());
        let text: gpui::AnyElement = if open {
            div()
                .flex()
                .flex_row()
                .child(caret_text(self.ui.volume.text(), self.ui.volume.caret(), cx, |this: &mut Self, b| this.field_bounds = b))
                .child("%")
                .into_any_element()
        } else {
            volume_percent(gain).into_any_element()
        };
        let u = user.clone();
        div()
            .id(eid(format!("volume-{user}")))
            .w(px(56.0))
            .px_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(if open { BUTTON_ON } else { LINE }))
            .text_sm()
            .text_color(rgb(if open { TEXT } else { DIM }))
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus, cx);
                    if this.ui.focus == Focus::Volume && this.ui.volume_for.as_deref() == Some(u.as_str()) {
                        let at = crate::caret::index_at(this.ui.volume.text(), ev.position.x, this.field_bounds, window);
                        this.ui.volume.place(at, ev.modifiers.shift);
                        cx.notify();
                        return;
                    }
                    let pct = format!("{}", (this.gain(&u) * 100.0).round() as i32);
                    this.ui.type_volume(u.as_str(), &pct);
                    cx.notify();
                }),
            )
            .child(text)
    }

    /// The volume as a slider: 0 to 200% in steps of 25, click or drag.
    fn volume_slider(&self, user: &UserId, gain: f32, cx: &mut Context<Self>) -> Div {
        const STOPS: usize = 9;
        let at = ((gain / MAX_VOLUME) * (STOPS - 1) as f32).round() as usize;
        let mut track = div().flex().flex_row().items_center().w(px(STOPS as f32 * 8.0)).h(px(16.0));
        for k in 0..STOPS {
            let g = MAX_VOLUME * k as f32 / (STOPS - 1) as f32;
            let (a, b) = (user.clone(), user.clone());
            track = track.child(
                div()
                    .id(eid(format!("vol-{user}-{k}")))
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .cursor(CursorStyle::PointingHand)
                    .child(div().w_full().h(px(if k == at { 14.0 } else { 6.0 })).bg(rgb(if k <= at { BUTTON_ON } else { BUTTON })))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.set_gain(&a, g);
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                        if ev.pressed_button == Some(MouseButton::Left) {
                            this.set_gain(&b, g);
                            cx.notify();
                        }
                    })),
            );
        }
        track
    }

    pub(super) fn set_gain(&mut self, user: &UserId, gain: f32) {
        if let Some(t) = &self.talk {
            t.link().set_volume(user, gain);
        }
    }

    fn gain(&self, user: &UserId) -> f32 {
        self.talk.as_ref().map(|t| t.link().volume(user)).unwrap_or(1.0)
    }
}
