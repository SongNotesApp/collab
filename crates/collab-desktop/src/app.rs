//! The GPUI view: a chromeless window with the project list on the left and the selected project
//! on the right. It forwards events to collab-core and draws what the library says; the rules it
//! follows are in the library and in `collab_desktop::ui`, tested there.

use crate::caret::{caret_text, index_at};
use collab_core::net::now_ms;
use collab_core::{JoinError, Net, Opened, Qr, Shared, Standing};
use collab_desktop::text::{chip_word, chunks, grant_line, link_line, link_live, next_override, override_word, role_name, short_id};
use collab_desktop::ui::{Action, EDITOR_LINK, Field, Focus, LinkKind, Mods, OPEN_VIEWER_LINK, Tab, Ui, VIEWER_LINK};
use collab_desktop::window::{Edge, controls_for};
use gpui::{
    App, ClipboardItem, Context, CursorStyle, Div, ElementId, FocusHandle, Focusable, Image, ImageFormat, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Render, ResizeEdge, SharedString, Stateful, Styled, Window, anchored, deferred, div,
    img, point, prelude::*, px, rgb,
};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

/// The logo slot (`branding/icon.svg` at the repo root), drawn at the start of the title bar. See `branding/README.md`.
fn logo() -> Arc<Image> {
    static LOGO: LazyLock<Arc<Image>> =
        LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!("../../../branding/icon.svg").to_vec())));
    LOGO.clone()
}
use weirdnet_collab::{ConsentGrant, Ctx, Duration as ConsentDuration, Effect, Permission, RecordId, Subject};
use weirdnet_songnotes::service::{PRESENCE_REFRESH_MS, RE_AUTH_MS, audit_line, decision_word, why_lines};
use weirdnet_songnotes::{Activity, ConsentRequest, EDITOR, JoinLink, ProjectId, ProjectView, RoleId, UserId};

const BAR: f32 = 32.0;
const EDGE: f32 = 6.0;
const CORNER: f32 = 12.0;
const SIDE: f32 = 280.0;
const MODULE: f32 = 4.0;

// The colours are the shared SongNotes theme tokens (vendor/songnotes-theme), named here for what they do in this window.
use songnotes_theme as theme;
const BG: u32 = theme::INK;
const BAR_BG: u32 = theme::BAR;
const PANEL: u32 = theme::PANEL;
const BUTTON: u32 = theme::SURFACE;
const BUTTON_ON: u32 = theme::ACCENT_ON;
const HOVER: u32 = theme::SURFACE_HI;
const OK: u32 = theme::OK_SURFACE;
const NO: u32 = theme::REC_SURFACE;
const TEXT: u32 = theme::TEXT;
const DIM: u32 = theme::TEXT_DIM;
const OK_TEXT: u32 = theme::JADE;
const FAILED_TEXT: u32 = theme::MAGENTA;
const LINE: u32 = theme::LINE;
const SELECTED: u32 = theme::SURFACE_HI;

mod social;
mod talk;

/// The reactions the chat offers.
const REACTIONS: [&str; 4] = ["👍", "❤", "😂", "🎵"];

/// What `main` hands the view.
pub struct Parts {
    pub shared: Arc<Shared>,
    pub net: Arc<Net>,
    pub rt: tokio::runtime::Handle,
    pub library_path: PathBuf,
    pub contacts_path: PathBuf,
    pub name: String,
    pub directory: Option<collab_core::Directory>,
    pub log: bool,
    pub tiling: bool,
    pub link: Option<String>,
    pub registry: Option<weirdnet_songnotes::local::Registry>,
    pub talk: Option<collab_core::talk::Talkback>,
}

pub struct Collab {
    /// Where the focused field's text was last laid out (for a click that places the caret).
    field_bounds: gpui::Bounds<gpui::Pixels>,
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
    perm_person: Option<UserId>,
    why: Option<String>,
    notified: std::collections::BTreeSet<String>,
    contacts_path: PathBuf,
    my_name: String,
    directory: Option<collab_core::Directory>,
    contacts_open: bool,
    /// Whose role list is open (one at a time; a pick or a click elsewhere closes it).
    role_menu: Option<UserId>,
    contact: Option<UserId>,
    saved_contacts: Option<weirdnet_contacts::Snapshot>,
    presences: std::collections::BTreeMap<UserId, Option<weirdnet_contacts::PresenceView>>,
    presence_seq: u64,
    show_my_qr: bool,
    registry: Option<weirdnet_songnotes::local::Registry>,
    registered: Option<weirdnet_songnotes::local::Registered>,
    stage_status: std::collections::BTreeMap<(String, String), String>,
    raise: bool,
    talk: Option<collab_core::talk::Talkback>,
    talk_deaf: bool,
    talk_sig: String,
}

