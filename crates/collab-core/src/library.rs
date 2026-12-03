//! The projects this app knows: the ones it hosts (with their full permission state) and the
//! ones it joined (a reference to the host's).
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use weirdnet_collab::{
    Approval, AuditEntry, ChatError, ChatItem, ChatLog, ChatMessage, ConsentGrant, Ctx, Decision, Duration, Effect, Explained, GrantStreams,
    InviteSpec, InviteState, Permission, Project, ProjectId, RecordId, Redeemed, Revocation, RoleId, Rule, Step, StreamId, Subject,
};
use weirdnet_songnotes::ConsentRequest;
use weirdnet_songnotes::service::{ChatPage, chat_perms, mentions_in};
use weirdnet_songnotes::{AnyLink, DeepLink, Here, JoinLink, Keypair, Panel, Person, ProjectView, UserId, roles};

/// One project in the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The project id.
    pub id: ProjectId,
    /// Its title.
    pub title: String,
    /// The host.
    pub host: UserId,
    /// Your role in it.
    pub role: RoleId,
    /// When it was created or joined, milliseconds since the epoch.
    pub since_ms: i64,
}

/// What opening a link means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    /// A join link for a project this app hosts: it is the host's own link.
    OwnLink(JoinLink),
    /// A join link for someone else's project: ask the host to let you in.
    Join(JoinLink),
    /// Open a panel of a project you know.
    Open(ProjectId, Panel),
    /// A panel link for a project you do not know.
    UnknownProject(DeepLink),
}

pub use weirdnet_songnotes::Standing;

