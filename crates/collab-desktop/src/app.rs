//! The GPUI view: a chromeless window with the project list on the left and the selected project
//! on the right. It forwards events to collab-core and draws what the library says; the rules it
//! follows are in the library and in `collab_desktop::ui`, tested there.

use collab_core::net::now_ms;
use collab_core::{JoinError, Net, Opened, Qr, Shared, Standing};
use collab_desktop::text::{chunks, link_line, link_live, role_name, short_id};
use collab_desktop::ui::{Action, EDITOR_LINK, Field, Focus, LinkKind, Mods, OPEN_VIEWER_LINK, Tab, Ui, VIEWER_LINK};
use collab_desktop::window::{Edge, controls_for};
use gpui::{
    App, ClipboardItem, Context, CursorStyle, Decorations, Div, ElementId, FocusHandle, Focusable, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Render, ResizeEdge, SharedString, Stateful, Styled, Window, div, prelude::*, px,
    rgb,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use weirdnet_songnotes::service::{PRESENCE_REFRESH_MS, RE_AUTH_MS, audit_line};
use weirdnet_songnotes::{Activity, EDITOR, ENGINEER, JoinLink, LISTENER, ProjectId, ProjectView, RoleId, VIEWER};

const BAR: f32 = 32.0;
const EDGE: f32 = 6.0;
const CORNER: f32 = 12.0;
const SIDE: f32 = 280.0;
const MODULE: f32 = 4.0;

const BG: u32 = 0x16181d;
const BAR_BG: u32 = 0x20232a;
const PANEL: u32 = 0x1c1f26;
const BUTTON: u32 = 0x2b303b;
const BUTTON_ON: u32 = 0x3d6fb6;
const OK: u32 = 0x2f7d4f;
const NO: u32 = 0x8a3a3a;
const TEXT: u32 = 0xffffff;
const DIM: u32 = 0x9aa3b2;
const OK_TEXT: u32 = 0x7fd19b;
const LINE: u32 = 0x333843;
const SELECTED: u32 = 0x2a3550;

/// What `main` hands the view.
pub struct Parts {
    pub shared: Arc<Shared>,
    pub net: Arc<Net>,
    pub rt: tokio::runtime::Handle,
    pub library_path: PathBuf,
    pub log: bool,
    pub tiling: bool,
    pub link: Option<String>,
}

pub struct Collab {
    shared: Arc<Shared>,
    net: Arc<Net>,
    rt: tokio::runtime::Handle,
    library_path: PathBuf,
    log: bool,
    tiling: bool,
    focus: FocusHandle,
    ui: Ui,
    selected: Option<ProjectId>,
    tab: Tab,
    shown: Option<(ProjectId, JoinLink, Qr)>,
    message: Option<String>,
    seen_rev: u64,
    bar_pressed: bool,
    link_addrs: bool,
}

fn eid(s: String) -> ElementId {
    ElementId::Name(s.into())
}

impl Collab {
    pub fn new(p: Parts, cx: &mut Context<Self>) -> Self {
        let mut c = Collab {
            shared: p.shared,
            net: p.net,
            rt: p.rt,
            library_path: p.library_path,
            log: p.log,
            tiling: p.tiling,
            focus: cx.focus_handle(),
            ui: Ui::default(),
            selected: None,
            tab: Tab::Share,
            shown: None,
            message: None,
            seen_rev: 0,
            bar_pressed: false,
            link_addrs: std::env::var("COLLAB_LINK_ADDRS").is_ok_and(|v| v == "1"),
        };
        c.selected = c.shared.read(|l| l.entries().first().map(|e| e.id.clone()));
        if let Some(link) = p.link {
            c.open_link(&link);
        }
        c
    }

    fn say(&mut self, m: impl Into<String>) {
        let m = m.into();
        if self.log {
            println!("collab: {m}");
        }
        self.message = Some(m);
    }

    fn open_link(&mut self, text: &str) {
        match self.shared.read(|l| l.open(text)) {
            Ok(Opened::Join(_)) => {
                self.ui.join.set(text);
                self.ui.focus = Focus::JoinLink;
                self.say("A join link: press Enter or Join to ask the host to let you in");
            }
            Ok(Opened::OwnLink(j)) => {
                self.selected = Some(j.project);
                self.say("That is a link to your own project");
            }
            Ok(Opened::Open(id, panel)) => {
                self.selected = Some(id);
                self.say(format!("Opened the {} panel", panel.name()));
            }
            Ok(Opened::UnknownProject(_)) => self.say("You are not in that project"),
            Err(e) => self.say(format!("Not a link this app opens: {e}")),
        }
    }

    /// The poll: save and redraw when the library changes; every few seconds ask hosts about
    /// waiting requests.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut n = 0u32;
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                n = n.wrapping_add(1);
                let alive = this
                    .update(cx, |this, cx| {
                        let rev = this.shared.revision();
                        if rev != this.seen_rev {
                            this.seen_rev = rev;
                            if let Err(e) = this.shared.read(|l| l.save(&this.library_path)) {
                                this.say(format!("Could not save: {e}"));
                            }
                            cx.notify();
                        }
                        if n.is_multiple_of(12) {
                            this.refresh_requests(cx);
                        }
                        if n == 1 || n.is_multiple_of((RE_AUTH_MS / 250) as u32) {
                            this.sync_joined(cx);
                        }
                        if n == 1 || n.is_multiple_of((PRESENCE_REFRESH_MS / 250) as u32) {
                            this.report_here(cx);
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    /// Run `fut` on the network runtime and hand its result to `then` on the window's thread.
    fn net_task<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        fut: impl Future<Output = T> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.rt.spawn(async move {
            let _ = tx.send(fut.await);
        });
        cx.spawn(async move |this, cx| {
            if let Ok(v) = rx.await {
                this.update(cx, |this, cx| {
                    then(this, v, cx);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Re-read each joined project from its host (the re-authorisation poll).
    fn sync_joined(&mut self, cx: &mut Context<Self>) {
        let me = self.net.me();
        let ids: Vec<ProjectId> = self.shared.read(|l| l.entries().iter().filter(|e| e.host != me).map(|e| e.id.clone()).collect());
        for id in ids {
            let (net, shared, pid) = (self.net.clone(), self.shared.clone(), id.clone());
            let before = self.shared.read(|l| l.entry(&id).map(|e| e.role.clone()));
            self.net_task(cx, async move { net.sync(&shared, &pid).await }, move |this, r, _| match r {
                Ok(Standing::Member(role)) if before.as_ref() != Some(&role) => this.say(format!("Your role in {id} is now {}", role_name(&role))),
                Ok(Standing::Out) => this.say(format!("You were removed from {id}")),
                Ok(Standing::Banned) => this.say(format!("You are banned from {id}")),
                _ => {}
            });
        }
    }

    /// Say this app is open: to the hosts of joined projects, and in the presence of hosted ones.
    fn report_here(&mut self, cx: &mut Context<Self>) {
        let me = self.net.me();
        let now = now_ms();
        let entries: Vec<(ProjectId, bool)> = self.shared.read(|l| l.entries().iter().map(|e| (e.id.clone(), e.host == me)).collect());
        for (id, hosted) in entries {
            if hosted {
                self.shared.note_here(&id, &me, "collab", Activity::Active, now);
            } else {
                let (net, shared) = (self.net.clone(), self.shared.clone());
                self.net_task(cx, async move { net.here(&shared, &id, "collab", Activity::Active).await }, |_, _, _| {});
            }
        }
    }

    fn refresh_requests(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<ProjectId> = self.shared.read(|l| l.requests().iter().map(|r| r.project.clone()).collect());
        for id in ids {
            let (net, shared, pid) = (self.net.clone(), self.shared.clone(), id.clone());
            self.net_task(cx, async move { net.refresh(&shared, &pid, now_ms()).await }, move |this, r, cx| match r {
                Ok(Standing::Member(role)) => {
                    this.selected = Some(id.clone());
                    this.say(format!("You are in, as {}", role_name(&role)));
                    this.report_here(cx);
                    this.sync_joined(cx);
                }
                Ok(Standing::Out) => this.say("The host turned the request away"),
                Ok(Standing::Banned) => this.say("You are banned from that project"),
                Ok(Standing::Pending) | Err(JoinError::Net(_)) => {}
                Err(e) => this.say(format!("Asking the host: {e}")),
            });
        }
    }

    fn act(&mut self, a: Action, cx: &mut Context<Self>) {
        match a {
            Action::Create(title) => match self.shared.write(|l| l.create(&title, now_ms())) {
                Ok(id) => {
                    self.selected = Some(id.clone());
                    self.say(format!("Created {title} ({id})"));
                    self.report_here(cx);
                }
                Err(e) => self.say(format!("Could not create it: {e}")),
            },
            Action::Join(text) => self.join(text, cx),
            Action::Paste => {
                if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    match self.ui.focus {
                        Focus::NewTitle => self.ui.title.insert(&t),
                        Focus::JoinLink => self.ui.join.insert(&t),
                        Focus::None => {}
                    }
                }
            }
            Action::Copy => {
                if let Some((_, l, _)) = &self.shown {
                    cx.write_to_clipboard(ClipboardItem::new_string(l.to_string()));
                    self.say("Link copied");
                }
            }
            Action::NewLink(kind) => self.new_link(kind),
            Action::ApproveFirst | Action::DenyFirst => {
                let Some(id) = self.selected.clone() else { return };
                if let Some(u) = self.shared.read(|l| l.pending(&id)).into_iter().next() {
                    let approve = a == Action::ApproveFirst;
                    self.decide(&id, &u, approve);
                }
            }
            Action::Move(d) => {
                let ids: Vec<ProjectId> = self.shared.read(|l| l.entries().iter().map(|e| e.id.clone()).collect());
                if ids.is_empty() {
                    return;
                }
                let at = self.selected.as_ref().and_then(|s| ids.iter().position(|i| i == s)).unwrap_or(0) as i32;
                self.selected = Some(ids[(at + d).clamp(0, ids.len() as i32 - 1) as usize].clone());
            }
            Action::Tab(t) => self.tab = t,
            Action::Quit => cx.quit(),
        }
    }

    fn join(&mut self, text: String, cx: &mut Context<Self>) {
        let link = match self.shared.read(|l| l.open(&text)) {
            Ok(Opened::Join(j)) => j,
            Ok(Opened::OwnLink(j)) => {
                self.selected = Some(j.project);
                return self.say("That is a link to your own project");
            }
            Ok(_) => return self.open_link(&text),
            Err(e) => return self.say(format!("Not a join link: {e}")),
        };
        self.say("Asking the host…");
        let (net, shared, l) = (self.net.clone(), self.shared.clone(), link.clone());
        self.net_task(cx, async move { net.join(&shared, &l, now_ms()).await }, move |this, r, cx| match r {
            Ok(Standing::Member(role)) => {
                this.selected = Some(link.project.clone());
                this.say(format!("join: in as {}", role_name(&role)));
                this.report_here(cx);
                this.sync_joined(cx);
            }
            Ok(Standing::Pending) => this.say("join: waiting for the host to let you in"),
            Ok(Standing::Out) => this.say("join: the host did not let you in"),
            Ok(Standing::Banned) => this.say("join: you are banned from that project"),
            Err(JoinError::Refused(code)) => this.say(format!("join refused: {code}")),
            Err(e) => this.say(format!("join failed: {e}")),
        });
    }

    fn new_link(&mut self, kind: LinkKind) {
        let Some(id) = self.selected.clone() else { return self.say("Select a project first") };
        if self.shared.read(|l| l.hosted(&id).is_none()) {
            return self.say("Only the host makes links here");
        }
        match self.shared.write(|l| l.share_link(&id, kind.role, kind.ttl_ms, None, kind.approval, now_ms())) {
            Ok(link) => {
                let link = if self.link_addrs { link.with_addrs(self.net.direct_addrs()) } else { link };
                self.show(id, link);
            }
            Err(e) => self.say(format!("No link: {e}")),
        }
    }

    fn show(&mut self, id: ProjectId, link: JoinLink) {
        let text = link.to_string();
        match Qr::new(&text) {
            Ok(q) => {
                if self.log {
                    println!("collab: link: {text}");
                }
                self.message = Some("Link ready: copy it, or let them scan the code".into());
                self.shown = Some((id, link, q));
            }
            Err(e) => self.say(format!("The link is too long for a QR code: {e}")),
        }
    }

    fn decide(&mut self, id: &ProjectId, u: &weirdnet_songnotes::UserId, approve: bool) {
        let r = self.shared.write(|l| if approve { l.approve(id, u, now_ms()) } else { l.deny(id, u, now_ms()) });
        match r {
            Ok(()) => self.say(format!("{} {}", if approve { "Let in" } else { "Turned away" }, short_id(u))),
            Err(e) => self.say(format!("Could not: {e}")),
        }
    }

    // ---- small parts --------------------------------------------------------------------------

    fn control(&self, label: &'static str, cx: &mut Context<Self>, act: fn(&mut Window, &mut App)) -> impl IntoElement {
        div()
            .id(label)
            .w(px(40.0))
            .h(px(BAR))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(TEXT))
            .hover(|s| s.bg(rgb(0x3a3f4b)))
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    act(window, cx);
                }),
            )
            .child(label)
    }

    fn button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        color: u32,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .px_2()
            .py(px(3.0))
            .rounded_md()
            .text_sm()
            .bg(rgb(color))
            .text_color(rgb(TEXT))
            .hover(|s| s.opacity(0.85))
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus, cx);
                    act(this, cx);
                    cx.notify();
                }),
            )
            .child(label.into())
    }

    fn field(&self, id: &'static str, f: &Field, which: Focus, placeholder: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.ui.focus == which;
        let (text, color) = if f.text().is_empty() && !focused { (placeholder.to_string(), DIM) } else { (f.text().to_string(), TEXT) };
        div()
            .id(id)
            .w_full()
            .px_2()
            .py(px(4.0))
            .rounded_md()
            .border_1()
            .border_color(rgb(if focused { BUTTON_ON } else { LINE }))
            .bg(rgb(BG))
            .text_sm()
            .text_color(rgb(color))
            .overflow_hidden()
            .whitespace_nowrap()
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus, cx);
                    this.ui.focus = which;
                    cx.notify();
                }),
            )
            .child(if focused { format!("{text}▏") } else { text })
    }

    fn heading(s: impl Into<SharedString>) -> Div {
        div().pt_2().text_xs().text_color(rgb(DIM)).child(s.into())
    }

    fn edge(&self, e: Edge, cx: &mut Context<Self>) -> impl IntoElement {
        let (cursor, base, resize) = match e {
            Edge::Top => (CursorStyle::ResizeUpDown, div().w_full().h(px(EDGE)).top_0().left_0(), ResizeEdge::Top),
            Edge::Bottom => (CursorStyle::ResizeUpDown, div().w_full().h(px(EDGE)).bottom_0().left_0(), ResizeEdge::Bottom),
            Edge::Left => (CursorStyle::ResizeLeftRight, div().h_full().w(px(EDGE)).left_0().top_0(), ResizeEdge::Left),
            Edge::Right => (CursorStyle::ResizeLeftRight, div().h_full().w(px(EDGE)).right_0().top_0(), ResizeEdge::Right),
            Edge::TopLeft => (CursorStyle::ResizeUpLeftDownRight, div().w(px(CORNER)).h(px(CORNER)).top_0().left_0(), ResizeEdge::TopLeft),
            Edge::TopRight => (CursorStyle::ResizeUpRightDownLeft, div().w(px(CORNER)).h(px(CORNER)).top_0().right_0(), ResizeEdge::TopRight),
            Edge::BottomLeft => (CursorStyle::ResizeUpRightDownLeft, div().w(px(CORNER)).h(px(CORNER)).bottom_0().left_0(), ResizeEdge::BottomLeft),
            Edge::BottomRight => {
                (CursorStyle::ResizeUpLeftDownRight, div().w(px(CORNER)).h(px(CORNER)).bottom_0().right_0(), ResizeEdge::BottomRight)
            }
        };
        base.absolute().cursor(cursor).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |_, _: &MouseDownEvent, window, _| {
                window.start_window_resize(resize);
            }),
        )
    }

    // ---- the sections -------------------------------------------------------------------------

    fn title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let controls = controls_for(self.tiling);
        let mut bar = div()
            .id("bar")
            .w_full()
            .h(px(BAR))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .bg(rgb(BAR_BG))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, _| {
                    if ev.click_count == 2 {
                        this.bar_pressed = false;
                        window.zoom_window();
                    } else {
                        this.bar_pressed = true;
                    }
                }),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| this.bar_pressed = false))
            .child(div().flex_1().pl(px(12.0)).text_color(rgb(DIM)).child("SongNotes collab"));
        if controls.minimize {
            bar = bar.child(self.control("–", cx, |w, _| w.minimize_window()));
        }
        if controls.maximize {
            bar = bar.child(self.control("□", cx, |w, _| w.zoom_window()));
        }
        if controls.close {
            bar = bar.child(self.control("×", cx, |_, cx| cx.quit()));
        }
        bar
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let me = self.net.me();
        let (entries, requests) =
            self.shared.read(|l| (l.entries().into_iter().cloned().collect::<Vec<_>>(), l.requests().into_iter().cloned().collect::<Vec<_>>()));
        let mut side = div()
            .id("side")
            .w(px(SIDE))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .bg(rgb(PANEL))
            .overflow_y_scroll()
            .child(div().text_xs().text_color(rgb(DIM)).child(format!("You: {}", short_id(&me))))
            .child(Self::heading("Projects"));
        for e in &entries {
            let sel = self.selected.as_ref() == Some(&e.id);
            let id = e.id.clone();
            let who = if e.host == me { "you host".to_string() } else { format!("{} · host {}", role_name(&e.role), short_id(&e.host)) };
            side = side.child(
                div()
                    .id(eid(format!("p-{}", e.id)))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(if sel { SELECTED } else { PANEL }))
                    .hover(|s| s.bg(rgb(SELECTED)))
                    .cursor(CursorStyle::PointingHand)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            this.selected = Some(id.clone());
                            cx.notify();
                        }),
                    )
                    .child(div().text_sm().text_color(rgb(TEXT)).child(e.title.clone()))
                    .child(div().text_xs().text_color(rgb(DIM)).child(who)),
            );
        }
        if entries.is_empty() {
            side = side.child(div().text_sm().text_color(rgb(DIM)).child("None yet"));
        }
        side = side.child(self.field("title", &self.ui.title, Focus::NewTitle, "New project title (Ctrl+N)", cx)).child(self.button(
            "create",
            "Create",
            BUTTON,
            cx,
            |this, cx| {
                let t = this.ui.title.take();
                this.ui.focus = Focus::None;
                if t.is_empty() {
                    this.ui.focus = Focus::NewTitle;
                } else {
                    this.act(Action::Create(t), cx);
                }
            },
        ));
        if !requests.is_empty() {
            side = side.child(Self::heading("Waiting for a host"));
            for r in &requests {
                side = side.child(div().px_2().text_sm().text_color(rgb(DIM)).child(format!(
                    "{} · host {}",
                    r.title.clone().unwrap_or_else(|| r.project.to_string()),
                    short_id(&r.host)
                )));
            }
        }
        side.child(Self::heading("Join")).child(self.field("join", &self.ui.join, Focus::JoinLink, "Paste a link (Ctrl+J, Ctrl+V)", cx)).child(
            self.button("join-btn", "Join", BUTTON, cx, |this, cx| {
                let t = this.ui.join.take();
                this.ui.focus = Focus::None;
                if !t.is_empty() {
                    this.act(Action::Join(t), cx);
                }
            }),
        )
    }

    fn qr(q: &Qr) -> impl IntoElement {
        let mut code = div().flex_none().flex().flex_col().p(px(MODULE * 4.0)).bg(rgb(0xffffff));
        for y in 0..q.width {
            let mut row = div().flex().flex_row();
            for x in 0..q.width {
                row = row.child(div().w(px(MODULE)).h(px(MODULE)).bg(rgb(if q.is_dark(x, y) { 0x000000 } else { 0xffffff })));
            }
            code = code.child(row);
        }
        code
    }

    fn project(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut main = div().id("main").flex_1().h_full().flex().flex_col().gap_2().p_3().overflow_y_scroll();
        let Some(id) = self.selected.clone() else {
            return main.child(div().text_color(rgb(DIM)).child("Create a project, or paste a link someone sent you to join theirs."));
        };
        let Some(entry) = self.shared.read(|l| l.entry(&id).cloned()) else {
            return main.child(div().text_color(rgb(DIM)).child("That project is gone."));
        };
        let hosted = self.shared.read(|l| l.hosted(&id).is_some());
        main = main.child(div().text_xl().text_color(rgb(TEXT)).child(entry.title.clone())).child(div().text_sm().text_color(rgb(DIM)).child(
            if hosted {
                format!("You host this project · {}", entry.id)
            } else {
                format!("{} · host {}", role_name(&entry.role), short_id(&entry.host))
            },
        ));
        let tab = self.tab_for(hosted);
        let mut tabs = div().flex().flex_row().gap_1().pb_1().border_b_1().border_color(rgb(LINE));
        for (t, label) in [(Tab::Share, "Share (Ctrl+1)"), (Tab::People, "People (Ctrl+2)"), (Tab::Activity, "Activity (Ctrl+3)")] {
            if t == Tab::Share && !hosted {
                continue;
            }
            tabs = tabs
                .child(self.button(eid(format!("tab-{label}")), label, if t == tab { BUTTON_ON } else { BUTTON }, cx, move |this, _| this.tab = t));
        }
        main = main.child(tabs);
        let now = now_ms();
        let view = if hosted { self.shared.view_for(&id, &self.net.me(), now).ok() } else { self.shared.view(&id) };
        match tab {
            Tab::Share => self.share(main, &id, now, cx),
            Tab::People => self.people(main, &id, hosted, view.as_ref(), cx),
            Tab::Activity => self.activity(main, view.as_ref()),
        }
    }

    fn tab_for(&self, hosted: bool) -> Tab {
        if self.tab == Tab::Share && !hosted { Tab::People } else { self.tab }
    }

    fn name(&self, u: &weirdnet_songnotes::UserId) -> String {
        if *u == self.net.me() { "you".into() } else { short_id(u) }
    }

    fn people(&self, mut main: Stateful<Div>, id: &ProjectId, hosted: bool, view: Option<&ProjectView>, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(v) = view else {
            return main.child(div().text_sm().text_color(rgb(DIM)).child("Asking the host who is here…"));
        };
        main = main.child(Self::heading(format!("People ({})", v.people.len())));
        for p in &v.people {
            let apps = if p.apps.is_empty() {
                "offline".to_string()
            } else {
                p.apps
                    .iter()
                    .map(|h| format!("in {}{}", h.app, if h.activity == Activity::Idle { " (idle)" } else { "" }))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let mut row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(div().w(px(110.0)).text_sm().text_color(rgb(TEXT)).child(self.name(&p.user)))
                .child(div().w(px(80.0)).text_sm().text_color(rgb(TEXT)).child(role_name(&p.role)))
                .child(div().w(px(180.0)).text_sm().text_color(rgb(if p.apps.is_empty() { DIM } else { OK_TEXT })).child(apps));
            if hosted && p.user != v.host {
                for r in [EDITOR, ENGINEER, VIEWER, LISTENER] {
                    if p.role.as_str() == r {
                        continue;
                    }
                    let (pid, u) = (id.clone(), p.user.clone());
                    row = row.child(self.button(
                        eid(format!("role-{}-{r}", p.user)),
                        format!("→ {}", role_name(&RoleId::new(r))),
                        BUTTON,
                        cx,
                        move |t, _| match t.shared.write(|l| l.set_role(&pid, &u, r, now_ms())) {
                            Ok(()) => t.say(format!("{} is now {}", short_id(&u), role_name(&RoleId::new(r)))),
                            Err(e) => t.say(format!("Could not change the role: {e}")),
                        },
                    ));
                }
                let (pid, u) = (id.clone(), p.user.clone());
                row = row.child(self.button(eid(format!("kick-{}", p.user)), "Remove", NO, cx, move |t, _| {
                    match t.shared.write(|l| l.kick(&pid, &u, now_ms())) {
                        Ok(()) => t.say(format!("Removed {}", short_id(&u))),
                        Err(e) => t.say(format!("Could not remove: {e}")),
                    }
                }));
                let (pid, u) = (id.clone(), p.user.clone());
                row = row.child(self.button(eid(format!("ban-{}", p.user)), "Ban", NO, cx, move |t, _| {
                    match t.shared.write(|l| l.ban(&pid, &u, now_ms())) {
                        Ok(()) => t.say(format!("Banned {}", short_id(&u))),
                        Err(e) => t.say(format!("Could not ban: {e}")),
                    }
                }));
            }
            main = main.child(row);
        }
        main
    }

    fn activity(&self, mut main: Stateful<Div>, view: Option<&ProjectView>) -> Stateful<Div> {
        let Some(v) = view else {
            return main.child(div().text_sm().text_color(rgb(DIM)).child("Asking the host…"));
        };
        let note = if v.audit_verifies() { "every entry is signed by whoever acted" } else { "some entries fail their signature" };
        let scope = if v.host == self.net.me() { "All activity" } else { "Activity you are part of" };
        main = main.child(Self::heading(format!("{scope} ({}) · {note}", v.audit.len())));
        let now = now_ms();
        for e in v.audit.iter().rev() {
            let ago = collab_desktop::text::ago(e.at_ms, now);
            main = main.child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().w(px(90.0)).text_xs().text_color(rgb(DIM)).child(ago))
                    .child(div().text_sm().text_color(rgb(TEXT)).child(audit_line(e, |u| self.name(u)))),
            );
        }
        main
    }

    fn share(&self, mut main: Stateful<Div>, id: &ProjectId, now: i64, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = id.clone();
        let links = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(self.button("l-viewer", "Viewer link, you approve (Ctrl+L)", BUTTON_ON, cx, |t, _| t.new_link(VIEWER_LINK)))
            .child(self.button("l-open", "Viewer link, open for 1 h (Ctrl+Shift+L)", BUTTON, cx, |t, _| t.new_link(OPEN_VIEWER_LINK)))
            .child(self.button("l-editor", "Editor link (Ctrl+E)", BUTTON, cx, |t, _| t.new_link(EDITOR_LINK)));
        main = main.child(Self::heading("Share")).child(links);
        if let Some((pid, link, q)) = &self.shown
            && pid == &id
        {
            main = main.child(
                div().flex().flex_row().gap_3().child(Self::qr(q)).child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(chunks(&link.to_string(), 44).into_iter().map(|c| div().text_xs().text_color(rgb(TEXT)).child(c)))
                        .child(div().flex().child(self.button("copy", "Copy link (Ctrl+C)", BUTTON, cx, |t, cx| t.act(Action::Copy, cx)))),
                ),
            );
        }
        let pending = self.shared.read(|l| l.pending(&id));
        main = main.child(Self::heading(format!("Waiting for you ({})", pending.len())));
        for u in pending {
            let (a, d) = ((id.clone(), u.clone()), (id.clone(), u.clone()));
            main = main.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().text_sm().text_color(rgb(TEXT)).child(short_id(&u)))
                    .child(self.button(eid(format!("ok-{u}")), "Let in (Ctrl+A)", OK, cx, move |t, _| t.decide(&a.0, &a.1, true)))
                    .child(self.button(eid(format!("no-{u}")), "Turn away (Ctrl+D)", NO, cx, move |t, _| t.decide(&d.0, &d.1, false))),
            );
        }
        let links: Vec<_> = self.shared.read(|l| l.links(&id).into_iter().cloned().collect());
        main = main.child(Self::heading(format!("Links ({})", links.len())));
        for s in links {
            let live = link_live(&s, now);
            let inv = s.invite.id.clone();
            let mut row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().text_sm().text_color(rgb(if live { TEXT } else { DIM })).child(link_line(&s, now)));
            if live {
                let (pid, i2) = (id.clone(), inv.clone());
                row = row.child(self.button(eid(format!("show-{inv}")), "Show", BUTTON, cx, move |t, _| {
                    let l = t.shared.read(|l| l.link_for(&pid, &i2));
                    let l = if t.link_addrs { l.with_addrs(t.net.direct_addrs()) } else { l };
                    t.show(pid.clone(), l);
                }));
                let (pid, i2) = (id.clone(), inv.clone());
                row = row.child(self.button(eid(format!("revoke-{inv}")), "Revoke", NO, cx, move |t, _| {
                    match t.shared.write(|l| l.revoke_link(&pid, &i2, false, now_ms())) {
                        Ok(_) => {
                            if t.shown.as_ref().is_some_and(|(_, l, _)| l.invite == i2) {
                                t.shown = None;
                            }
                            t.say("Link revoked");
                        }
                        Err(e) => t.say(format!("Could not revoke: {e}")),
                    }
                }));
            }
            main = main.child(row);
        }
        main
    }
}

impl Focusable for Collab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Collab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .id("root")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                let k = &ev.keystroke;
                let m = Mods { ctrl: k.modifiers.control, shift: k.modifiers.shift };
                if let Some(a) = this.ui.key(&k.key, k.key_char.as_deref(), m) {
                    this.act(a, cx);
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.ui.focus = Focus::None;
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, _| {
                if this.bar_pressed && ev.pressed_button == Some(MouseButton::Left) {
                    this.bar_pressed = false;
                    window.start_window_move();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .child(self.title_bar(cx))
            .child(div().flex_1().min_h_0().flex().flex_row().child(self.sidebar(cx)).child(self.project(cx)))
            .child(div().flex_none().px_3().py_1().text_sm().text_color(rgb(DIM)).child(self.message.clone().unwrap_or_default()));
        if !window.is_maximized() && matches!(window.window_decorations(), Decorations::Client { .. }) {
            for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right, Edge::TopLeft, Edge::TopRight, Edge::BottomLeft, Edge::BottomRight] {
                root = root.child(self.edge(e, cx));
            }
        }
        root
    }
}
