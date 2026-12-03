//! The collab app without a window (C7): the background rounds (saving, asking hosts, chat,
//! contacts, presence and talkback), every command a screen offers, what a screen shows
//! ([`Screen`]) and the notices a phone turns into notifications ([`Notice`]).
//!
//! The phone app (`collab-bridge`) runs on this; it holds no rules of its own. Call
//! [`Driver::start`] once, spawn [`Driver::run`] on the network runtime, and read
//! [`Driver::screen`] and [`Driver::take_notices`] whenever the screen redraws.
use crate::net::now_ms;
use crate::social::{invite_link, invite_title, save_contacts};
use crate::talk::{TalkLink, Talkback};
use crate::text::{ago, audio_verb, grant_line, link_line, link_live, role_name, short_id};
use crate::{Directory, Identity, JoinError, Library, Net, Opened, Qr, Shared, Standing, paths};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use weirdnet_audio_engine::talkback::ACTIVE_LEVEL;
use weirdnet_audio_engine::{AudioSink, AudioSource};
use weirdnet_collab::{Approval, ConsentGrant, Decision, Duration as ConsentDuration, RecordId};
use weirdnet_contacts::{Body, ContactLink, ContactState, Delivery, Presence, PresenceInfo, PresenceView, SessionHint, Snapshot};
use weirdnet_songnotes::service::{PRESENCE_REFRESH_MS, RE_AUTH_MS};
use weirdnet_songnotes::{Activity, ConsentRequest, EDITOR, ProjectId, ProjectView, RoleId, UserId, VIEWER, perm};

/// The round length: the background work runs every 250 ms, each part at its own pace.
pub const ROUND_MS: u64 = 250;

/// The talkback devices: a capture source and an output, either may be missing.
pub type Devices = (Option<Box<dyn AudioSource>>, Option<Box<dyn AudioSink>>);

/// How the driver starts.
pub struct Config {
    /// The folder for the identity, the library and the contacts.
    pub home: PathBuf,
    /// The name your contact link suggests (default "SongNotes" and your short id).
    pub name: Option<String>,
    /// The network node.
    pub node: weirdnet_net::NodeConfig,
    /// A presence directory to publish to and list who is online from.
    pub directory: Option<Directory>,
    /// The addresses links carry: `None` none (the other side finds you by discovery),
    /// `Some(empty)` this node's own direct addresses, `Some(list)` exactly these (a phone
    /// behind a forwarded port).
    pub link_addrs: Option<Vec<String>>,
    /// Print what happens (one line each, `collab:` first).
    pub log: bool,
}

/// What kind of thing a notice is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// Someone asks to join a project you host.
    JoinRequest,
    /// Someone asks to record or route your audio.
    Consent,
    /// A chat message mentions you.
    Mention,
    /// A direct message from a contact.
    Message,
    /// A first message from someone you have not trusted yet.
    MessageRequest,
    /// A contact invites you to a project.
    Invite,
    /// Your standing in a project changed (in, a new role, removed).
    Standing,
}

/// One thing worth a notification. `key` is stable, so the same thing is never told twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub key: String,
    pub title: String,
    pub body: String,
    /// The project it is about, if any.
    pub project: Option<String>,
    /// The person it is from, if any.
    pub peer: Option<String>,
}

/// A link kind a screen offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// A Viewer link for a day; you approve each person.
    Viewer,
    /// A Viewer link for an hour that lets people in at once.
    OpenViewer,
    /// An Editor link for a day; you approve each person.
    Editor,
}

impl LinkKind {
    fn spec(self) -> (&'static str, Approval, i64) {
        match self {
            LinkKind::Viewer => (VIEWER, Approval::HostApproves, 86_400_000),
            LinkKind::OpenViewer => (VIEWER, Approval::Auto, 3_600_000),
            LinkKind::Editor => (EDITOR, Approval::HostApproves, 86_400_000),
        }
    }
}

/// An answer to a consent question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Once,
    Always,
    No,
}