/// What a chip does when clicked.
type OnClick = Box<dyn Fn(&mut Collab, &mut Context<Collab>)>;
/// An answer to a consent question: `Some((once or always, all streams))` is yes, `None` no.
type Yes = Option<(ConsentDuration, bool)>;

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
            field_bounds: Default::default(),
            link_addrs: std::env::var("COLLAB_LINK_ADDRS").is_ok_and(|v| v == "1"),
            perm_person: None,
            why: None,
            notified: Default::default(),
            contacts_path: p.contacts_path,
            my_name: p.name,
            directory: p.directory,
            contacts_open: false,
            role_menu: None,
            contact: None,
            saved_contacts: None,
            presences: Default::default(),
            presence_seq: 0,
            show_my_qr: false,
            registry: p.registry,
            registered: None,
            stage_status: Default::default(),
            raise: false,
            talk: p.talk,
            talk_deaf: false,
            talk_sig: String::new(),
        };
        c.saved_contacts = Some(c.shared.contacts().snapshot());
        c.announce_messages(false);
        c.set_online();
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
                use weirdnet_songnotes::Panel;
                self.selected = Some(id);
                self.contacts_open = false;
                self.tab = match panel {
                    Panel::People => Tab::People,
                    Panel::Chat => Tab::Chat,
                    Panel::Settings | Panel::Stage => Tab::Permissions,
                    _ => self.tab,
                };
                self.say(format!("Opened the {} panel", panel.name()));
            }
            Ok(Opened::UnknownProject(_)) => self.say("You are not in that project"),
            Err(e) => self.say(format!("Not a link this app opens: {e}")),
        }
    }

    /// The poll: save and redraw when the library changes; every few seconds ask hosts about
    /// waiting requests.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        crate::x11_chromeless::apply();
        cx.spawn(async move |this, cx| {
            let mut n = 0u32;
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                n = n.wrapping_add(1);
                let alive = this
                    .update(cx, |this, cx| {
                        if n == 1 {
                            crate::x11_chromeless::apply();
                        }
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
                        if n.is_multiple_of(4) {
                            this.pull_chats(cx);
                            this.save_contacts(cx);
                        }
                        if n.is_multiple_of(8) {
                            this.deliver(cx);
                        }
                        if n == 2 || n.is_multiple_of(40) {
                            this.refresh_contacts(cx);
                        }
                        if n == 3 || n.is_multiple_of(80) {
                            this.directory_tick(cx);
                        }
                        if n == 1 || n.is_multiple_of((PRESENCE_REFRESH_MS / 250) as u32) {
                            this.report_here(cx);
                        }
                        if this.registered.is_none() && n >= 2 {
                            this.register_local();
                        }
                        this.local_events(cx);
                        if n.is_multiple_of(4) {
                            this.talk_tick(cx);
                        }
                        this.talk_redraw(cx);
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    /// List this app in the local registry once it listens, so stage apps on this machine can
    /// find it.
    fn register_local(&mut self) {
        let Some(reg) = &self.registry else { return };
        let addrs = self.net.direct_addrs();
        if addrs.is_empty() {
            return;
        }
        let entry = weirdnet_songnotes::local::Entry {
            instance: format!("collab-{}", std::process::id()),
            app: weirdnet_songnotes::local::COLLAB_APP.into(),
            pid: std::process::id(),
            peer: self.net.me().to_string(),
            addrs,
            since_ms: now_ms() as u64,
        };
        match reg.register(&entry) {
            Ok(g) => {
                if self.log {
                    println!("collab: listed for stage apps in {}", reg.dir().display());
                }
                self.registered = Some(g);
            }
            Err(e) => {
                self.say(format!("Could not list this app for stage apps: {e}"));
                self.registry = None;
            }
        }
    }

    /// What stage apps asked for: open a panel (and come to the front), or a status line.
    fn local_events(&mut self, cx: &mut Context<Self>) {
        let events = self.net.local_events();
        for e in events {
            match e {
                collab_core::local::LocalEvent::Open(link) => {
                    if self.log {
                        println!("collab: a stage app opens {link}");
                    }
                    self.open_link(&link);
                    cx.activate(true);
                    self.raise = true;
                }
                collab_core::local::LocalEvent::Status { app, project, line } => {
                    if self.log {
                        println!("collab: {app} in {project}: {line}");
                    }
                    self.stage_status.insert((project, app), line);
                }
            }
            cx.notify();
        }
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
            Action::Say(text) => self.say_chat(text, cx),
            Action::Contacts => {
                self.contacts_open = !self.contacts_open;
                if self.contacts_open {
                    self.ui.focus = Focus::AddContact;
                    if self.log {
                        println!("collab: contact link: {}", self.my_contact_link().to_uri());
                    }
                    self.refresh_contacts(cx);
                }
            }
            Action::AddContact(text) => self.add_contact(&text, cx),
            Action::Dm(text) => self.send_dm(text, cx),
            Action::Volume(user, text) => match (UserId::parse(&user), collab_core::text::typed_volume(&text)) {
                (Ok(u), Ok((gain, held))) => {
                    self.set_gain(&u, gain);
                    let pct = collab_core::text::volume_percent(gain);
                    self.say(if held {
                        format!("{} limited to {pct} (allowed 0 to 200%)", self.name(&u))
                    } else {
                        format!("{} at {pct}", self.name(&u))
                    });
                }
                (_, Err(e)) => self.say(e),
                (Err(e), _) => self.say(e.to_string()),
            },
            Action::Paste => {
                if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    match self.ui.focus {
                        Focus::NewTitle => self.ui.title.insert(&t),
                        Focus::JoinLink => self.ui.join.insert(&t),
                        Focus::Chat => self.ui.chat.insert(&t),
                        Focus::AddContact => self.ui.add_contact.insert(&t),
                        Focus::Dm => self.ui.dm.insert(&t),
                        Focus::Volume => self.ui.volume.insert(&t),
                        Focus::None => {}
                    }
                }
            }
            Action::Copy if self.contacts_open => {
                cx.write_to_clipboard(ClipboardItem::new_string(self.my_contact_link().to_uri()));
                self.say("Contact link copied");
            }
            Action::Copy => {
                if let Some((_, l, _)) = &self.shown {
                    cx.write_to_clipboard(ClipboardItem::new_string(l.to_string()));
                    self.say("Link copied");
                }
            }
            Action::NewLink(kind) => self.new_link(kind),
            Action::ApproveFirst if self.tab == Tab::Permissions => self.first_question(Some((ConsentDuration::Always, false)), cx),
            Action::DenyFirst if self.tab == Tab::Permissions => self.first_question(None, cx),
            Action::OnceFirst => self.first_question(Some((ConsentDuration::Once, false)), cx),
            Action::RevokeFirst => self.first_grant(cx),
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
            .hover(|s| s.bg(rgb(HOVER)))
            .cursor(CursorStyle::PointingHand)
            .window_control_area(match label {
                "–" => gpui::WindowControlArea::Min,
                "□" => gpui::WindowControlArea::Max,
                _ => gpui::WindowControlArea::Close,
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    act(window, cx);
                }),
            )
            .child(label)
    }

    /// The title bar buttons, as (before the logo, after the title): the traditional order on macOS (close, minimize, maximize, at the
    /// left), minimize, maximize and close at the right elsewhere.
    fn window_buttons(&self, minimize: bool, maximize: bool, close: bool, cx: &mut Context<Self>) -> (Vec<gpui::AnyElement>, Vec<gpui::AnyElement>) {
        let mut v: Vec<gpui::AnyElement> = vec![];
        if cfg!(target_os = "macos") {
            if close {
                v.push(self.control("×", cx, |_, cx| cx.quit()).into_any_element());
            }
            if minimize {
                v.push(self.control("–", cx, |w, _| w.minimize_window()).into_any_element());
            }
            if maximize {
                v.push(self.control("□", cx, |w, _| w.zoom_window()).into_any_element());
            }
            (v, vec![])
        } else {
            if minimize {
                v.push(self.control("–", cx, |w, _| w.minimize_window()).into_any_element());
            }
            if maximize {
                v.push(self.control("□", cx, |w, _| w.zoom_window()).into_any_element());
            }
            if close {
                v.push(self.control("×", cx, |_, cx| cx.quit()).into_any_element());
            }
            (vec![], v)
        }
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
            .text_color(rgb(theme::text_on(color)))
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
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus, cx);
                    if this.ui.focus == which {
                        let bounds = this.field_bounds;
                        if let Some(f) = this.ui.focused() {
                            let at = index_at(f.text(), ev.position.x, bounds, window);
                            f.place(at, ev.modifiers.shift);
                        }
                    }
                    this.ui.focus = which;
                    cx.notify();
                }),
            )
            .child(if focused { caret_text(f.text(), f.caret(), cx, |this: &mut Self, b| this.field_bounds = b) } else { text.into_any_element() })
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
            .window_control_area(gpui::WindowControlArea::Drag)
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
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| this.bar_pressed = false));
        let (lead, trail) = self.window_buttons(controls.minimize, controls.maximize, controls.close, cx);
        bar = bar.children(lead);
        let bar = bar
            .child(img(logo()).flex_none().ml(px(8.0)).size(px(18.0)))
            .child(div().flex_none().pl(px(8.0)).text_color(rgb(DIM)).child("SongNotes collab"))
            .child(version_label())
            .child(div().flex_1());
        bar.children(trail)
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
            .child({
                let n = self.shared.contacts().requests().len();
                let label = if n > 0 { format!("Contacts (Ctrl+K) · {n} new") } else { "Contacts (Ctrl+K)".to_string() };
                self.button("contacts-btn", label, if self.contacts_open { BUTTON_ON } else { BUTTON }, cx, |t, cx| t.act(Action::Contacts, cx))
            })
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
                            this.contacts_open = false;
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
        for (t, label) in [
            (Tab::Share, "Share (Ctrl+1)"),
            (Tab::People, "People (Ctrl+2)"),
            (Tab::Activity, "Activity (Ctrl+3)"),
            (Tab::Permissions, "Permissions (Ctrl+4)"),
            (Tab::Chat, "Chat (Ctrl+5)"),
        ] {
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
            Tab::Permissions => self.permissions(main, &id, hosted, view.as_ref(), cx),
            Tab::Chat => self.chat(main, &id, hosted, cx),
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
        main = self.talk_panel(main, id, hosted, v, cx);
        main = main.child(Self::heading(format!("People ({})", v.people.len())));
        for ((_, app), line) in self.stage_status.range((id.to_string(), String::new())..).take_while(|((p, _), _)| *p == id.as_str()) {
            main = main.child(div().text_sm().text_color(rgb(OK_TEXT)).child(format!("Your {app}: {line}")));
        }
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
            row = self.talk_person(row, id, hosted, v, &p.user, cx);
            if hosted && p.user != v.host {
                row = row.child(self.role_list(id, &p.user, &p.role, cx));
                let (pid, u) = (id.clone(), p.user.clone());
                row = row.child(self.button(eid(format!("kick-{}", p.user)), "Remove", NO, cx, move |t, _| {
                    match t.shared.write(|l| l.kick(&pid, &u, now_ms())) {
                        Ok(()) => t.say(format!("Removed {}", short_id(&u))),
                        Err(e) => t.say(format!("Could not remove: {e}")),
                    }
                }));
                let (pid, u) = (id.clone(), p.user.clone());
                row = row.child(self.button(eid(format!("ban-{}", p.user)), "Ban", NO, cx, move |t, _| match t.shared.ban(&pid, &u, now_ms()) {
                    Ok(()) => t.say(format!("Banned {}", short_id(&u))),
                    Err(e) => t.say(format!("Could not ban: {e}")),
                }));
            }
            main = main.child(row);
        }
        main
    }

    /// A person's role as a list: the button shows it and opens the roles under it; a pick changes it.
    fn role_list(&self, id: &ProjectId, user: &UserId, role: &RoleId, cx: &mut Context<Self>) -> Div {
        let open = self.role_menu.as_ref() == Some(user);
        let who = user.clone();
        let mut d = div().flex().flex_col().child(self.button(
            eid(format!("role-{user}")),
            format!("Role: {} ▾", role_name(role)),
            if open { BUTTON_ON } else { BUTTON },
            cx,
            move |t, _| t.role_menu = if t.role_menu.as_ref() == Some(&who) { None } else { Some(who.clone()) },
        ));
        if open {
            let mut list =
                div().flex().flex_col().min_w(px(110.0)).p_1().gap(px(2.0)).rounded_md().bg(rgb(BAR_BG)).border_1().border_color(rgb(LINE));
            for r in collab_core::text::ASSIGNABLE_ROLES {
                let (pid, u) = (id.clone(), user.clone());
                list = list.child(self.button(
                    eid(format!("role-{user}-{r}")),
                    role_name(&RoleId::new(r)),
                    if role.as_str() == r { BUTTON_ON } else { BUTTON },
                    cx,
                    move |t, _| {
                        t.role_menu = None;
                        match t.shared.write(|l| l.set_role(&pid, &u, r, now_ms())) {
                            Ok(()) => t.say(format!("{} is now {}", short_id(&u), role_name(&RoleId::new(r)))),
                            Err(e) => t.say(format!("Could not change the role: {e}")),
                        }
                    },
                ));
            }
            d = d.child(deferred(anchored().offset(point(px(0.0), px(26.0))).snap_to_window().child(list)).with_priority(1));
        }
        d
    }

    // ---- chat (C4b) ---------------------------------------------------------------------------

    fn say_chat(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone() else { return self.say("Select a project first") };
        let (net, shared, pid) = (self.net.clone(), self.shared.clone(), id.clone());
        self.net_task(cx, async move { net.say(&shared, &pid, &text, now_ms()).await }, move |this, r, cx| match r {
            Ok(()) => {
                this.say("chat: sent");
                this.pull_chats(cx);
            }
            Err(JoinError::Refused(code)) => this.say(format!("chat refused: {code}")),
            Err(e) => this.say(format!("chat failed: {e}")),
        });
    }

    fn react(&mut self, id: &ProjectId, msg: RecordId, reaction: &'static str, on: bool, cx: &mut Context<Self>) {
        let (net, shared, pid) = (self.net.clone(), self.shared.clone(), id.clone());
        self.net_task(cx, async move { net.react(&shared, &pid, &msg, reaction, on, now_ms()).await }, move |this, r, cx| match r {
            Ok(()) => {
                this.say(format!("chat: {} {reaction}", if on { "reacted" } else { "took back" }));
                this.pull_chats(cx);
            }
            Err(e) => this.say(format!("Could not react: {e}")),
        });
    }

    fn unsay(&mut self, id: &ProjectId, msg: RecordId, cx: &mut Context<Self>) {
        let (net, shared, pid) = (self.net.clone(), self.shared.clone(), id.clone());
        self.net_task(cx, async move { net.unsay(&shared, &pid, &msg, now_ms()).await }, move |this, r, cx| match r {
            Ok(()) => {
                this.say("chat: deleted");
                this.pull_chats(cx);
            }
            Err(e) => this.say(format!("Could not delete: {e}")),
        });
    }

    /// Pull the chat of every joined project, then look for new mentions everywhere.
    fn pull_chats(&mut self, cx: &mut Context<Self>) {
        let me = self.net.me();
        let ids: Vec<ProjectId> = self.shared.read(|l| l.entries().iter().filter(|e| e.host != me).map(|e| e.id.clone()).collect());
        for id in ids {
            let (net, shared) = (self.net.clone(), self.shared.clone());
            self.net_task(cx, async move { net.pull_chat(&shared, &id).await }, |this, _, _| this.check_mentions());
        }
        self.check_mentions();
    }

    /// Tell you once about each new message that mentions you.
    fn check_mentions(&mut self) {
        let me = self.net.me();
        let ids: Vec<(ProjectId, String)> = self.shared.read(|l| l.entries().iter().map(|e| (e.id.clone(), e.title.clone())).collect());
        for (id, title) in ids {
            for item in Net::chat(&self.shared, &id) {
                if item.mentions(&me) && item.message.author != me && self.notified.insert(item.message.id.to_string()) {
                    let who = self.name(&item.message.author);
                    self.say(format!("mention: {who} in {title}: {}", item.message.text));
                }
            }
        }
    }

    fn chat(&self, mut main: Stateful<Div>, id: &ProjectId, hosted: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let me = self.net.me();
        let items = Net::chat(&self.shared, id);
        let now = now_ms();
        main = main.child(Self::heading(format!(
            "Chat ({}) · Enter sends; @ and four characters from the start or end of an id mention someone",
            items.iter().filter(|i| i.deleted.is_none()).count()
        )));
        for item in items.iter().rev().take(60).collect::<Vec<_>>().into_iter().rev() {
            let m = &item.message;
            let mine = m.author == me;
            let mut head = div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().text_sm().text_color(rgb(TEXT)).child(self.name(&m.author)))
                .child(div().text_xs().text_color(rgb(DIM)).child(collab_desktop::text::ago(item.posted_ms, now)));
            let body = match &item.deleted {
                Some((by, _)) => div().text_sm().text_color(rgb(DIM)).child(format!("deleted by {}", self.name(by))),
                None => div().text_sm().text_color(rgb(if item.mentions(&me) { OK_TEXT } else { TEXT })).child(m.text.clone()),
            };
            if item.deleted.is_none() {
                if mine || hosted {
                    let (pid, mid) = (id.clone(), m.id.clone());
                    head = head.child(self.button(eid(format!("del-{}", m.id)), "Delete", NO, cx, move |t, cx| t.unsay(&pid, mid.clone(), cx)));
                }
                for r in REACTIONS {
                    let by = item.reactions.get(r);
                    let n = by.map(|s| s.len()).unwrap_or(0);
                    let on = by.is_some_and(|s| s.contains(&me));
                    let label = if n > 0 { format!("{r} {n}") } else { r.to_string() };
                    let (pid, mid) = (id.clone(), m.id.clone());
                    head = head.child(self.button(eid(format!("r-{}-{r}", m.id)), label, if on { BUTTON_ON } else { BUTTON }, cx, move |t, cx| {
                        t.react(&pid, mid.clone(), r, !on, cx)
                    }));
                }
            }
            main = main.child(div().flex().flex_col().gap(px(2.0)).py_1().border_b_1().border_color(rgb(LINE)).child(head).child(body));
        }
        main.child(self.field("chat", &self.ui.chat, Focus::Chat, "Write a message (Ctrl+T), Enter sends", cx))
    }

    // ---- permissions (C4) ---------------------------------------------------------------------

    fn questions(&self, id: &ProjectId, hosted: bool, view: Option<&ProjectView>) -> Vec<ConsentRequest> {
        if hosted { self.shared.read(|l| l.questions_for(id, &self.net.me())) } else { view.map(|v| v.consent_requests.clone()).unwrap_or_default() }
    }

    fn grants(&self, id: &ProjectId, hosted: bool, view: Option<&ProjectView>) -> Vec<ConsentGrant> {
        if hosted { self.shared.read(|l| l.grants_of(id, &self.net.me())) } else { view.map(|v| v.grants.clone()).unwrap_or_default() }
    }

    fn selected_view(&self) -> Option<(ProjectId, bool, Option<ProjectView>)> {
        let id = self.selected.clone()?;
        let hosted = self.shared.read(|l| l.hosted(&id).is_some());
        let view = if hosted { self.shared.view_for(&id, &self.net.me(), now_ms()).ok() } else { self.shared.view(&id) };
        Some((id, hosted, view))
    }

    /// Answer a consent question: `Some((how, all_streams))` says yes, `None` says no.
    fn answer(&mut self, q: ConsentRequest, yes: Yes, cx: &mut Context<Self>) {
        let who = self.name(&q.requester);
        let (net, shared) = (self.net.clone(), self.shared.clone());
        match yes {
            Some((how, all)) => {
                let what = if how == ConsentDuration::Once { "once" } else { "always" };
                self.net_task(cx, async move { net.grant(&shared, &q, how, all, now_ms()).await.map(|_| ()) }, move |this, r, cx| match r {
                    Ok(()) => {
                        this.say(format!("consent: {who} may, {what}"));
                        this.sync_joined(cx);
                    }
                    Err(e) => this.say(format!("Could not say yes: {e}")),
                });
            }
            None => self.net_task(cx, async move { net.decline(&shared, &q).await }, move |this, r, cx| match r {
                Ok(()) => {
                    this.say(format!("consent: declined {who}"));
                    this.sync_joined(cx);
                }
                Err(e) => this.say(format!("Could not decline: {e}")),
            }),
        }
    }

    fn revoke_grant(&mut self, g: ConsentGrant, cx: &mut Context<Self>) {
        let who = self.name(&g.grantee);
        let (net, shared) = (self.net.clone(), self.shared.clone());
        self.net_task(cx, async move { net.revoke(&shared, &g, now_ms()).await }, move |this, r, cx| match r {
            Ok(()) => {
                this.say(format!("consent: revoked {who}"));
                this.sync_joined(cx);
            }
            Err(e) => this.say(format!("Could not revoke: {e}")),
        });
    }

    fn first_question(&mut self, yes: Yes, cx: &mut Context<Self>) {
        let Some((id, hosted, view)) = self.selected_view() else { return };
        match self.questions(&id, hosted, view.as_ref()).into_iter().next() {
            Some(q) => self.answer(q, yes, cx),
            None => self.say("No consent questions"),
        }
    }

    fn first_grant(&mut self, cx: &mut Context<Self>) {
        let Some((id, hosted, view)) = self.selected_view() else { return };
        let me = self.net.me();
        match self.grants(&id, hosted, view.as_ref()).into_iter().find(|g| g.owner == me) {
            Some(g) => self.revoke_grant(g, cx),
            None => self.say("You have given no consent here"),
        }
    }

    fn set_override(&mut self, id: &ProjectId, u: &UserId, perm: &str, to: Option<Effect>) {
        let subject = Subject::Member(u.clone());
        let r = self.shared.write(|l| match to {
            Some(e) => l.set_override(id, subject, perm, e, now_ms()).map(|_| ()),
            None => l.clear_override(id, &subject, perm, now_ms()).map(|_| ()),
        });
        match r {
            Ok(()) => {
                let now = match to {
                    Some(Effect::Allow) => "allow",
                    Some(Effect::Deny) => "deny",
                    None => "the role default",
                };
                self.say(format!("override: {perm} for {} is now {now}", short_id(u)))
            }
            Err(e) => self.say(format!("Could not set it: {e}")),
        }
    }

    fn toggle_why(&mut self, key: String, lines: Vec<String>) {
        if self.why.as_deref() == Some(key.as_str()) {
            self.why = None;
        } else {
            self.say(format!("why: {}", lines.join("; ")));
            self.why = Some(key);
        }
    }

    fn chip(&self, key: String, label: String, allowed: bool, why: Vec<String>, cx: &mut Context<Self>, click: Option<OnClick>) -> Div {
        let k = key.clone();
        let open = self.why.as_deref() == Some(key.as_str());
        // "?" first, so it stays put when the label changes
        let d = div().flex().flex_row().items_center().gap(px(2.0)).child(self.button(
            eid(format!("why-{key}")),
            "?",
            if open { BUTTON_ON } else { BUTTON },
            cx,
            move |t, _| t.toggle_why(k.clone(), why.clone()),
        ));
        let color = if allowed { OK } else { BUTTON };
        match click {
            Some(f) => d.child(self.button(eid(format!("chip-{key}")), label, color, cx, move |t, cx| f(t, cx))),
            None => d.child(div().px_2().py(px(3.0)).rounded_md().text_sm().bg(rgb(color)).text_color(rgb(TEXT)).child(label)),
        }
    }

    fn why_panel(&self, main: Stateful<Div>, key: &str, title: String, lines: &[String]) -> Stateful<Div> {
        if self.why.as_deref() != Some(key) {
            return main;
        }
        let mut p = div().flex().flex_col().gap_1().p_2().rounded_md().bg(rgb(PANEL)).child(div().text_sm().text_color(rgb(TEXT)).child(title));
        for (i, l) in lines.iter().enumerate() {
            p = p.child(div().text_sm().text_color(rgb(if i == 0 { OK_TEXT } else { DIM })).child(format!("{}. {l}", i + 1)));
        }
        main.child(p)
    }

    fn permissions(
        &self,
        mut main: Stateful<Div>,
        id: &ProjectId,
        hosted: bool,
        view: Option<&ProjectView>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let me = self.net.me();
        let name = |u: &UserId| self.name(u);
        let now = now_ms();

        // questions for you
        let qs = self.questions(id, hosted, view);
        main = main.child(Self::heading(format!("Asking for your consent ({}) · Ctrl+A always, Ctrl+O once, Ctrl+D no", qs.len())));
        for (i, q) in qs.into_iter().enumerate() {
            let mut row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(div().text_sm().text_color(rgb(TEXT)).child(q.message(&name(&q.requester))));
            let mut opts: Vec<(&'static str, Yes, u32)> =
                vec![("Allow once", Some((ConsentDuration::Once, false))), ("Always", Some((ConsentDuration::Always, false)))]
                    .into_iter()
                    .map(|(a, b)| (a, b, OK))
                    .collect();
            if q.stream.is_some() {
                opts.push(("Always, all my streams", Some((ConsentDuration::Always, true)), OK));
            }
            opts.push(("Decline", None, NO));
            for (label, yes, color) in opts {
                let q2 = q.clone();
                row = row.child(self.button(eid(format!("q{i}-{label}")), label, color, cx, move |t, cx| t.answer(q2.clone(), yes, cx)));
            }
            main = main.child(row);
        }

        // grants you gave or hold
        let gs = self.grants(id, hosted, view);
        main = main.child(Self::heading(format!("Consent given ({}) · Ctrl+R takes back the first you gave", gs.len())));
        for g in gs {
            let mut row =
                div().flex().flex_row().items_center().gap_2().child(div().text_sm().text_color(rgb(TEXT)).child(grant_line(&g, &me, name)));
            if g.owner == me {
                let g2 = g.clone();
                row = row.child(self.button(eid(format!("revoke-{}", g.id)), "Revoke", NO, cx, move |t, cx| t.revoke_grant(g2.clone(), cx)));
            }
            main = main.child(row);
        }

        if !hosted {
            // your rights, with reasons
            let Some(v) = view else { return main.child(div().text_sm().text_color(rgb(DIM)).child("Asking the host…")) };
            main = main.child(Self::heading("Your rights in this project (they hold in every app) · ? says why"));
            let mut chips = div().flex().flex_row().flex_wrap().gap_2();
            let mut open = None;
            for e in &v.rights {
                let key = format!("me|{}", e.permission);
                let lines = why_lines(e, name);
                if self.why.as_deref() == Some(key.as_str()) {
                    open = Some((key.clone(), format!("Why {} is {} for you", e.permission, chip_word(e, name)), lines.clone()));
                }
                chips = chips.child(self.chip(key, format!("{} · {}", e.permission, chip_word(e, name)), e.allowed(), lines, cx, None));
            }
            main = main.child(chips);
            if let Some((k, t, l)) = open {
                main = self.why_panel(main, &k, t, &l);
            }
            return main;
        }

        // host: overrides for one person
        let Some(p) = self.shared.read(|l| l.hosted(id).cloned()) else { return main };
        let catalog: Vec<String> = p.roles().catalog().iter().map(|x| x.to_string()).collect();
        let mut members: Vec<(i64, UserId)> = p.members().filter(|m| m.user != me).map(|m| (m.joined_ms, m.user.clone())).collect();
        members.sort();
        let members: Vec<UserId> = members.into_iter().map(|(_, u)| u).collect();
        main = main
            .child(Self::heading("Overrides for one person, in every app: pick someone, click a permission to cycle allow / deny / role default"));
        let mut people = div().flex().flex_row().flex_wrap().gap_2();
        for u in &members {
            let u2 = u.clone();
            let on = self.perm_person.as_ref() == Some(u);
            let role = p.member(u).map(|m| role_name(&m.role)).unwrap_or_default();
            people = people.child(self.button(
                eid(format!("pp-{u}")),
                format!("{} ({role})", short_id(u)),
                if on { BUTTON_ON } else { BUTTON },
                cx,
                move |t, _| {
                    t.perm_person = Some(u2.clone());
                    t.why = None;
                    t.say(format!("permissions: overrides for {}", short_id(&u2)));
                },
            ));
        }
        if members.is_empty() {
            people = people.child(div().text_sm().text_color(rgb(DIM)).child("Nobody else is in the project yet"));
        }
        main = main.child(people);
        if let Some(u) = self.perm_person.clone().filter(|u| members.contains(u)) {
            let mut chips = div().flex().flex_row().flex_wrap().gap_2();
            let mut open = None;
            for perm in &catalog {
                let e = p.decide(&u, &Permission::new(perm.as_str()), &Ctx::at(now));
                let set = self.shared.read(|l| l.override_for(id, &Subject::Member(u.clone()), perm));
                let key = format!("{u}|{perm}");
                let lines = why_lines(&e, name);
                if self.why.as_deref() == Some(key.as_str()) {
                    open = Some((key.clone(), format!("Why {perm} is {} for {}", chip_word(&e, name), short_id(&u)), lines.clone()));
                }
                let (pid, u2, perm2) = (id.clone(), u.clone(), perm.clone());
                let click: OnClick = Box::new(move |t, _| t.set_override(&pid, &u2, &perm2, next_override(set)));
                chips = chips.child(self.chip(
                    key,
                    format!("{perm} · {}{}", chip_word(&e, name), override_word(set)),
                    e.allowed(),
                    lines,
                    cx,
                    Some(click),
                ));
            }
            main = main.child(chips);
            if let Some((k, t, l)) = open {
                main = self.why_panel(main, &k, t, &l);
            }
        }

        // who may record whom
        let table = self.shared.read(|l| l.who_records_whom(id, now));
        main = main.child(Self::heading(format!("Who may record whom ({} pairs)", table.len())));
        for (r, o, e) in &table {
            main = main.child(div().text_sm().text_color(rgb(if e.allowed() { OK_TEXT } else { TEXT })).child(format!(
                "{} → {}: {}",
                name(r),
                name(o),
                decision_word(&e.decision, name)
            )));
        }

        // role defaults
        let roles: Vec<RoleId> = p.roles().role_ids().cloned().collect();
        main = main.child(Self::heading("Role defaults (● has it, ○ consent of the audio's owner also needed)"));
        let mut head = div().flex().flex_row().child(div().w(px(150.0)).text_xs().text_color(rgb(DIM)).child("permission"));
        for r in &roles {
            head = head.child(div().w(px(70.0)).text_xs().text_color(rgb(DIM)).child(role_name(r)));
        }
        main = main.child(head);
        for perm in &catalog {
            let pm = Permission::new(perm.as_str());
            let gated = p.roles().gate_of(&pm).is_some();
            let mut row = div().flex().flex_row().child(div().w(px(150.0)).text_xs().text_color(rgb(TEXT)).child(perm.clone()));
            for r in &roles {
                let has = p.roles().grants(r, &pm);
                row = row.child(div().w(px(70.0)).text_xs().text_color(rgb(if has { OK_TEXT } else { DIM })).child(match (has, gated) {
                    (true, true) => "○",
                    (true, false) => "●",
                    _ => "·",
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
        if std::mem::take(&mut self.raise) {
            window.activate_window();
        }
        let mut root = div()
            .id("root")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                let k = &ev.keystroke;
                let m = Mods { ctrl: k.modifiers.control || k.modifiers.platform, shift: k.modifiers.shift };
                // copy and cut with a selection in a field are the field's, not the link's
                if m.ctrl && matches!(k.key.as_str(), "c" | "x") {
                    let sel = if k.key == "x" { this.ui.cut() } else { this.ui.selection() };
                    if let Some(sel) = sel {
                        cx.write_to_clipboard(ClipboardItem::new_string(sel));
                        cx.notify();
                        return;
                    }
                }
                if let Some(a) = this.ui.key(&k.key, k.key_char.as_deref(), m) {
                    this.act(a, cx);
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.ui.focus = Focus::None;
                    this.role_menu = None;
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
            .child(div().flex_1().min_h_0().flex().flex_row().child(self.sidebar(cx)).child(if self.contacts_open {
                self.contacts_pane(cx).into_any_element()
            } else {
                self.project(cx).into_any_element()
            }))
            .child(div().flex_none().px_3().py_1().text_sm().text_color(rgb(DIM)).child(self.message.clone().unwrap_or_default()));
        if !window.is_maximized() {
            for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right, Edge::TopLeft, Edge::TopRight, Edge::BottomLeft, Edge::BottomRight] {
                root = root.child(self.edge(e, cx));
            }
        }
        root
    }
}

/// The small version text by the title, with the About tooltip (see `version`).
fn version_label() -> impl IntoElement {
    div()
        .id("version")
        .flex_none()
        .pl(px(8.0))
        .pr(px(12.0))
        .text_xs()
        .text_color(rgb(DIM))
        .child(collab_desktop::version::LABEL)
        .tooltip(|_, cx| cx.new(|_| Tip(format!("About: SongNotes collab {}", collab_desktop::version::ABOUT).into())).into())
}

/// A tooltip in the theme's colours.
struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(BAR_BG))
            .border_1()
            .border_color(rgb(theme::LINE))
            .text_xs()
            .text_color(rgb(TEXT))
            .child(self.0.clone())
    }
}
