//! The projects this app knows: the ones it hosts (with their full permission state) and the
//! ones it joined (a reference to the host's).
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use weirdnet_collab::{Approval, Ctx, Explained, InviteSpec, InviteState, Permission, Project, ProjectId, RecordId, Redeemed, RoleId};
use weirdnet_songnotes::{AnyLink, DeepLink, JoinLink, Keypair, Panel, UserId, roles};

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

/// Where someone stands in a project you host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Standing {
    /// A member with this role.
    Member(RoleId),
    /// Waiting for you.
    Pending,
    /// Not in: never asked, turned away, kicked or the link was revoked.
    Out,
    /// Banned.
    Banned,
}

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
}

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
