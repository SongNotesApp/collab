//! The API Dart sees: commands and reads of collab-core's driver, nothing else. Commands that
//! fail return the reason and also leave a line in the next [`Screen::message`].
//!
//! The structs mirror `collab_core::driver`'s field for field (flutter_rust_bridge only scans
//! this module).

use crate::host;
use collab_core::driver::{self as core, Answer, Config, Devices, LinkKind};
use flutter_rust_bridge::frb;
use weirdnet_audio_engine::{AudioSink, AudioSource, CpalSink, CpalSource};
use weirdnet_net::{DiscoveryMode, NodeConfig};

/// How the app starts.
pub struct StartOptions {
    /// The app's files folder (the identity, the library and the contacts go in it).
    pub home: String,
    /// The name your contact link suggests; empty for "SongNotes" and your short id.
    pub name: String,
    /// Listen addresses (multiaddrs); empty for all interfaces, TCP and QUIC, any port.
    pub listen: Vec<String>,
    /// Find peers on the local network.
    pub discovery: bool,
    /// The addresses links carry: empty for none, `["self"]` for this node's own, else these.
    pub link_addrs: Vec<String>,
    /// A presence directory, `PEER_ID@ADDR`; empty for none.
    pub presence: String,
    /// The mic: "default" (the phone's), "off", "tone" (a test voice) or "echo" (plays back
    /// what you hear, for measuring the round trip).
    pub mic: String,
    /// What you hear: "default" (the phone's output) or "none".
    pub output: String,
    /// Print what happens to the log.
    pub log: bool,
}

pub struct QrImage {
    pub width: u32,
    pub dark: Vec<bool>,
}

pub struct ProjectRow {
    pub id: String,
    pub title: String,
    pub hosted: bool,
    pub role: String,
    pub selected: bool,
    pub waiting: u32,
    pub questions: u32,
}

pub struct LinkRow {
    pub invite: String,
    pub line: String,
    pub live: bool,
}

pub struct PersonRow {
    pub user: String,
    pub name: String,
    pub role: String,
    pub apps: String,
    pub me: bool,
    pub host: bool,
}

pub struct QuestionRow {
    pub index: u32,
    pub line: String,
}

pub struct GrantRow {
    pub index: u32,
    pub line: String,
    pub mine: bool,
}

pub struct ChatLine {
    pub id: String,
    pub author: String,
    pub text: String,
    pub ago: String,
    pub mine: bool,
    pub mentions_me: bool,
    pub deleted: bool,
}

pub struct TalkPerson {
    pub user: String,
    pub name: String,
    pub state: String,
    pub talking: bool,
    pub volume: f32,
    pub mic_muted: bool,
}

pub struct TalkScreen {
    pub available: bool,
    pub note: Option<String>,
    pub muted: bool,
    pub forced: bool,
    pub push_to_talk: bool,
    pub live: bool,
    pub can_talk: bool,
    pub deaf: bool,
    pub can_manage: bool,
    pub all_muted: bool,
    pub state: String,
    pub sent: u64,
    pub people: Vec<TalkPerson>,
}