/// Why a library call failed.
#[derive(Debug, thiserror::Error)]
pub enum LibError {
    /// No such project here.
    #[error("unknown project")]
    UnknownProject,
    /// The project is not hosted by this app.
    #[error("only the host can do that")]
    NotHost,
    /// The permission model refused.
    #[error("{0}")]
    Collab(#[from] weirdnet_collab::Error),
    /// The link does not name its host.
    #[error("the link does not say who hosts the project")]
    NoHost,
    /// A link did not parse.
    #[error("{0}")]
    Link(#[from] weirdnet_songnotes::LinkError),
    /// The saved library is unreadable.
    #[error("saved library: {0}")]
    Saved(String),
    /// The chat refused.
    #[error("chat: {0}")]
    Chat(#[from] ChatError),
    /// Too many open questions from one person.
    #[error("too many questions waiting")]
    TooMany,
    /// A file problem.
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// A join this app asked for and the host has not answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// The link used, as text.
    pub link: String,
    /// The project.
    pub project: ProjectId,
    /// Its title, if the host said.
    pub title: Option<String>,
    /// The host.
    pub host: UserId,
    /// When it was asked, milliseconds since the epoch.
    pub since_ms: i64,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    entries: BTreeMap<ProjectId, Entry>,
    hosted: BTreeMap<ProjectId, Project>,
    #[serde(default)]
    requests: BTreeMap<ProjectId, Request>,
    #[serde(default)]
    addrs: BTreeMap<UserId, Vec<String>>,
    #[serde(default)]
    consent_queue: Vec<ConsentRequest>,
    #[serde(default)]
    chats: BTreeMap<ProjectId, ChatLog>,
}

/// Open consent questions one person may have waiting in one project.
pub const MAX_QUESTIONS: usize = 32;

/// The app's projects.
pub struct Library {
    me: Keypair,
    saved: Saved,
}

/// A project id from a title: lowercase words joined by dashes, plus a short random suffix so
/// two projects with one title never collide.
fn project_id(title: &str, salt: &[u8]) -> String {
    let mut slug: String = title.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "project" } else { slug };
    let suffix: String = salt.iter().take(3).map(|b| format!("{b:02x}")).collect();
    format!("{}-{suffix}", slug.chars().take(40).collect::<String>())
}

impl Library {
    /// An empty library for this identity.
    pub fn new(me: Keypair) -> Self {
        Library { me, saved: Saved::default() }
    }

    /// Your key.
    pub fn key(&self) -> &Keypair {
        &self.me
    }

    /// Your user id.
    pub fn me(&self) -> UserId {
        UserId::of_keypair(&self.me)
    }

    /// The projects, newest first.
    pub fn entries(&self) -> Vec<&Entry> {
        let mut v: Vec<&Entry> = self.saved.entries.values().collect();
        v.sort_by(|a, b| b.since_ms.cmp(&a.since_ms).then(a.id.cmp(&b.id)));
        v
    }

    /// One project.
    pub fn entry(&self, id: &ProjectId) -> Option<&Entry> {
        self.saved.entries.get(id)
    }

    /// A project you host, with its permission state.
    pub fn hosted(&self, id: &ProjectId) -> Option<&Project> {
        self.saved.hosted.get(id)
    }

    /// The projects you host.
    pub fn hosted_ids(&self) -> Vec<ProjectId> {
        self.saved.hosted.keys().cloned().collect()
    }

    fn hosted_mut(&mut self, id: &ProjectId) -> Result<&mut Project, LibError> {
        if !self.saved.entries.contains_key(id) {
            return Err(LibError::UnknownProject);
        }
        self.saved.hosted.get_mut(id).ok_or(LibError::NotHost)
    }

    /// Start a project you host. Returns its id.
    pub fn create(&mut self, title: &str, now: i64) -> Result<ProjectId, LibError> {
        let mut salt = [0u8; 3];
        getrandom::fill(&mut salt).expect("the OS random source failed");
        let id = project_id(title, &salt);
        let project = Project::new(&id, &self.me, roles(), now)?;
        let pid = project.id().clone();
        self.saved.entries.insert(
            pid.clone(),
            Entry { id: pid.clone(), title: title.trim().to_string(), host: self.me(), role: RoleId::new(weirdnet_songnotes::HOST), since_ms: now },
        );
        self.saved.hosted.insert(pid.clone(), project);
        Ok(pid)
    }

    /// Rename a project.
    pub fn rename(&mut self, id: &ProjectId, title: &str) -> Result<(), LibError> {
        self.saved.entries.get_mut(id).ok_or(LibError::UnknownProject)?.title = title.trim().to_string();
        Ok(())
    }

    /// Forget a project (a hosted one loses its permission state).
    pub fn remove(&mut self, id: &ProjectId) -> Result<Entry, LibError> {
        self.saved.hosted.remove(id);
        self.saved.entries.remove(id).ok_or(LibError::UnknownProject)
    }

    /// A share link for a project you host: `role`, working for `ttl_ms`, for `max_uses` people.
    pub fn share_link(
        &mut self,
        id: &ProjectId,
        role: &str,
        ttl_ms: i64,
        max_uses: Option<u32>,
        approval: Approval,
        now: i64,
    ) -> Result<JoinLink, LibError> {
        let me = self.me.clone();
        let p = self.hosted_mut(id)?;
        let inv = p.create_invite(&me, InviteSpec { role: RoleId::new(role), to: None, expires_ms: now + ttl_ms, max_uses, approval }, now)?;
        Ok(JoinLink::new(id.clone(), inv.id).with_host(self.me()))
    }

    /// A direct invite to a contact, as a link only they can use.
    pub fn invite_contact(&mut self, id: &ProjectId, user: &UserId, role: &str, ttl_ms: i64, now: i64) -> Result<JoinLink, LibError> {
        let me = self.me.clone();
        let p = self.hosted_mut(id)?;
        let spec =
            InviteSpec { role: RoleId::new(role), to: Some(user.clone()), expires_ms: now + ttl_ms, max_uses: Some(1), approval: Approval::Auto };
        let inv = p.create_invite(&me, spec, now)?;
        Ok(JoinLink::new(id.clone(), inv.id).with_host(self.me()))
    }

    /// Someone asked to join through `link` (this app is the host): in, or waiting.
    pub fn handle_join(&mut self, link: &JoinLink, who: &UserId, now: i64) -> Result<Redeemed, LibError> {
        let me = self.me.clone();
        let p = self.hosted_mut(&link.project)?;
        Ok(p.redeem(&me, &link.invite, who, now)?)
    }

    /// The host let you in (this app joined): remember the project.
    pub fn joined(&mut self, id: &ProjectId, title: &str, host: &UserId, role: &RoleId, now: i64) {
        self.saved.requests.remove(id);
        self.saved
            .entries
            .insert(id.clone(), Entry { id: id.clone(), title: title.to_string(), host: host.clone(), role: role.clone(), since_ms: now });
    }

    /// You asked to join and the host has not let you in yet: remember the request.
    pub fn requested(&mut self, link: &JoinLink, title: Option<String>, now: i64) -> Result<(), LibError> {
        let host = link.host.clone().ok_or(LibError::NoHost)?;
        self.saved
            .requests
            .insert(link.project.clone(), Request { link: link.to_string(), project: link.project.clone(), title, host, since_ms: now });
        Ok(())
    }

    /// Joins waiting for a host, newest first.
    pub fn requests(&self) -> Vec<&Request> {
        let mut v: Vec<&Request> = self.saved.requests.values().collect();
        v.sort_by(|a, b| b.since_ms.cmp(&a.since_ms).then(a.project.cmp(&b.project)));
        v
    }

    /// Drop a join request (the host turned you away, or you gave up).
    pub fn forget_request(&mut self, id: &ProjectId) -> Option<Request> {
        self.saved.requests.remove(id)
    }

    /// The links of a project you host, oldest first, with their use and state.
    pub fn links(&self, id: &ProjectId) -> Vec<&InviteState> {
        let mut v: Vec<&InviteState> = self.saved.hosted.get(id).map(|p| p.invites().collect()).unwrap_or_default();
        v.sort_by(|a, b| a.invite.created_ms.cmp(&b.invite.created_ms).then(a.invite.id.cmp(&b.invite.id)));
        v
    }

    /// The link text for one of your invites.
    pub fn link_for(&self, id: &ProjectId, invite: &RecordId) -> JoinLink {
        JoinLink::new(id.clone(), invite.clone()).with_host(self.me())
    }

    /// Revoke a link. With `end_sessions`, people who came in through it leave. Returns who left.
    pub fn revoke_link(&mut self, id: &ProjectId, invite: &RecordId, end_sessions: bool, now: i64) -> Result<Vec<UserId>, LibError> {
        let me = self.me.clone();
        Ok(self.hosted_mut(id)?.revoke_invite(&me, invite, end_sessions, now)?)
    }

    /// Where `who` stands in a project you host.
    pub fn status_of(&self, id: &ProjectId, who: &UserId) -> Result<Standing, LibError> {
        let p = self.saved.hosted.get(id).ok_or(LibError::UnknownProject)?;
        Ok(if p.is_banned(who) {
            Standing::Banned
        } else if let Some(m) = p.member(who) {
            Standing::Member(m.role.clone())
        } else if p.pending().iter().any(|r| &r.user == who) {
            Standing::Pending
        } else {
            Standing::Out
        })
    }

    /// The view of a project you host that `who` may see, with `apps` saying which apps each
    /// person is in. Members only.
    pub fn view_for(&self, id: &ProjectId, who: &UserId, apps: impl Fn(&UserId) -> Vec<Here>, now: i64) -> Result<ProjectView, LibError> {
        let p = self.saved.hosted.get(id).ok_or(LibError::UnknownProject)?;
        let standing = self.status_of(id, who)?;
        if !matches!(standing, Standing::Member(_)) {
            return Err(LibError::Collab(weirdnet_collab::Error::NotMember));
        }
        let host = p.host().clone();
        let mut people: Vec<Person> = p.members().map(|m| Person { user: m.user.clone(), role: m.role.clone(), apps: apps(&m.user) }).collect();
        people.sort_by_key(|x| (x.user != host, x.user.to_string()));
        let title = self.saved.entries.get(id).map(|e| e.title.clone()).unwrap_or_else(|| id.to_string());
        let mut audit: Vec<_> = p.audit_for(who).into_iter().cloned().collect();
        audit.sort_by_key(|e| e.at_ms);
        let mut v = ProjectView {
            project: id.clone(),
            title,
            host,
            standing,
            people,
            audit,
            at_ms: now,
            consent_requests: vec![],
            grants: vec![],
            rights: vec![],
        };
        v.consent_requests = self.questions_for(id, who);
        v.grants = self.grants_of(id, who);
        v.rights = self.rights_of(id, who, now);
        Ok(v)
    }

    /// The host's answer about a project you joined: your role and its title follow it; if you
    /// are out or banned the project leaves your list. Returns whether you are still in.
    pub fn apply_view(&mut self, view: &ProjectView) -> bool {
        match &view.standing {
            Standing::Member(role) => {
                if let Some(e) = self.saved.entries.get_mut(&view.project) {
                    e.role = role.clone();
                    e.title = view.title.clone();
                }
                true
            }
            _ => {
                self.left(&view.project);
                false
            }
        }
    }

    /// You are no longer in a project you joined: forget it.
    pub fn left(&mut self, id: &ProjectId) {
        if !self.saved.hosted.contains_key(id) {
            self.saved.entries.remove(id);
        }
    }

    /// Change someone's role in a project you host.
    pub fn set_role(&mut self, id: &ProjectId, who: &UserId, role: &str, now: i64) -> Result<(), LibError> {
        let me = self.me.clone();
        Ok(self.hosted_mut(id)?.set_role(&me, who, &RoleId::new(role), now)?)
    }

    /// Remove someone from a project you host; they can come back with a new link.
    pub fn kick(&mut self, id: &ProjectId, who: &UserId, now: i64) -> Result<(), LibError> {
        let me = self.me.clone();
        Ok(self.hosted_mut(id)?.kick(&me, who, now)?)
    }

    /// Ban someone from a project you host: no link lets them back.
    pub fn ban(&mut self, id: &ProjectId, who: &UserId, now: i64) -> Result<(), LibError> {
        let me = self.me.clone();
        Ok(self.hosted_mut(id)?.ban(&me, who, now)?)
    }

    /// Remember addresses that reached `user` (from a link), to dial them again later.
    pub fn remember_addrs(&mut self, user: &UserId, addrs: &[String]) {
        self.saved.addrs.insert(user.clone(), addrs.to_vec());
    }

    /// Addresses remembered for `user`.
    pub fn addrs_of(&self, user: &UserId) -> Vec<String> {
        self.saved.addrs.get(user).cloned().unwrap_or_default()
    }

    /// People waiting for approval in a project you host.
    pub fn pending(&self, id: &ProjectId) -> Vec<UserId> {
        self.saved.hosted.get(id).map(|p| p.pending().iter().map(|r| r.user.clone()).collect()).unwrap_or_default()
    }

    /// Let a waiting person in.
    pub fn approve(&mut self, id: &ProjectId, who: &UserId, now: i64) -> Result<(), LibError> {
        let me = self.me.clone();
        Ok(self.hosted_mut(id)?.approve(&me, who, now)?)
    }

    /// Turn a waiting person away.
    pub fn deny(&mut self, id: &ProjectId, who: &UserId, now: i64) -> Result<(), LibError> {
        let me = self.me.clone();
        Ok(self.hosted_mut(id)?.deny(&me, who, now)?)
    }

    /// The decision for `who` and `permission` in a hosted project, with its reason chain.
    pub fn explain(&self, id: &ProjectId, who: &UserId, permission: &str, now: i64) -> Result<Explained, LibError> {
        let p = self.saved.hosted.get(id).ok_or(LibError::NotHost)?;
        Ok(p.decide(who, &Permission::new(permission), &Ctx::at(now)))
    }

    // ---- permissions and consent (C4) ------------------------------------------------------

    fn hosted_ref(&self, id: &ProjectId) -> Result<&Project, LibError> {
        self.saved.hosted.get(id).ok_or(LibError::UnknownProject)
    }

    fn require_member(&self, id: &ProjectId, who: &UserId) -> Result<(), LibError> {
        match self.status_of(id, who)? {
            Standing::Member(_) => Ok(()),
            _ => Err(LibError::Collab(weirdnet_collab::Error::NotMember)),
        }
    }

    /// `who`'s decision for `permission` (to `owner`'s audio) in a project you host, without side effects: no consent
    /// question is queued and no once-only consent is used up. Members only.
    pub fn decide(&self, id: &ProjectId, who: &UserId, permission: &str, owner: Option<&UserId>, now: i64) -> Result<Explained, LibError> {
        self.require_member(id, who)?;
        let p = self.hosted_ref(id)?;
        let mut ctx = Ctx::at(now);
        if let Some(o) = owner {
            ctx = ctx.audio(o, None);
        }
        Ok(p.decide(who, &Permission::new(permission), &ctx))
    }

    /// May `who` do `permission` in a project you host (to `owner`'s audio, one `stream`)? A
    /// "needs consent" answer queues the question for the owner. With `act`, `who` is doing it
    /// now, so a once-only consent that allowed it is used up.
    #[allow(clippy::too_many_arguments)]
    pub fn can(
        &mut self,
        id: &ProjectId,
        who: &UserId,
        permission: &str,
        owner: Option<&UserId>,
        stream: Option<&str>,
        act: bool,
        now: i64,
    ) -> Result<Explained, LibError> {
        self.require_member(id, who)?;
        let p = self.hosted_ref(id)?;
        let mut ctx = Ctx::at(now);
        if let Some(o) = owner {
            ctx = ctx.audio(o, stream);
        }
        let e = p.decide(who, &Permission::new(permission), &ctx);
        match &e.decision {
            Decision::NeedsConsent { owner } => {
                let q = ConsentRequest {
                    project: id.clone(),
                    requester: who.clone(),
                    owner: owner.clone(),
                    permission: Permission::new(permission),
                    stream: stream.map(StreamId::new),
                };
                let queue = &mut self.saved.consent_queue;
                if !queue.contains(&q) {
                    if queue.iter().filter(|x| x.project == *id && x.requester == *who).count() >= MAX_QUESTIONS {
                        return Err(LibError::TooMany);
                    }
                    queue.push(q);
                }
            }
            Decision::Allowed if act => {
                let once = e.chain.iter().find_map(|s| match s {
                    Step::Consent { grant, duration: Duration::Once, .. } => Some(grant.clone()),
                    _ => None,
                });
                if let Some(g) = once {
                    self.hosted_mut(id)?.spend_consent(&g, now)?;
                }
            }
            _ => {}
        }
        Ok(e)
    }

    /// Consent questions waiting for `owner` in a project you host, oldest first.
    pub fn questions_for(&self, id: &ProjectId, owner: &UserId) -> Vec<ConsentRequest> {
        self.saved.consent_queue.iter().filter(|q| &q.project == id && &q.owner == owner).cloned().collect()
    }

    fn answered(&mut self, g: &ConsentGrant) {
        self.saved.consent_queue.retain(|q| {
            !(q.project == g.project && q.owner == g.owner && q.requester == g.grantee && q.permission == g.permission && g.covers(q.stream.as_ref()))
        });
    }

    /// Take in a consent `from` signed (they must be its owner) for a project you host.
    pub fn accept_grant(&mut self, from: &UserId, g: ConsentGrant, entry: Option<AuditEntry>) -> Result<(), LibError> {
        if &g.owner != from {
            return Err(LibError::Collab(weirdnet_collab::Error::NotOwner));
        }
        self.require_member(&g.project, from)?;
        let p = self.hosted_mut(&g.project)?;
        match entry {
            Some(e) => p.accept_consent_logged(g.clone(), e)?,
            None => p.accept_consent(g.clone())?,
        }
        self.answered(&g);
        Ok(())
    }

    /// Take in a revocation `from` signed (they must own the grant) for a project you host.
    pub fn accept_revocation(&mut self, id: &ProjectId, from: &UserId, r: Revocation, entry: Option<AuditEntry>) -> Result<(), LibError> {
        if &r.owner != from {
            return Err(LibError::Collab(weirdnet_collab::Error::NotOwner));
        }
        let p = self.hosted_mut(id)?;
        match entry {
            Some(e) => p.accept_revocation_logged(r, e)?,
            None => p.accept_revocation(r)?,
        }
        Ok(())
    }

    /// `from` (the owner) says no to a question in a project you host.
    pub fn decline(&mut self, from: &UserId, q: &ConsentRequest) -> Result<bool, LibError> {
        if &q.owner != from {
            return Err(LibError::Collab(weirdnet_collab::Error::NotOwner));
        }
        let before = self.saved.consent_queue.len();
        self.saved.consent_queue.retain(|x| x != q);
        Ok(self.saved.consent_queue.len() != before)
    }

    /// Say yes to a question about your own audio, signed with your key. In a project you host
    /// it takes effect here (and is in the audit); for a joined project, send the grant to the
    /// host with the audit entry you signed for it.
    pub fn sign_grant(
        &mut self,
        q: &ConsentRequest,
        how: Duration,
        all_streams: bool,
        now: i64,
    ) -> Result<(ConsentGrant, Option<AuditEntry>), LibError> {
        if q.owner != self.me() {
            return Err(LibError::Collab(weirdnet_collab::Error::NotOwner));
        }
        if self.saved.hosted.contains_key(&q.project) {
            let me = self.me.clone();
            let streams = match (&q.stream, all_streams) {
                (Some(s), false) => GrantStreams::Only(vec![s.clone()]),
                _ => GrantStreams::All,
            };
            let g = self.hosted_mut(&q.project)?.grant_consent(&me, &q.requester, q.permission.as_str(), streams, how, now)?;
            self.answered(&g);
            return Ok((g, None));
        }
        let g = weirdnet_songnotes::service::sign_grant(&self.me, q, how, all_streams, now).map_err(|e| LibError::Saved(e.to_string()))?;
        let e = AuditEntry::for_grant(&self.me, &g).map_err(|e| LibError::Saved(e.to_string()))?;
        Ok((g, Some(e)))
    }

    /// Take back a grant you gave. In a project you host it takes effect here; for a joined
    /// project, send the revocation to the host with its audit entry.
    pub fn sign_revocation(&mut self, g: &ConsentGrant, now: i64) -> Result<(Revocation, Option<AuditEntry>), LibError> {
        if g.owner != self.me() {
            return Err(LibError::Collab(weirdnet_collab::Error::NotOwner));
        }
        if self.saved.hosted.contains_key(&g.project) {
            let me = self.me.clone();
            return Ok((self.hosted_mut(&g.project)?.revoke_consent(&me, &g.id, now)?, None));
        }
        let r = weirdnet_songnotes::service::sign_revocation(&self.me, g, now).map_err(|e| LibError::Saved(e.to_string()))?;
        let e = AuditEntry::for_revocation(&self.me, &r).map_err(|e| LibError::Saved(e.to_string()))?;
        Ok((r, Some(e)))
    }

    /// The hosted project holding grant `grant`.
    pub fn project_of_grant(&self, grant: &RecordId) -> Option<ProjectId> {
        self.saved.hosted.iter().find(|(_, p)| p.members().any(|m| p.consents_of(&m.user).any(|g| &g.id == grant))).map(|(id, _)| id.clone())
    }

    /// Live grants in a project you host that `who` gave or holds.
    pub fn grants_of(&self, id: &ProjectId, who: &UserId) -> Vec<ConsentGrant> {
        let Some(p) = self.saved.hosted.get(id) else { return vec![] };
        let mut v: Vec<ConsentGrant> =
            p.members().flat_map(|m| p.consents_of(&m.user)).filter(|g| &g.owner == who || &g.grantee == who).cloned().collect();
        v.sort_by_key(|g| g.granted_ms);
        v
    }

    /// `who`'s decision for every permission in a project you host.
    pub fn rights_of(&self, id: &ProjectId, who: &UserId, now: i64) -> Vec<Explained> {
        let Some(p) = self.saved.hosted.get(id) else { return vec![] };
        p.roles().catalog().iter().map(|perm| p.decide(who, perm, &Ctx::at(now))).collect()
    }

    /// Set a project-level override for one person or a role in a project you host. It holds in
    /// every app. Replaces an earlier override for the same person (or role) and permission.
    pub fn set_override(&mut self, id: &ProjectId, subject: Subject, permission: &str, effect: Effect, now: i64) -> Result<RecordId, LibError> {
        let me = self.me.clone();
        let old: Vec<RecordId> =
            self.overrides(id).into_iter().filter(|r| r.subject == subject && r.permission.as_str() == permission).map(|r| r.id.clone()).collect();
        let p = self.hosted_mut(id)?;
        for r in old {
            p.remove_rule(&me, &r, now)?;
        }
        Ok(p.set_rule(&me, subject, permission, effect, None, now)?)
    }

    /// Clear the override for `subject` and `permission`. Returns whether there was one.
    pub fn clear_override(&mut self, id: &ProjectId, subject: &Subject, permission: &str, now: i64) -> Result<bool, LibError> {
        let me = self.me.clone();
        let old: Vec<RecordId> =
            self.overrides(id).into_iter().filter(|r| &r.subject == subject && r.permission.as_str() == permission).map(|r| r.id.clone()).collect();
        let p = self.hosted_mut(id)?;
        for r in &old {
            p.remove_rule(&me, r, now)?;
        }
        Ok(!old.is_empty())
    }

    /// The overrides in a project you host.
    pub fn overrides(&self, id: &ProjectId) -> Vec<&Rule> {
        self.saved.hosted.get(id).map(|p| p.rules().iter().collect()).unwrap_or_default()
    }

    /// The override for `subject` and `permission`, if any.
    pub fn override_for(&self, id: &ProjectId, subject: &Subject, permission: &str) -> Option<Effect> {
        self.overrides(id).into_iter().rev().find(|r| &r.subject == subject && r.permission.as_str() == permission).map(|r| r.effect)
    }

    /// Who may record whom in a project you host: (recorder, owner, decision), recorders and
    /// owners in member order, nobody paired with themselves.
    pub fn who_records_whom(&self, id: &ProjectId, now: i64) -> Vec<(UserId, UserId, Explained)> {
        let Some(p) = self.saved.hosted.get(id) else { return vec![] };
        let users: Vec<UserId> = p.members().map(|m| m.user.clone()).collect();
        let perm = Permission::new(weirdnet_songnotes::perm::STREAM_RECORD);
        let mut v = vec![];
        for r in &users {
            for o in users.iter().filter(|o| *o != r) {
                v.push((r.clone(), o.clone(), p.decide(r, &perm, &Ctx::at(now).audio(o, None))));
            }
        }
        v
    }

    // ---- chat (C4b) -----------------------------------------------------------------------

    /// Take in a chat message `from` posted to a project you host.
    pub fn say(&mut self, from: &UserId, m: ChatMessage, now: i64) -> Result<u64, LibError> {
        let id = m.project.clone();
        let p = self.saved.hosted.get(&id).ok_or(LibError::UnknownProject)?;
        let log = self.saved.chats.entry(id).or_default();
        Ok(log.post(p, &chat_perms(), from, m, now)?)
    }

    /// Post `text` yourself to a project you host; `@word` mentions are resolved against its
    /// members.
    pub fn say_own(&mut self, id: &ProjectId, text: &str, now: i64) -> Result<u64, LibError> {
        let people: Vec<UserId> = self.hosted_ref(id)?.members().map(|m| m.user.clone()).collect();
        let m = ChatMessage::sign(&self.me, id, text, mentions_in(text, &people), now).map_err(|e| LibError::Saved(e.to_string()))?;
        let me = self.me();
        self.say(&me, m, now)
    }

    /// `who` reacts to a message in a project you host.
    pub fn react(&mut self, id: &ProjectId, who: &UserId, msg: &RecordId, reaction: &str, on: bool, now: i64) -> Result<u64, LibError> {
        let p = self.saved.hosted.get(id).ok_or(LibError::UnknownProject)?;
        Ok(self.saved.chats.entry(id.clone()).or_default().react(p, &chat_perms(), who, msg, reaction, on, now)?)
    }

    /// `who` deletes a message in a project you host.
    pub fn unsay(&mut self, id: &ProjectId, who: &UserId, msg: &RecordId, now: i64) -> Result<u64, LibError> {
        let p = self.saved.hosted.get(id).ok_or(LibError::UnknownProject)?;
        Ok(self.saved.chats.entry(id.clone()).or_default().delete(p, &chat_perms(), who, msg, now)?)
    }

    /// The chat of a project you host changed after `since`, as `who` may read it.
    pub fn chat_since(&self, id: &ProjectId, who: &UserId, since: u64, now: i64) -> Result<ChatPage, LibError> {
        let p = self.saved.hosted.get(id).ok_or(LibError::UnknownProject)?;
        let empty = ChatLog::default();
        let log = self.saved.chats.get(id).unwrap_or(&empty);
        Ok(ChatPage { items: log.since(p, &chat_perms(), who, since, now)?, seq: log.seq() })
    }

    /// The chat of a project you host, every message.
    pub fn chat_items(&self, id: &ProjectId) -> Vec<ChatItem> {
        self.saved.chats.get(id).map(|l| l.items().to_vec()).unwrap_or_default()
    }

    /// What a pasted or clicked link means here.
    pub fn open(&self, link: &str) -> Result<Opened, LibError> {
        Ok(match link.parse::<AnyLink>()? {
            AnyLink::Join(j) if self.saved.hosted.contains_key(&j.project) => Opened::OwnLink(j),
            AnyLink::Join(j) => Opened::Join(j),
            AnyLink::Open(d) if self.saved.entries.contains_key(&d.project) => Opened::Open(d.project, d.panel),
            AnyLink::Open(d) => Opened::UnknownProject(d),
        })
    }

    /// Save to `path` (JSON, written to a temporary file and renamed).
    pub fn save(&self, path: &Path) -> Result<(), LibError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let bytes = serde_json::to_vec_pretty(&self.saved).map_err(|e| LibError::Saved(e.to_string()))?;
        let tmp = path.with_extension("part");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    /// Load from `path`, or an empty library if there is no file.
    pub fn load(me: Keypair, path: &Path) -> Result<Library, LibError> {
        if !path.exists() {
            return Ok(Library::new(me));
        }
        let saved: Saved = serde_json::from_slice(&std::fs::read(path)?).map_err(|e| LibError::Saved(e.to_string()))?;
        Ok(Library { me, saved })
    }
}