/// A QR code: `width` squares a side, row by row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QrImage {
    pub width: u32,
    pub dark: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectRow {
    pub id: String,
    pub title: String,
    pub hosted: bool,
    pub role: String,
    pub selected: bool,
    /// People waiting for your approval.
    pub waiting: u32,
    /// Consent questions for you.
    pub questions: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRow {
    pub invite: String,
    pub line: String,
    pub live: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonRow {
    pub user: String,
    pub name: String,
    pub role: String,
    pub apps: String,
    pub me: bool,
    pub host: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionRow {
    pub index: u32,
    pub line: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantRow {
    pub index: u32,
    pub line: String,
    /// You gave it (so you can revoke it).
    pub mine: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatLine {
    pub id: String,
    pub author: String,
    pub text: String,
    pub ago: String,
    pub mine: bool,
    pub mentions_me: bool,
    pub deleted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TalkPerson {
    pub user: String,
    pub name: String,
    /// "talking", "mic on", "mic off", "no mic" or "mic muted by host".
    pub state: String,
    pub talking: bool,
    /// 0 is muted for you, 1 as sent, up to 2.
    pub volume: f32,
    /// The host muted their mic (only for those who manage mics).
    pub mic_muted: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct TalkScreen {
    /// Talkback runs (a device or none, but the voice link is up).
    pub available: bool,
    /// Why there is no talkback, or why the mic did not open.
    pub note: Option<String>,
    pub muted: bool,
    pub forced: bool,
    pub push_to_talk: bool,
    pub live: bool,
    pub can_talk: bool,
    /// Mute everything you hear.
    pub deaf: bool,
    /// May mute others (`mic.manage`).
    pub can_manage: bool,
    pub all_muted: bool,
    /// One line for the mic, as the desktop says it.
    pub state: String,
    pub sent: u64,
    pub people: Vec<TalkPerson>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectScreen {
    pub id: String,
    pub title: String,
    pub hosted: bool,
    pub role: String,
    pub host: String,
    /// The link last made or shown, with its QR code.
    pub link: Option<String>,
    pub qr: Option<QrImage>,
    pub links: Vec<LinkRow>,
    pub pending: Vec<PersonRow>,
    pub people: Vec<PersonRow>,
    pub questions: Vec<QuestionRow>,
    pub grants: Vec<GrantRow>,
    pub chat: Vec<ChatLine>,
    pub talk: TalkScreen,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactRow {
    pub user: String,
    pub name: String,
    /// "trusted", "request" (wrote first, not trusted yet), "unknown" or "blocked".
    pub state: String,
    /// "online", "away · status", "offline", "hidden" or "…".
    pub presence: String,
    /// The last line of the conversation.
    pub last: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InviteCard {
    pub project: String,
    pub title: String,
    pub role: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DmLine {
    pub id: String,
    pub mine: bool,
    pub text: String,
    /// "queued", "sent", "delivered", "read" or "failed" (your own messages).
    pub delivery: String,
    pub invite: Option<InviteCard>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversationScreen {
    pub peer: String,
    pub name: String,
    pub request: bool,
    pub trusted: bool,
    pub lines: Vec<DmLine>,
    /// Projects you host, to invite this contact to.
    pub invite_to: Vec<ProjectRow>,
}

/// Everything a screen shows, at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub me: String,
    pub name: String,
    pub message: Option<String>,
    pub projects: Vec<ProjectRow>,
    /// Projects you asked to join and wait for.
    pub waiting_for: Vec<String>,
    pub project: Option<ProjectScreen>,
    pub contacts: Vec<ContactRow>,
    pub conversation: Option<ConversationScreen>,
    /// Your contact link and its QR code.
    pub contact_link: String,
    pub contact_qr: Option<QrImage>,
    /// Who the presence directory lists as online.
    pub online: Vec<String>,
}

#[derive(Default)]
struct State {
    selected: Option<ProjectId>,
    conversation: Option<UserId>,
    shown: Option<(ProjectId, String)>,
    notified: BTreeSet<String>,
    notices: Vec<Notice>,
    presences: BTreeMap<UserId, Option<PresenceView>>,
    presence_seq: u64,
    saved_rev: u64,
    saved_contacts: Option<Snapshot>,
    message: Option<String>,
    deaf: bool,
}

/// What talkback runs on.
struct TalkParts {
    link: Arc<TalkLink>,
    mic: Option<String>,
    mic_error: Option<String>,
    // dropping it stops the thread that holds the devices (they need not be `Send`)
    _stop: std::sync::mpsc::Sender<()>,
}

/// The collab app's work, shared by the network runtime and the screen.
pub struct Driver {
    shared: Arc<Shared>,
    net: Arc<Net>,
    rt: tokio::runtime::Handle,
    library_path: PathBuf,
    contacts_path: PathBuf,
    name: String,
    directory: Option<Directory>,
    link_addrs: Option<Vec<String>>,
    log: bool,
    talk: Option<TalkParts>,
    talk_error: Option<String>,
    st: Mutex<State>,
    busy: Mutex<HashSet<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn presence_word(v: Option<&Option<PresenceView>>) -> String {
    match v {
        None => "…".into(),
        Some(None) => "hidden".into(),
        Some(Some(v)) => {
            let base = match v.state {
                Presence::Online => "online",
                Presence::Away => "away",
                Presence::Busy => "busy",
                _ => "offline",
            };
            match v.detail.as_ref().and_then(|d| d.status.clone()) {
                Some(s) => format!("{base} · {s}"),
                None => base.into(),
            }
        }
    }
}

fn note(kind: NoticeKind, key: String, title: String, body: String, project: Option<&ProjectId>, peer: Option<&UserId>) -> Notice {
    Notice { kind, key, title, body, project: project.map(|p| p.to_string()), peer: peer.map(|u| u.to_string()) }
}

fn delivery_word(d: Delivery) -> &'static str {
    match d {
        Delivery::Queued => "queued",
        Delivery::Sent => "sent",
        Delivery::Delivered => "delivered",
        Delivery::Read => "read",
        Delivery::Failed => "failed",
    }
}

/// A consent question in words, for the owner of the audio.
pub fn question_line(q: &ConsentRequest, name: impl Fn(&UserId) -> String) -> String {
    let what = q.stream.as_ref().map(|s| s.as_str().to_string()).unwrap_or_else(|| "all your audio".into());
    format!("{} asks to {} your audio ({what})", name(&q.requester), audio_verb(q.permission.as_str()))
}

impl Driver {
    /// Load (or make) the identity, the library and the contacts under `cfg.home`, start the
    /// node and talkback, and say you are online. `devices` runs on a thread of its own that
    /// keeps the devices until the driver is dropped; `None` means no talkback at all. Call
    /// inside `rt`.
    pub fn start(
        cfg: Config,
        rt: tokio::runtime::Handle,
        devices: Option<Box<dyn FnOnce() -> Result<Devices, String> + Send>>,
    ) -> Result<Arc<Driver>, String> {
        std::fs::create_dir_all(&cfg.home).map_err(|e| format!("{}: {e}", cfg.home.display()))?;
        let identity = Identity::load_or_create(&paths::identity(&cfg.home)).map_err(|e| e.to_string())?;
        let library_path = paths::library(&cfg.home);
        let library = Library::load(identity.key().clone(), &library_path).map_err(|e| e.to_string())?;
        let contacts_path = paths::contacts(&cfg.home);
        let contacts = Arc::new(crate::social::load_contacts(identity.key(), &contacts_path).map_err(|e| e.to_string())?);
        let shared = Arc::new(Shared::with_contacts(library, contacts));
        let net = {
            let _g = rt.enter();
            Arc::new(Net::start(identity.key().clone(), cfg.node, shared.clone())?)
        };
        let me = net.me();
        let name = cfg.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("SongNotes {}", short_id(&me)));
        let (talk, talk_error) = match devices {
            None => (None, Some("Talkback is off.".to_string())),
            Some(make) => match Self::start_talk(&net, &shared, &rt, make) {
                Ok(t) => (Some(t), None),
                Err(e) => (None, Some(format!("No talkback: {e}"))),
            },
        };
        if cfg.log {
            println!("collab: you are {me}");
            match &talk {
                Some(t) => println!("collab: talkback: mic {}", t.mic.clone().unwrap_or_else(|| "none".into())),
                None => println!("collab: {}", talk_error.clone().unwrap_or_default()),
            }
        }
        let d = Arc::new(Driver {
            shared,
            net,
            rt,
            library_path,
            contacts_path,
            name,
            directory: cfg.directory,
            link_addrs: cfg.link_addrs,
            log: cfg.log,
            talk,
            talk_error,
            st: Mutex::new(State::default()),
            busy: Mutex::new(HashSet::new()),
        });
        d.shared.contacts().set_presence(PresenceInfo {
            state: Presence::Online,
            status: None,
            in_session: SessionHint::Hidden,
            updated_ms: now_ms(),
        });
        {
            let mut s = lock(&d.st);
            s.saved_rev = d.shared.revision();
            s.saved_contacts = Some(d.shared.contacts().snapshot());
            s.selected = d.shared.read(|l| l.entries().first().map(|e| e.id.clone()));
        }
        // what is already there was seen before
        d.scan(false);
        Ok(d)
    }

    fn start_talk(
        net: &Arc<Net>,
        shared: &Arc<Shared>,
        rt: &tokio::runtime::Handle,
        make: Box<dyn FnOnce() -> Result<Devices, String> + Send>,
    ) -> Result<TalkParts, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let (stop, wait) = std::sync::mpsc::channel::<()>();
        let (link_net, link_shared, h) = (net.clone(), shared.clone(), rt.clone());
        std::thread::Builder::new()
            .name("collab-talk".into())
            .spawn(move || {
                let _g = h.enter();
                let r = make().and_then(|(mic, out)| Talkback::start(&link_net, link_shared, mic, out));
                match r {
                    Ok(t) => {
                        let _ = tx.send(Ok((t.link().clone(), t.mic_device(), t.mic_error().map(str::to_string))));
                        // keep the devices until the driver goes
                        let _ = wait.recv();
                        drop(t);
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let (link, mic, mic_error) = rx.recv().map_err(|_| "the talkback thread stopped".to_string())??;
        Ok(TalkParts { link, mic, mic_error, _stop: stop })
    }

    /// You.
    pub fn me(&self) -> UserId {
        self.net.me()
    }

    /// The network node, for tests and tools.
    pub fn net(&self) -> &Arc<Net> {
        &self.net
    }

    /// The shared state, for tests and tools.
    pub fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    /// The talkback link, if talkback runs.
    pub fn talk_link(&self) -> Option<&Arc<TalkLink>> {
        self.talk.as_ref().map(|t| &t.link)
    }

    fn say(&self, m: impl Into<String>) {
        let m = m.into();
        if self.log {
            println!("collab: {m}");
        }
        lock(&self.st).message = Some(m);
    }

    fn name_of(&self, u: &UserId) -> String {
        if *u == self.me() {
            return "you".into();
        }
        self.shared.contacts().book().get(u).map(|c| c.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| short_id(u))
    }

    fn title_of(&self, id: &ProjectId) -> String {
        self.shared.read(|l| l.entry(id).map(|e| e.title.clone())).unwrap_or_else(|| id.to_string())
    }

    /// Run `fut` on the runtime unless the same `key` still runs, then `then` with its result.
    fn bg<T: Send + 'static>(
        self: &Arc<Self>,
        key: String,
        fut: impl Future<Output = T> + Send + 'static,
        then: impl FnOnce(&Arc<Driver>, T) + Send + 'static,
    ) {
        if !lock(&self.busy).insert(key.clone()) {
            return;
        }
        let d = self.clone();
        self.rt.spawn(async move {
            let v = fut.await;
            lock(&d.busy).remove(&key);
            then(&d, v);
        });
    }

    /// The background work, forever. Spawn it on the runtime.
    pub async fn run(self: Arc<Self>) {
        let mut n = 0u32;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(ROUND_MS)).await;
            n = n.wrapping_add(1);
            self.round(n);
        }
    }

    /// Round `n` of the background work (each part at its own pace, as on the desktop).
    pub fn round(self: &Arc<Self>, n: u32) {
        self.save();
        if n.is_multiple_of(12) {
            self.refresh_requests();
        }
        if n == 1 || n.is_multiple_of((RE_AUTH_MS / ROUND_MS as i64) as u32) {
            self.sync_joined();
        }
        if n.is_multiple_of(4) {
            self.pull_chats();
            self.save_contacts();
            self.talk_tick();
        }
        if n.is_multiple_of(8) {
            self.deliver();
        }
        if n == 2 || n.is_multiple_of(40) {
            self.refresh_contacts();
        }
        if n == 3 || n.is_multiple_of(80) {
            self.directory_tick();
        }
        if n == 1 || n.is_multiple_of((PRESENCE_REFRESH_MS / ROUND_MS as i64) as u32) {
            self.report_here();
        }
        self.scan(true);
    }

    fn save(&self) {
        let rev = self.shared.revision();
        let changed = {
            let mut s = lock(&self.st);
            let c = s.saved_rev != rev;
            s.saved_rev = rev;
            c
        };
        if changed && let Err(e) = self.shared.read(|l| l.save(&self.library_path)) {
            self.say(format!("Could not save: {e}"));
        }
    }

    fn save_contacts(&self) {
        let snap = self.shared.contacts().snapshot();
        let mut s = lock(&self.st);
        if s.saved_contacts.as_ref() == Some(&snap) {
            return;
        }
        s.saved_contacts = Some(snap);
        drop(s);
        if let Err(e) = save_contacts(self.shared.contacts(), &self.contacts_path) {
            self.say(format!("Could not save the contacts: {e}"));
        }
    }

    fn notice(&self, emit: bool, n: Notice) {
        let mut s = lock(&self.st);
        if !s.notified.insert(n.key.clone()) || !emit {
            return;
        }
        if self.log {
            println!("collab: notice: {:?}: {}: {}", n.kind, n.title, n.body);
        }
        s.notices.push(n);
    }

    /// Look for what is new: join requests, consent questions, mentions and direct messages.
    fn scan(&self, emit: bool) {
        let me = self.me();
        let now = now_ms();
        let entries: Vec<(ProjectId, String, bool)> =
            self.shared.read(|l| l.entries().iter().map(|e| (e.id.clone(), e.title.clone(), e.host == me)).collect());
        for (id, title, hosted) in &entries {
            if *hosted {
                for u in self.shared.read(|l| l.pending(id)) {
                    self.notice(
                        emit,
                        note(
                            NoticeKind::JoinRequest,
                            format!("join:{id}:{u}"),
                            "Join request".into(),
                            format!("{} asks to join {title}", self.name_of(&u)),
                            Some(id),
                            Some(&u),
                        ),
                    );
                }
            }
            for q in self.questions(id, *hosted, now) {
                let key = format!("consent:{id}:{}:{}:{}", q.requester, q.permission.as_str(), q.stream.as_ref().map(|s| s.as_str()).unwrap_or("*"));
                self.notice(
                    emit,
                    note(
                        NoticeKind::Consent,
                        key,
                        format!("Permission asked in {title}"),
                        question_line(&q, |u| self.name_of(u)),
                        Some(id),
                        Some(&q.requester),
                    ),
                );
            }
            for item in Net::chat(&self.shared, id) {
                if item.mentions(&me) && item.message.author != me && item.deleted.is_none() {
                    let who = self.name_of(&item.message.author);
                    self.notice(
                        emit,
                        note(
                            NoticeKind::Mention,
                            format!("mention:{}", item.message.id),
                            format!("{who} in {title}"),
                            item.message.text.clone(),
                            Some(id),
                            Some(&item.message.author),
                        ),
                    );
                }
            }
        }
        let snap = self.shared.contacts().snapshot();
        for conv in &snap.conversations {
            for e in conv.entries() {
                if e.msg.from == me {
                    continue;
                }
                let who = self.name_of(&e.msg.from);
                let key = format!("dm:{}:{}", e.msg.from, e.msg.id.0);
                let (kind, title, body) = match &e.msg.body {
                    Body::Text(t) if conv.request => (NoticeKind::MessageRequest, format!("Message request from {who}"), t.clone()),
                    Body::Text(t) => (NoticeKind::Message, who, t.clone()),
                    Body::Invite(i) => (
                        NoticeKind::Invite,
                        format!("{who} invites you"),
                        format!("{} as {}", invite_title(i).unwrap_or(&i.project), role_name(&RoleId::new(i.role.as_str()))),
                    ),
                };
                self.notice(emit, note(kind, key, title, body, None, Some(&e.msg.from)));
            }
        }
    }

    /// The notices since the last call, oldest first.
    pub fn take_notices(&self) -> Vec<Notice> {
        std::mem::take(&mut lock(&self.st).notices)
    }

    fn questions(&self, id: &ProjectId, hosted: bool, now: i64) -> Vec<ConsentRequest> {
        let me = self.me();
        if hosted {
            self.shared.read(|l| l.questions_for(id, &me))
        } else {
            let _ = now;
            self.shared.view(id).map(|v| v.consent_requests.into_iter().filter(|q| q.owner == me).collect()).unwrap_or_default()
        }
    }

    fn grants(&self, id: &ProjectId, hosted: bool) -> Vec<ConsentGrant> {
        if hosted { self.shared.read(|l| l.grants_of(id, &self.me())) } else { self.shared.view(id).map(|v| v.grants).unwrap_or_default() }
    }

    fn view_of(&self, id: &ProjectId) -> (bool, Option<ProjectView>) {
        let hosted = self.shared.read(|l| l.hosted(id).is_some());
        let view = if hosted { self.shared.view_for(id, &self.me(), now_ms()).ok() } else { self.shared.view(id) };
        (hosted, view)
    }

    // ---- background parts ----------------------------------------------------------------

    fn refresh_requests(self: &Arc<Self>) {
        let ids: Vec<ProjectId> = self.shared.read(|l| l.requests().iter().map(|r| r.project.clone()).collect());
        for id in ids {
            let (net, shared, pid) = (self.net.clone(), self.shared.clone(), id.clone());
            self.bg(format!("refresh:{id}"), async move { net.refresh(&shared, &pid, now_ms()).await }, move |d, r| match r {
                Ok(Standing::Member(role)) => {
                    lock(&d.st).selected = Some(id.clone());
                    let title = d.title_of(&id);
                    d.say(format!("You are in, as {}", role_name(&role)));
                    d.notice(
                        true,
                        note(
                            NoticeKind::Standing,
                            format!("in:{id}"),
                            format!("You are in {title}"),
                            format!("as {}", role_name(&role)),
                            Some(&id),
                            None,
                        ),
                    );
                    d.report_here();
                    d.sync_joined();
                }
                Ok(Standing::Out) => d.say("The host turned the request away"),
                Ok(Standing::Banned) => d.say("You are banned from that project"),
                Ok(Standing::Pending) | Err(JoinError::Net(_)) => {}
                Err(e) => d.say(format!("Asking the host: {e}")),
            });
        }
    }

    fn sync_joined(self: &Arc<Self>) {
        let me = self.me();
        let ids: Vec<ProjectId> = self.shared.read(|l| l.entries().iter().filter(|e| e.host != me).map(|e| e.id.clone()).collect());
        for id in ids {
            let (net, shared, pid) = (self.net.clone(), self.shared.clone(), id.clone());
            let before = self.shared.read(|l| l.entry(&id).map(|e| e.role.clone()));
            let title = self.title_of(&id);
            self.bg(format!("sync:{id}"), async move { net.sync(&shared, &pid).await }, move |d, r| {
                let line = match r {
                    Ok(Standing::Member(role)) if before.as_ref() != Some(&role) => Some(format!("Your role in {title} is now {}", role_name(&role))),
                    Ok(Standing::Out) => Some(format!("You were removed from {title}")),
                    Ok(Standing::Banned) => Some(format!("You are banned from {title}")),
                    _ => None,
                };
                if let Some(l) = line {
                    d.say(l.clone());
                    d.notice(true, note(NoticeKind::Standing, format!("standing:{id}:{l}"), title.clone(), l, Some(&id), None));
                }
            });
        }
    }

    fn report_here(self: &Arc<Self>) {
        let me = self.me();
        let now = now_ms();
        let entries: Vec<(ProjectId, bool)> = self.shared.read(|l| l.entries().iter().map(|e| (e.id.clone(), e.host == me)).collect());
        for (id, hosted) in entries {
            if hosted {
                self.shared.note_here(&id, &me, "collab", Activity::Active, now);
            } else {
                let (net, shared, pid) = (self.net.clone(), self.shared.clone(), id.clone());
                self.bg(format!("here:{id}"), async move { net.here(&shared, &pid, "collab", Activity::Active).await }, |_, _| {});
            }
        }
    }

    fn pull_chats(self: &Arc<Self>) {
        let me = self.me();
        let ids: Vec<ProjectId> = self.shared.read(|l| l.entries().iter().filter(|e| e.host != me).map(|e| e.id.clone()).collect());
        for id in ids {
            let (net, shared, pid) = (self.net.clone(), self.shared.clone(), id.clone());
            self.bg(format!("chat:{id}"), async move { net.pull_chat(&shared, &pid).await }, |_, _| {});
        }
    }

    fn deliver(self: &Arc<Self>) {
        let mut peers = self.shared.contacts().outbox_peers();
        let open = lock(&self.st).conversation.clone();
        if let Some(u) = &open
            && !peers.contains(u)
        {
            peers.push(u.clone());
        }
        for p in peers {
            let (net, shared, peer) = (self.net.clone(), self.shared.clone(), p.clone());
            let read = open.as_ref() == Some(&p);
            self.bg(
                format!("deliver:{p}"),
                async move {
                    let r = net.exchange(&shared, &peer).await;
                    if read {
                        let _ = net.mark_read(&shared, &peer).await;
                    }
                    r
                },
                |_, _| {},
            );
        }
    }

    fn refresh_contacts(self: &Arc<Self>) {
        let trusted: Vec<UserId> =
            self.shared.contacts().book().list().filter(|c| c.state == ContactState::Trusted).map(|c| c.user.clone()).collect();
        for u in trusted {
            let (net, shared, peer) = (self.net.clone(), self.shared.clone(), u.clone());
            self.bg(
                format!("presence:{u}"),
                async move {
                    let p = net.presence_of(&shared, &peer).await;
                    if p.is_ok() {
                        let _ = net.exchange(&shared, &peer).await;
                    }
                    p
                },
                move |d, r| {
                    let v = r.unwrap_or(Some(PresenceView { state: Presence::Offline, detail: None }));
                    let mut s = lock(&d.st);
                    if d.log && s.presences.get(&u) != Some(&v) {
                        println!("collab: presence: {} {}", short_id(&u), presence_word(Some(&v)));
                    }
                    s.presences.insert(u, v);
                },
            );
        }
    }

    fn directory_tick(self: &Arc<Self>) {
        let Some(dir) = self.directory.clone() else { return };
        let seq = {
            let mut s = lock(&self.st);
            s.presence_seq += 1;
            s.presence_seq
        };
        let (net, shared, name) = (self.net.clone(), self.shared.clone(), self.name.clone());
        self.bg(
            "directory".into(),
            async move {
                net.publish_presence(&dir, &name, Some(weirdnet_presence::Status::Online), seq).await?;
                net.refresh_online(&shared, &dir).await
            },
            |d, r| {
                if let Err(e) = r {
                    d.say(format!("presence directory: {e}"));
                }
            },
        );
    }

    fn talk_tick(self: &Arc<Self>) {
        let Some(t) = &self.talk else { return };
        let link = t.link.clone();
        link.follow(lock(&self.st).selected.clone());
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
                        short_id(&UserId::parse(&s.id).unwrap_or_else(|_| self.me())),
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
        self.bg("talk".into(), async move { link.tick(now_ms()).await }, |_, _| {});
    }

    // ---- commands ------------------------------------------------------------------------

    /// Show `project` (or none); talkback follows it, which mutes your mic.
    pub fn select(&self, project: Option<&str>) {
        let id = project.map(ProjectId::new);
        lock(&self.st).selected = id.clone();
        if let Some(t) = &self.talk {
            t.link.follow(id);
        }
    }

    /// Open a conversation (or none): its messages are marked read as they arrive.
    pub fn open_conversation(self: &Arc<Self>, user: Option<&str>) {
        let u = user.and_then(|u| UserId::parse(u).ok());
        lock(&self.st).conversation = u;
        self.deliver();
    }

    /// Make a project you host.
    pub fn create(self: &Arc<Self>, title: &str) -> Result<String, String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("Give the project a name".into());
        }
        match self.shared.write(|l| l.create(title, now_ms())) {
            Ok(id) => {
                lock(&self.st).selected = Some(id.clone());
                self.say(format!("Created {title}"));
                self.report_here();
                Ok(id.to_string())
            }
            Err(e) => {
                self.say(format!("Could not create it: {e}"));
                Err(e.to_string())
            }
        }
    }

    fn with_addrs(&self, l: weirdnet_songnotes::JoinLink) -> weirdnet_songnotes::JoinLink {
        match &self.link_addrs {
            None => l,
            Some(a) if a.is_empty() => l.with_addrs(self.net.direct_addrs()),
            Some(a) => l.with_addrs(a.clone()),
        }
    }

    /// A new link for the selected project; it is shown with its QR code.
    pub fn new_link(&self, kind: LinkKind) -> Result<String, String> {
        let id = lock(&self.st).selected.clone().ok_or("Pick a project first")?;
        let (role, approval, ttl) = kind.spec();
        let link = self.shared.write(|l| l.share_link(&id, role, ttl, None, approval, now_ms())).map_err(|e| {
            self.say(format!("Could not make a link: {e}"));
            e.to_string()
        })?;
        let text = self.with_addrs(link).to_string();
        if self.log {
            println!("collab: link: {text}");
        }
        lock(&self.st).shown = Some((id, text.clone()));
        self.say(format!("A {} link, ready to share", role_name(&RoleId::new(role))));
        Ok(text)
    }

    /// Show a link you made before again.
    pub fn show_link(&self, invite: &str) {
        let Some(id) = lock(&self.st).selected.clone() else { return };
        let l = self.shared.read(|l| l.link_for(&id, &RecordId::new(invite)));
        let text = self.with_addrs(l).to_string();
        lock(&self.st).shown = Some((id, text));
    }

    /// Revoke a link of the selected project.
    pub fn revoke_link(&self, invite: &str) {
        let Some(id) = lock(&self.st).selected.clone() else { return };
        match self.shared.write(|l| l.revoke_link(&id, &RecordId::new(invite), false, now_ms())) {
            Ok(_) => {
                let mut s = lock(&self.st);
                if s.shown.as_ref().is_some_and(|(p, _)| *p == id) {
                    s.shown = None;
                }
                drop(s);
                self.say("Link revoked")
            }
            Err(e) => self.say(format!("Could not revoke it: {e}")),
        }
    }

    /// Let someone in (or not) to the selected project.
    pub fn decide(&self, user: &str, approve: bool) {
        let Some(id) = lock(&self.st).selected.clone() else { return };
        let Ok(u) = UserId::parse(user) else { return };
        let r = self.shared.write(|l| if approve { l.approve(&id, &u, now_ms()) } else { l.deny(&id, &u, now_ms()) });
        match r {
            Ok(()) => self.say(if approve { format!("{} is in", self.name_of(&u)) } else { format!("{} was turned away", self.name_of(&u)) }),
            Err(e) => self.say(format!("Could not decide: {e}")),
        }
    }

    /// Open a link: a join link asks the host; a panel link selects the project.
    pub async fn open(self: &Arc<Self>, text: &str) -> Result<String, String> {
        let text = text.trim();
        if let Ok(link) = ContactLink::parse(text) {
            return self.add_contact_link(&link).map(|_| "contact".into());
        }
        let link = match self.shared.read(|l| l.open(text)) {
            Ok(Opened::Join(j)) => j,
            Ok(Opened::OwnLink(j)) => {
                lock(&self.st).selected = Some(j.project);
                self.say("That is a link to your own project");
                return Ok("own".into());
            }
            Ok(Opened::Open(id, _)) => {
                lock(&self.st).selected = Some(id);
                return Ok("open".into());
            }
            Ok(Opened::UnknownProject(_)) => {
                self.say("You are not in that project");
                return Err("unknown project".into());
            }
            Err(e) => {
                self.say(format!("Not a link this app opens: {e}"));
                return Err(e.to_string());
            }
        };
        self.say("Asking the host…");
        let r = self.net.join(&self.shared, &link, now_ms()).await;
        let word = match r {
            Ok(Standing::Member(role)) => {
                lock(&self.st).selected = Some(link.project.clone());
                self.say(format!("join: in as {}", role_name(&role)));
                self.report_here();
                self.sync_joined();
                "member"
            }
            Ok(Standing::Pending) => {
                self.say("join: waiting for the host to let you in");
                "pending"
            }
            Ok(Standing::Out) => {
                self.say("join: the host did not let you in");
                "out"
            }
            Ok(Standing::Banned) => {
                self.say("join: you are banned from that project");
                "banned"
            }
            Err(e) => {
                self.say(format!("join refused: {e}"));
                return Err(e.to_string());
            }
        };
        Ok(word.into())
    }

    /// Answer consent question `index` of the selected project.
    pub async fn answer(self: &Arc<Self>, index: u32, a: Answer) -> Result<(), String> {
        let id = lock(&self.st).selected.clone().ok_or("Pick a project first")?;
        let hosted = self.shared.read(|l| l.hosted(&id).is_some());
        let q = self.questions(&id, hosted, now_ms()).into_iter().nth(index as usize).ok_or("That question is gone")?;
        let who = self.name_of(&q.requester);
        let r = match a {
            Answer::Once | Answer::Always => {
                let how = if a == Answer::Once { ConsentDuration::Once } else { ConsentDuration::Always };
                self.net.grant(&self.shared, &q, how, false, now_ms()).await.map(|_| ())
            }
            Answer::No => self.net.decline(&self.shared, &q).await,
        };
        match r {
            Ok(()) => {
                self.say(match a {
                    Answer::Once => format!("consent: {who} may, once"),
                    Answer::Always => format!("consent: {who} may, always"),
                    Answer::No => format!("consent: declined {who}"),
                });
                self.sync_joined();
                Ok(())
            }
            Err(e) => {
                self.say(format!("Could not answer: {e}"));
                Err(e.to_string())
            }
        }
    }

    /// Revoke grant `index` of the selected project (one you gave).
    pub async fn revoke_grant(self: &Arc<Self>, index: u32) -> Result<(), String> {
        let id = lock(&self.st).selected.clone().ok_or("Pick a project first")?;
        let hosted = self.shared.read(|l| l.hosted(&id).is_some());
        let g = self.grants(&id, hosted).into_iter().nth(index as usize).ok_or("That grant is gone")?;
        let who = self.name_of(&g.grantee);
        match self.net.revoke(&self.shared, &g, now_ms()).await {
            Ok(()) => {
                self.say(format!("consent: revoked {who}"));
                self.sync_joined();
                Ok(())
            }
            Err(e) => {
                self.say(format!("Could not revoke: {e}"));
                Err(e.to_string())
            }
        }
    }

    /// Write in the selected project's chat.
    pub async fn say_chat(&self, text: &str) -> Result<(), String> {
        let id = lock(&self.st).selected.clone().ok_or("Pick a project first")?;
        if text.trim().is_empty() {
            return Ok(());
        }
        self.net.say(&self.shared, &id, text.trim(), now_ms()).await.map_err(|e| {
            self.say(format!("chat: not sent: {e}"));
            e.to_string()
        })
    }

    /// React to a chat message (or take the reaction back).
    pub async fn react(&self, msg: &str, reaction: &str, on: bool) -> Result<(), String> {
        let id = lock(&self.st).selected.clone().ok_or("Pick a project first")?;
        self.net.react(&self.shared, &id, &RecordId::new(msg), reaction, on, now_ms()).await.map_err(|e| e.to_string())
    }

    /// Change someone's role in a project you host.
    pub fn set_role(&self, user: &str, role: &str) {
        let Some(id) = lock(&self.st).selected.clone() else { return };
        let Ok(u) = UserId::parse(user) else { return };
        match self.shared.write(|l| l.set_role(&id, &u, role, now_ms())) {
            Ok(()) => self.say(format!("{} is now {}", self.name_of(&u), role_name(&RoleId::new(role)))),
            Err(e) => self.say(format!("Could not change the role: {e}")),
        }
    }

    /// Remove someone from a project you host.
    pub fn kick(&self, user: &str) {
        let Some(id) = lock(&self.st).selected.clone() else { return };
        let Ok(u) = UserId::parse(user) else { return };
        match self.shared.write(|l| l.kick(&id, &u, now_ms())) {
            Ok(()) => self.say(format!("{} was removed", self.name_of(&u))),
            Err(e) => self.say(format!("Could not remove them: {e}")),
        }
    }

    // contacts

    /// Your contact link.
    /// Your contact link. With `link_addrs` set it carries those (as join links do), so a phone
    /// behind a forward or a NAT hands out an address others can dial.
    pub fn contact_link(&self) -> String {
        let mut l = self.net.contact_link(&self.name, true);
        if let Some(a) = self.link_addrs.as_ref().filter(|a| !a.is_empty()) {
            let me = self.me();
            l.addrs = a.iter().map(|x| if x.contains("/p2p/") { x.clone() } else { format!("{x}/p2p/{me}") }).collect();
        }
        l.to_uri()
    }

    fn add_contact_link(self: &Arc<Self>, link: &ContactLink) -> Result<(), String> {
        match self.net.add_contact(&self.shared, link, now_ms()) {
            Ok(()) => {
                self.say(format!("contact: added {}", if link.name.is_empty() { short_id(&link.user) } else { link.name.clone() }));
                lock(&self.st).conversation = Some(link.user.clone());
                self.refresh_contacts();
                Ok(())
            }
            Err(e) => {
                self.say(format!("contact: {e}"));
                Err(e.to_string())
            }
        }
    }

    /// Trust someone by their contact link.
    pub fn add_contact(self: &Arc<Self>, text: &str) -> Result<(), String> {
        match ContactLink::parse(text.trim()) {
            Ok(link) => self.add_contact_link(&link),
            Err(e) => {
                self.say(format!("Not a contact link: {e}"));
                Err(e.to_string())
            }
        }
    }

    /// Accept a message request: trust them.
    pub fn accept_request(self: &Arc<Self>, user: &str) {
        let Ok(u) = UserId::parse(user) else { return };
        let n = self.name_of(&u);
        self.shared.contacts().trust(&u, &n, now_ms());
        self.say(format!("contact: trusted {n}"));
        self.refresh_contacts();
    }

    /// Block someone (they see nothing and cannot write).
    pub fn block(&self, user: &str, on: bool) {
        let Ok(u) = UserId::parse(user) else { return };
        if on {
            self.shared.contacts().block(&u, now_ms());
            self.say(format!("contact: blocked {}", self.name_of(&u)));
        } else {
            self.shared.contacts().unblock(&u, now_ms());
            self.say(format!("contact: unblocked {}", self.name_of(&u)));
        }
    }

    /// Write to a contact (queued until they can be reached).
    pub async fn send_text(&self, user: &str, text: &str) -> Result<(), String> {
        let u = UserId::parse(user).map_err(|e| e.to_string())?;
        if text.trim().is_empty() {
            return Ok(());
        }
        match self.net.send_text(&self.shared, &u, text.trim(), now_ms()).await {
            Ok(_) => {
                self.say("dm: sent");
                Ok(())
            }
            Err(e) => {
                self.say(format!("dm: not sent: {e}"));
                Err(e.to_string())
            }
        }
    }

    /// Invite a contact as an Editor to a project you host.
    pub async fn invite(&self, user: &str, project: &str) -> Result<(), String> {
        let u = UserId::parse(user).map_err(|e| e.to_string())?;
        let pid = ProjectId::new(project);
        match self.net.invite_contact(&self.shared, &pid, &u, EDITOR, now_ms()).await {
            Ok(_) => {
                self.say(format!("invite: sent for {}", self.title_of(&pid)));
                Ok(())
            }
            Err(e) => {
                self.say(format!("invite: not sent: {e}"));
                Err(e.to_string())
            }
        }
    }

    /// Join with an invite card from `user` (message `msg`).
    pub async fn accept_invite(self: &Arc<Self>, user: &str, msg: &str) -> Result<(), String> {
        let u = UserId::parse(user).map_err(|e| e.to_string())?;
        let card = self
            .shared
            .contacts()
            .conversation(&u)
            .and_then(|c| c.entries().iter().find(|e| e.msg.id.0 == msg).map(|e| e.msg.body.clone()))
            .and_then(|b| if let Body::Invite(i) = b { Some(i) } else { None })
            .ok_or("That invite is gone")?;
        let pid = ProjectId::new(card.project.as_str());
        self.say("Asking the host…");
        match self.net.accept_invite(&self.shared, &u, &card, now_ms()).await {
            Ok(Standing::Member(role)) => {
                lock(&self.st).selected = Some(pid);
                self.say(format!("join: in as {}", role_name(&role)));
                self.report_here();
                self.sync_joined();
                Ok(())
            }
            Ok(Standing::Pending) => {
                self.say("join: waiting for the host to let you in");
                Ok(())
            }
            Ok(s) => {
                self.say(format!("join: {s:?}"));
                Err(format!("{s:?}"))
            }
            Err(e) => {
                self.say(format!("join refused: {e}"));
                Err(e.to_string())
            }
        }
    }

    // talkback

    /// Mute or unmute your mic.
    pub fn set_mic_muted(&self, muted: bool) {
        if let Some(t) = &self.talk {
            t.link.switch().set_muted(muted);
            self.say(if muted { "Mic muted" } else { "Mic unmuted" });
        }
    }

    /// Push to talk on or off.
    pub fn set_push_to_talk(&self, on: bool) {
        if let Some(t) = &self.talk {
            let s = t.link.switch();
            s.set_push_to_talk(on);
            s.set_pressed(false);
        }
    }

    /// Hold (or let go of) the talk button.
    pub fn set_pressed(&self, on: bool) {
        if let Some(t) = &self.talk {
            t.link.switch().set_pressed(on);
        }
    }

    /// Mute everything you hear (the music is not touched).
    pub fn set_deaf(&self, on: bool) {
        lock(&self.st).deaf = on;
        if let Some(t) = &self.talk {
            t.link.bus().set_all_muted(on);
        }
    }

    /// How loud you hear someone (0 to 2).
    pub fn set_volume(&self, user: &str, gain: f32) {
        if let (Some(t), Ok(u)) = (&self.talk, UserId::parse(user)) {
            t.link.set_volume(&u, gain.clamp(0.0, 2.0));
        }
    }

    /// Set the volume you hear `user` at from a typed percentage (see `text::typed_volume`); the message says what it became.
    pub fn type_volume(&self, user: &str, text: &str) {
        let Ok(u) = UserId::parse(user) else { return };
        match crate::text::typed_volume(text) {
            Ok((gain, held)) => {
                self.set_volume(user, gain);
                let pct = crate::text::volume_percent(gain);
                self.say(if held {
                    format!("{} limited to {pct} (allowed 0 to 200%)", self.name_of(&u))
                } else {
                    format!("{} at {pct}", self.name_of(&u))
                });
            }
            Err(e) => self.say(e),
        }
    }

    /// Mute someone's mic, or everyone's (`user` none), in the selected project (`mic.manage`).
    pub async fn mute_mic(&self, user: Option<&str>, muted: bool) -> Result<(), String> {
        let t = self.talk.as_ref().ok_or("Talkback is off")?;
        let id = lock(&self.st).selected.clone().ok_or("Pick a project first")?;
        let u = match user {
            Some(s) => Some(UserId::parse(s).map_err(|e| e.to_string())?),
            None => None,
        };
        t.link.mute_mic(&id, u, muted, now_ms()).await.map_err(|code| {
            self.say(format!("Could not change the mic: {code}"));
            code
        })
    }

    // ---- what a screen shows ---------------------------------------------------------------

    fn talk_screen(&self, id: &ProjectId, hosted: bool, v: Option<&ProjectView>) -> TalkScreen {
        let Some(t) = &self.talk else {
            return TalkScreen { note: self.talk_error.clone(), state: "Talkback is off".into(), ..Default::default() };
        };
        let l = &t.link;
        let (sw, view) = (l.switch(), l.view());
        let following = view.project.as_ref() == Some(id);
        let st = if following { view.state.as_ref() } else { None };
        let can_manage = hosted || v.and_then(|v| v.right(perm::MIC_MANAGE)).is_some_and(|e| e.decision == Decision::Allowed);
        let muted = sw.muted();
        let state = if !view.can_talk {
            if view.error.is_some() { "Mic: talkback not reachable" } else { "Mic: your role only listens" }
        } else if t.mic.is_none() {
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
        let stats = l.bus().stats();
        let me = self.me();
        let people = v
            .map(|v| v.people.iter().filter(|p| p.user != me).cloned().collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let level = stats.iter().find(|s| s.id == p.user.as_str()).map(|s| s.level).unwrap_or(0.0);
                let talking = st.and_then(|s| s.speaker(&p.user)).is_some_and(|sp| sp.live) && level >= ACTIVE_LEVEL;
                let word = match st.and_then(|s| s.speaker(&p.user)) {
                    _ if st.is_some_and(|s| s.forced_mute(&p.user)) => "mic muted by host",
                    None => "no mic",
                    Some(sp) if !sp.live => "mic off",
                    Some(_) if level >= ACTIVE_LEVEL => "talking",
                    Some(_) => "mic on",
                };
                TalkPerson {
                    user: p.user.to_string(),
                    name: self.name_of(&p.user),
                    state: word.into(),
                    talking,
                    volume: l.volume(&p.user),
                    mic_muted: st.is_some_and(|s| s.muted.contains(&p.user)),
                }
            })
            .collect();
        let note = t.mic_error.as_ref().map(|e| {
            if e.contains("no audio") { "No mic found; you can listen.".to_string() } else { format!("The mic did not open ({e}); you can listen.") }
        });
        TalkScreen {
            available: true,
            note,
            muted,
            forced: sw.forced_mute(),
            push_to_talk: sw.push_to_talk(),
            live: sw.live(),
            can_talk: view.can_talk,
            deaf: lock(&self.st).deaf,
            can_manage,
            all_muted: st.is_some_and(|s| s.all_muted),
            state: state.into(),
            sent: view.sent,
            people,
        }
    }

    fn project_screen(&self, id: &ProjectId) -> Option<ProjectScreen> {
        let entry = self.shared.read(|l| l.entry(id).cloned())?;
        let me = self.me();
        let now = now_ms();
        let (hosted, view) = self.view_of(id);
        let shown = lock(&self.st).shown.clone().filter(|(p, _)| p == id).map(|(_, l)| l);
        let qr = shown.as_ref().and_then(|l| Qr::new(l).ok()).map(|q| QrImage { width: q.width as u32, dark: q.dark });
        let links = if hosted {
            self.shared.read(|l| {
                l.links(id)
                    .into_iter()
                    .map(|s| LinkRow { invite: s.invite.id.to_string(), line: link_line(s, now), live: link_live(s, now) })
                    .collect()
            })
        } else {
            vec![]
        };
        let pending = if hosted {
            self.shared
                .read(|l| l.pending(id))
                .into_iter()
                .map(|u| PersonRow { name: self.name_of(&u), user: u.to_string(), role: String::new(), apps: String::new(), me: false, host: false })
                .collect()
        } else {
            vec![]
        };
        let people = view
            .as_ref()
            .map(|v| {
                v.people
                    .iter()
                    .map(|p| PersonRow {
                        user: p.user.to_string(),
                        name: self.name_of(&p.user),
                        role: role_name(&p.role),
                        apps: p.apps.iter().map(|h| h.app.clone()).collect::<Vec<_>>().join(", "),
                        me: p.user == me,
                        host: p.user == v.host,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let questions = self
            .questions(id, hosted, now)
            .iter()
            .enumerate()
            .map(|(i, q)| QuestionRow { index: i as u32, line: question_line(q, |u| self.name_of(u)) })
            .collect();
        let grants = self
            .grants(id, hosted)
            .iter()
            .enumerate()
            .map(|(i, g)| GrantRow { index: i as u32, line: grant_line(g, &me, |u| self.name_of(u)), mine: g.owner == me })
            .collect();
        let items = Net::chat(&self.shared, id);
        let chat = items
            .iter()
            .rev()
            .take(100)
            .rev()
            .map(|i| ChatLine {
                id: i.message.id.to_string(),
                author: self.name_of(&i.message.author),
                text: match &i.deleted {
                    Some((by, _)) => format!("deleted by {}", self.name_of(by)),
                    None => i.message.text.clone(),
                },
                ago: ago(i.posted_ms, now),
                mine: i.message.author == me,
                mentions_me: i.mentions(&me),
                deleted: i.deleted.is_some(),
            })
            .collect();
        Some(ProjectScreen {
            id: id.to_string(),
            title: entry.title.clone(),
            hosted,
            role: role_name(&entry.role),
            host: self.name_of(&entry.host),
            link: shown,
            qr,
            links,
            pending,
            people,
            questions,
            grants,
            chat,
            talk: self.talk_screen(id, hosted, view.as_ref()),
        })
    }

    fn rows(&self, selected: Option<&ProjectId>) -> Vec<ProjectRow> {
        let me = self.me();
        let now = now_ms();
        let entries: Vec<_> = self.shared.read(|l| l.entries().into_iter().cloned().collect());
        entries
            .into_iter()
            .map(|e| {
                let hosted = e.host == me;
                ProjectRow {
                    id: e.id.to_string(),
                    title: e.title.clone(),
                    hosted,
                    role: role_name(&e.role),
                    selected: selected == Some(&e.id),
                    waiting: if hosted { self.shared.read(|l| l.pending(&e.id).len()) as u32 } else { 0 },
                    questions: self.questions(&e.id, hosted, now).len() as u32,
                }
            })
            .collect()
    }

    /// What a screen shows now.
    pub fn screen(&self) -> Screen {
        let me = self.me();
        let (selected, conversation, presences, message) = {
            let s = lock(&self.st);
            (s.selected.clone(), s.conversation.clone(), s.presences.clone(), s.message.clone())
        };
        let projects = self.rows(selected.as_ref());
        let snap = self.shared.contacts().snapshot();
        let requests: BTreeSet<UserId> = self.shared.contacts().requests().into_iter().collect();
        let last = |u: &UserId| {
            snap.conversations.iter().find(|c| c.with == *u).and_then(|c| c.entries().last()).map(|e| match &e.msg.body {
                Body::Text(t) => t.clone(),
                Body::Invite(i) => format!("Invite: {}", invite_title(i).unwrap_or(&i.project)),
            })
        };
        let mut contacts: Vec<ContactRow> = snap
            .book
            .list()
            .map(|c| ContactRow {
                user: c.user.to_string(),
                name: if c.name.is_empty() { short_id(&c.user) } else { c.name.clone() },
                state: match c.state {
                    ContactState::Trusted => "trusted",
                    ContactState::Blocked => "blocked",
                    _ if requests.contains(&c.user) => "request",
                    _ => "unknown",
                }
                .into(),
                presence: if c.state == ContactState::Trusted { presence_word(presences.get(&c.user)) } else { String::new() },
                last: last(&c.user).unwrap_or_default(),
            })
            .collect();
        for u in &requests {
            if !contacts.iter().any(|c| c.user == u.as_str()) {
                contacts.push(ContactRow {
                    user: u.to_string(),
                    name: short_id(u),
                    state: "request".into(),
                    presence: String::new(),
                    last: last(u).unwrap_or_default(),
                });
            }
        }
        let conversation = conversation.map(|u| {
            let conv = snap.conversations.iter().find(|c| c.with == u);
            let lines = conv
                .map(|c| {
                    c.entries()
                        .iter()
                        .map(|e| {
                            let (text, invite) = match &e.msg.body {
                                Body::Text(t) => (t.clone(), None),
                                Body::Invite(i) => (
                                    format!("Invite to {}", invite_title(i).unwrap_or(&i.project)),
                                    invite_link(&e.msg.from, i).map(|_| InviteCard {
                                        project: i.project.clone(),
                                        title: invite_title(i).unwrap_or(&i.project).to_string(),
                                        role: role_name(&RoleId::new(i.role.as_str())),
                                    }),
                                ),
                            };
                            DmLine { id: e.msg.id.0.clone(), mine: e.msg.from == me, text, delivery: delivery_word(e.delivery).into(), invite }
                        })
                        .collect()
                })
                .unwrap_or_default();
            let trusted = snap.book.get(&u).is_some_and(|c| c.state == ContactState::Trusted);
            ConversationScreen {
                peer: u.to_string(),
                name: self.name_of(&u),
                request: conv.is_some_and(|c| c.request),
                trusted,
                lines,
                invite_to: projects.iter().filter(|p| p.hosted).cloned().collect(),
            }
        });
        Screen {
            me: me.to_string(),
            name: self.name.clone(),
            message,
            waiting_for: self.shared.read(|l| l.requests().iter().map(|r| r.title.clone().unwrap_or_else(|| r.project.to_string())).collect()),
            project: selected.as_ref().and_then(|id| self.project_screen(id)),
            projects,
            contacts,
            conversation,
            contact_qr: Qr::new(&self.contact_link()).ok().map(|q| QrImage { width: q.width as u32, dark: q.dark }),
            contact_link: self.contact_link(),
            online: self.shared.online().into_iter().filter(|o| o.user != me).map(|o| o.name).collect(),
        }
    }
}