pub struct ProjectScreen {
    pub id: String,
    pub title: String,
    pub hosted: bool,
    pub role: String,
    pub host: String,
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

pub struct ContactRow {
    pub user: String,
    pub name: String,
    pub state: String,
    pub presence: String,
    pub last: String,
}

pub struct InviteCard {
    pub project: String,
    pub title: String,
    pub role: String,
}

pub struct DmLine {
    pub id: String,
    pub mine: bool,
    pub text: String,
    pub delivery: String,
    pub invite: Option<InviteCard>,
}

pub struct ConversationScreen {
    pub peer: String,
    pub name: String,
    pub request: bool,
    pub trusted: bool,
    pub lines: Vec<DmLine>,
    pub invite_to: Vec<ProjectRow>,
}

/// Everything the app draws, read in one call.
pub struct Screen {
    pub me: String,
    pub name: String,
    pub message: String,
    pub projects: Vec<ProjectRow>,
    pub waiting_for: Vec<String>,
    pub project: Option<ProjectScreen>,
    pub contacts: Vec<ContactRow>,
    pub conversation: Option<ConversationScreen>,
    pub contact_link: String,
    pub contact_qr: Option<QrImage>,
    pub online: Vec<String>,
}

/// Something worth a notification. `kind` is "join", "consent", "mention", "message",
/// "request", "invite" or "standing".
pub struct Notice {
    pub kind: String,
    pub key: String,
    pub title: String,
    pub body: String,
    pub project: Option<String>,
    pub peer: Option<String>,
}

fn row(p: core::ProjectRow) -> ProjectRow {
    ProjectRow { id: p.id, title: p.title, hosted: p.hosted, role: p.role, selected: p.selected, waiting: p.waiting, questions: p.questions }
}

fn person(p: core::PersonRow) -> PersonRow {
    PersonRow { user: p.user, name: p.name, role: p.role, apps: p.apps, me: p.me, host: p.host }
}

fn talk(t: core::TalkScreen) -> TalkScreen {
    TalkScreen {
        available: t.available,
        note: t.note,
        muted: t.muted,
        forced: t.forced,
        push_to_talk: t.push_to_talk,
        live: t.live,
        can_talk: t.can_talk,
        deaf: t.deaf,
        can_manage: t.can_manage,
        all_muted: t.all_muted,
        state: t.state,
        sent: t.sent,
        people: t
            .people
            .into_iter()
            .map(|p| TalkPerson { user: p.user, name: p.name, state: p.state, talking: p.talking, volume: p.volume, mic_muted: p.mic_muted })
            .collect(),
    }
}

fn project(p: core::ProjectScreen) -> ProjectScreen {
    ProjectScreen {
        id: p.id,
        title: p.title,
        hosted: p.hosted,
        role: p.role,
        host: p.host,
        link: p.link,
        qr: p.qr.map(|q| QrImage { width: q.width, dark: q.dark }),
        links: p.links.into_iter().map(|l| LinkRow { invite: l.invite, line: l.line, live: l.live }).collect(),
        pending: p.pending.into_iter().map(person).collect(),
        people: p.people.into_iter().map(person).collect(),
        questions: p.questions.into_iter().map(|q| QuestionRow { index: q.index, line: q.line }).collect(),
        grants: p.grants.into_iter().map(|g| GrantRow { index: g.index, line: g.line, mine: g.mine }).collect(),
        chat: p
            .chat
            .into_iter()
            .map(|c| ChatLine { id: c.id, author: c.author, text: c.text, ago: c.ago, mine: c.mine, mentions_me: c.mentions_me, deleted: c.deleted })
            .collect(),
        talk: talk(p.talk),
    }
}

fn screen_of(s: core::Screen) -> Screen {
    Screen {
        me: s.me,
        name: s.name,
        message: s.message.unwrap_or_default(),
        projects: s.projects.into_iter().map(row).collect(),
        waiting_for: s.waiting_for,
        project: s.project.map(project),
        contacts: s
            .contacts
            .into_iter()
            .map(|c| ContactRow { user: c.user, name: c.name, state: c.state, presence: c.presence, last: c.last })
            .collect(),
        conversation: s.conversation.map(|c| ConversationScreen {
            peer: c.peer,
            name: c.name,
            request: c.request,
            trusted: c.trusted,
            lines: c
                .lines
                .into_iter()
                .map(|l| DmLine {
                    id: l.id,
                    mine: l.mine,
                    text: l.text,
                    delivery: l.delivery,
                    invite: l.invite.map(|i| InviteCard { project: i.project, title: i.title, role: i.role }),
                })
                .collect(),
            invite_to: c.invite_to.into_iter().map(row).collect(),
        }),
        contact_link: s.contact_link,
        contact_qr: s.contact_qr.map(|q| QrImage { width: q.width, dark: q.dark }),
        online: s.online,
    }
}

fn devices(mic: String, output: String) -> Option<Box<dyn FnOnce() -> Result<Devices, String> + Send>> {
    if mic == "off" && output == "none" {
        return None;
    }
    Some(Box::new(move || {
        if mic == "echo" {
            let (src, sink) = collab_core::talk::echo_pair();
            return Ok((Some(Box::new(src) as Box<dyn AudioSource>), Some(Box::new(sink) as Box<dyn AudioSink>)));
        }
        let out: Option<Box<dyn AudioSink>> = match output.as_str() {
            "none" => None,
            _ => {
                let s = CpalSink::new();
                // no output device leaves you talking without hearing, rather than no talkback
                match s.default_config() {
                    Ok(_) => Some(Box::new(s)),
                    Err(e) => {
                        eprintln!("collab: no output: {e}");
                        None
                    }
                }
            }
        };
        let src: Option<Box<dyn AudioSource>> = match mic.as_str() {
            "off" => None,
            "tone" => Some(Box::new(collab_core::talk::LoopSource::tone())),
            _ => Some(Box::new(CpalSource::new())),
        };
        Ok((src, out))
    }))
}

fn node(listen: &[String], discovery: bool) -> Result<NodeConfig, String> {
    let listen: Vec<String> =
        if listen.is_empty() { vec!["/ip4/0.0.0.0/tcp/0".into(), "/ip4/0.0.0.0/udp/0/quic-v1".into()] } else { listen.to_vec() };
    Ok(NodeConfig {
        listen: listen.iter().map(|s| s.parse().map_err(|e| format!("listen {s}: {e}"))).collect::<Result<_, _>>()?,
        discovery: DiscoveryMode::from_enabled(discovery),
        label: "songnotes-collab".into(),
        version: format!("songnotes-collab-android/{}", env!("CARGO_PKG_VERSION")),
        ..Default::default()
    })
}

/// Start the app's engine once (later calls do nothing). Returns your id.
pub fn start(opts: StartOptions) -> Result<String, String> {
    let directory = if opts.presence.trim().is_empty() {
        None
    } else {
        Some(collab_core::Directory::parse(opts.presence.trim()).ok_or("presence: expected PEER_ID@ADDR")?)
    };
    let link_addrs = match opts.link_addrs.as_slice() {
        [] => None,
        [s] if s == "self" => Some(vec![]),
        a => Some(a.to_vec()),
    };
    let cfg = Config {
        home: opts.home.into(),
        name: Some(opts.name).filter(|n| !n.trim().is_empty()),
        node: node(&opts.listen, opts.discovery)?,
        directory,
        link_addrs,
        log: opts.log,
    };
    let d = host::start(cfg, devices(opts.mic, opts.output))?;
    Ok(d.me().to_string())
}

#[frb(sync)]
/// What to draw now.
pub fn screen() -> Result<Screen, String> {
    Ok(screen_of(host::driver()?.screen()))
}

/// What to draw, or none when nothing changed since the last call. Polling with this redraws only
/// on a change, which keeps the app idle (and lets accessibility tools read it) between changes.
#[frb(sync)]
pub fn screen_if_changed() -> Result<Option<Screen>, String> {
    let now = host::driver()?.screen();
    // the send counter moves every round while the mic is open, and nothing draws it
    let mut key = now.clone();
    if let Some(p) = key.project.as_mut() {
        p.talk.sent = 0;
    }
    let mut last = host::last_screen().lock().map_err(|_| "screen lock".to_string())?;
    if last.as_ref() == Some(&key) {
        return Ok(None);
    }
    *last = Some(key);
    Ok(Some(screen_of(now)))
}

/// The notices since the last call.
#[frb(sync)]
pub fn take_notices() -> Result<Vec<Notice>, String> {
    Ok(host::driver()?
        .take_notices()
        .into_iter()
        .map(|n| Notice {
            kind: match n.kind {
                core::NoticeKind::JoinRequest => "join",
                core::NoticeKind::Consent => "consent",
                core::NoticeKind::Mention => "mention",
                core::NoticeKind::Message => "message",
                core::NoticeKind::MessageRequest => "request",
                core::NoticeKind::Invite => "invite",
                core::NoticeKind::Standing => "standing",
            }
            .into(),
            key: n.key,
            title: n.title,
            body: n.body,
            project: n.project,
            peer: n.peer,
        })
        .collect())
}

fn block<T>(f: impl std::future::Future<Output = T>) -> T {
    host::rt().block_on(f)
}

#[frb(sync)]
pub fn select(project: Option<String>) -> Result<(), String> {
    host::driver()?.select(project.as_deref());
    Ok(())
}

#[frb(sync)]
pub fn open_conversation(user: Option<String>) -> Result<(), String> {
    host::driver()?.open_conversation(user.as_deref());
    Ok(())
}

#[frb(sync)]
pub fn create_project(title: String) -> Result<String, String> {
    host::driver()?.create(&title)
}

/// `kind` is "viewer", "open-viewer" or "editor".
#[frb(sync)]
pub fn new_link(kind: String) -> Result<String, String> {
    let k = match kind.as_str() {
        "editor" => LinkKind::Editor,
        "open-viewer" => LinkKind::OpenViewer,
        _ => LinkKind::Viewer,
    };
    host::driver()?.new_link(k)
}

#[frb(sync)]
pub fn show_link(invite: String) -> Result<(), String> {
    host::driver()?.show_link(&invite);
    Ok(())
}

#[frb(sync)]
pub fn revoke_link(invite: String) -> Result<(), String> {
    host::driver()?.revoke_link(&invite);
    Ok(())
}

#[frb(sync)]
pub fn decide(user: String, approve: bool) -> Result<(), String> {
    host::driver()?.decide(&user, approve);
    Ok(())
}

/// Open a join, panel or contact link. Returns "member", "pending", "out", "banned", "own",
/// "open" or "contact".
pub fn open_link(text: String) -> Result<String, String> {
    let d = host::driver()?;
    block(d.open(&text))
}

/// `answer` is "once", "always" or "no".
pub fn answer(index: u32, answer: String) -> Result<(), String> {
    let a = match answer.as_str() {
        "once" => Answer::Once,
        "always" => Answer::Always,
        _ => Answer::No,
    };
    let d = host::driver()?;
    block(d.answer(index, a))
}

pub fn revoke_grant(index: u32) -> Result<(), String> {
    let d = host::driver()?;
    block(d.revoke_grant(index))
}

pub fn say_chat(text: String) -> Result<(), String> {
    let d = host::driver()?;
    block(d.say_chat(&text))
}

pub fn react(msg: String, reaction: String, add: bool) -> Result<(), String> {
    let d = host::driver()?;
    block(d.react(&msg, &reaction, add))
}

#[frb(sync)]
pub fn set_role(user: String, role: String) -> Result<(), String> {
    host::driver()?.set_role(&user, &role);
    Ok(())
}

#[frb(sync)]
pub fn kick(user: String) -> Result<(), String> {
    host::driver()?.kick(&user);
    Ok(())
}

#[frb(sync)]
pub fn add_contact(link: String) -> Result<(), String> {
    host::driver()?.add_contact(&link)
}

#[frb(sync)]
pub fn accept_request(user: String) -> Result<(), String> {
    host::driver()?.accept_request(&user);
    Ok(())
}

#[frb(sync)]
pub fn block_contact(user: String, blocked: bool) -> Result<(), String> {
    host::driver()?.block(&user, blocked);
    Ok(())
}

pub fn send_text(user: String, text: String) -> Result<(), String> {
    let d = host::driver()?;
    block(d.send_text(&user, &text))
}

pub fn invite(user: String, project: String) -> Result<(), String> {
    let d = host::driver()?;
    block(d.invite(&user, &project))
}

pub fn accept_invite(user: String, msg: String) -> Result<(), String> {
    let d = host::driver()?;
    block(d.accept_invite(&user, &msg))
}

#[frb(sync)]
pub fn set_mic_muted(muted: bool) -> Result<(), String> {
    host::driver()?.set_mic_muted(muted);
    Ok(())
}

#[frb(sync)]
pub fn set_push_to_talk(enabled: bool) -> Result<(), String> {
    host::driver()?.set_push_to_talk(enabled);
    Ok(())
}

#[frb(sync)]
pub fn set_pressed(pressed: bool) -> Result<(), String> {
    host::driver()?.set_pressed(pressed);
    Ok(())
}

#[frb(sync)]
pub fn set_deaf(deaf: bool) -> Result<(), String> {
    host::driver()?.set_deaf(deaf);
    Ok(())
}

#[frb(sync)]
pub fn set_volume(user: String, gain: f32) -> Result<(), String> {
    host::driver()?.set_volume(&user, gain);
    Ok(())
}

/// Set the volume you hear `user` at from a typed percentage ("80", "80%"); held to 0 to 200%, and the message says what it became.
#[frb(sync)]
pub fn type_volume(user: String, text: String) -> Result<(), String> {
    host::driver()?.type_volume(&user, &text);
    Ok(())
}

/// A role a host can give someone: its id (for `set_role`) and its name (as `PersonRow::role` shows it).
pub struct RoleChoice {
    pub id: String,
    pub name: String,
}

/// The roles a host gives people, in list order.
#[frb(sync)]
pub fn assignable_roles() -> Vec<RoleChoice> {
    collab_core::text::assignable_roles().into_iter().map(|(id, name)| RoleChoice { id: id.to_string(), name }).collect()
}

/// Mute someone's mic (or everyone's, `user` none) in the selected project.
pub fn mute_mic(user: Option<String>, muted: bool) -> Result<(), String> {
    let d = host::driver()?;
    block(d.mute_mic(user.as_deref(), muted))
}

/// The small version text the phone shows: `v1.0.1 · 1a2b3c4` (see the crate's build.rs).
#[frb(sync)]
pub fn version_label() -> String {
    crate::version::LABEL.to_string()
}

/// The About text for the version: `1.0.1 · build 1a2b3c4`, with uncommitted changes or a dev
/// build said.
#[frb(sync)]
pub fn version_about() -> String {
    crate::version::ABOUT.to_string()
}
