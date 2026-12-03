//! The library shared between the window and the network service, with a revision number that
//! goes up on every change so the window can redraw and the app can save. It also keeps what is
//! not saved: who is in which app (on the host) and the last view of each joined project.
use crate::library::Library;
use crate::social::Online;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;
use weirdnet_collab::ChatItem;
use weirdnet_contacts::Contacts;
use weirdnet_songnotes::service::{ChatPage, PRESENCE_TTL_MS};
use weirdnet_songnotes::talk::{TalkRoom, TalkState};
use weirdnet_songnotes::{Activity, Here, ProjectId, ProjectView, Standing, UserId};

type Presence = BTreeMap<ProjectId, BTreeMap<UserId, Vec<Here>>>;

/// The library behind a lock, plus a change counter and the live state.
pub struct Shared {
    lib: Mutex<Library>,
    rev: watch::Sender<u64>,
    here: Mutex<Presence>,
    views: Mutex<BTreeMap<ProjectId, ProjectView>>,
    chats: Mutex<BTreeMap<ProjectId, (u64, Vec<ChatItem>)>>,
    contacts: Arc<Contacts>,
    online: Mutex<Vec<Online>>,
    rooms: Mutex<BTreeMap<ProjectId, TalkRoom>>,
    talk_probe: Mutex<Option<TalkProbe>>,
    session: Mutex<Option<ProjectId>>,
}

/// Answers "is talkback audible in this project now?" (set by the running talkback).
pub type TalkProbe = Arc<dyn Fn(&ProjectId) -> bool + Send + Sync>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    /// Share `lib`.
    pub fn new(lib: Library) -> Self {
        let contacts = Arc::new(Contacts::new(lib.key().clone()));
        Self::with_contacts(lib, contacts)
    }

    /// Share `lib` and a contact book (see [`crate::social::load_contacts`]).
    pub fn with_contacts(lib: Library, contacts: Arc<Contacts>) -> Self {
        Shared {
            lib: Mutex::new(lib),
            rev: watch::channel(0).0,
            here: Mutex::default(),
            views: Mutex::default(),
            chats: Mutex::default(),
            contacts,
            online: Mutex::default(),
            rooms: Mutex::default(),
            talk_probe: Mutex::default(),
            session: Mutex::default(),
        }
    }

    /// The contact book and direct messages.
    pub fn contacts(&self) -> &Arc<Contacts> {
        &self.contacts
    }

    /// Who the presence directory said is online, at the last look.
    pub fn online(&self) -> Vec<Online> {
        lock(&self.online).clone()
    }

    /// Keep the directory's list.
    pub fn set_online(&self, v: Vec<Online>) {
        let mut o = lock(&self.online);
        if *o != v {
            *o = v;
            drop(o);
            self.bump();
        }
    }

    /// Something in the contacts changed: redraw and save.
    pub fn touch(&self) {
        self.bump();
    }

    /// Ban `user` from a project you host. The ban also goes on the contact book, so a banned
    /// identity's messages and invites are refused too.
    pub fn ban(&self, project: &ProjectId, user: &UserId, now: i64) -> Result<(), crate::LibError> {
        self.write(|l| l.ban(project, user, now))?;
        self.contacts.ban(user);
        Ok(())
    }

    /// Read the library.
    pub fn read<T>(&self, f: impl FnOnce(&Library) -> T) -> T {
        f(&lock(&self.lib))
    }

    /// Change the library; the revision goes up afterwards.
    pub fn write<T>(&self, f: impl FnOnce(&mut Library) -> T) -> T {
        let out = f(&mut lock(&self.lib));
        self.bump();
        out
    }

    fn bump(&self) {
        self.rev.send_modify(|r| *r += 1);
    }

    /// The current revision.
    pub fn revision(&self) -> u64 {
        *self.rev.borrow()
    }

    /// Wait for changes.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.rev.subscribe()
    }

    /// `user` says they are in `app` in `project`, at `now` (the host's clock).
    pub fn note_here(&self, project: &ProjectId, user: &UserId, app: &str, activity: Activity, now: i64) {
        self.note_here_as(project, user, app, activity, None, now)
    }

    /// [`Shared::note_here`] for an app whose network peer id is `peer` (vouched for by `user`'s collab app).
    pub fn note_here_as(&self, project: &ProjectId, user: &UserId, app: &str, activity: Activity, peer: Option<&str>, now: i64) {
        let mut h = lock(&self.here);
        let apps = h.entry(project.clone()).or_default().entry(user.clone()).or_default();
        let peer = peer.map(str::to_string);
        let changed = !apps.iter().any(|x| x.app == app && x.activity == activity && x.peer == peer && now - x.at_ms < PRESENCE_TTL_MS);
        apps.retain(|x| x.app != app);
        apps.insert(0, Here { app: app.to_string(), activity, at_ms: now, peer });
        drop(h);
        if changed {
            self.bump();
        }
    }

    /// The member a reported app peer acts for in `project`, while its report is fresh.
    pub fn user_of_peer(&self, project: &ProjectId, peer: &str, now: i64) -> Option<UserId> {
        lock(&self.here)
            .get(project)?
            .iter()
            .find_map(|(u, apps)| apps.iter().any(|x| x.peer.as_deref() == Some(peer) && now - x.at_ms < PRESENCE_TTL_MS).then(|| u.clone()))
    }

    /// Whom `peer` acts for in `project`: a member themself (their collab app), or a member's app that reported its peer.
    pub fn acting_for(&self, project: &ProjectId, peer: &str, now: i64) -> Option<UserId> {
        if let Ok(u) = UserId::parse(peer)
            && matches!(self.read(|l| l.status_of(project, &u)), Ok(Standing::Member(_)))
        {
            return Some(u);
        }
        self.user_of_peer(project, peer, now).filter(|u| matches!(self.read(|l| l.status_of(project, u)), Ok(Standing::Member(_))))
    }

    /// Which members' apps may do `permission` to `owner`'s audio in `project` you host: one row per fresh app report that
    /// named its peer. Nothing is queued or used up.
    pub fn peer_rights(
        &self,
        project: &ProjectId,
        owner: &UserId,
        permission: &str,
        now: i64,
    ) -> Result<Vec<weirdnet_songnotes::service::PeerRight>, crate::LibError> {
        self.read(|l| l.status_of(project, owner))?;
        let reports: Vec<(UserId, Here)> = lock(&self.here)
            .get(project)
            .map(|m| {
                m.iter()
                    .flat_map(|(u, apps)| {
                        apps.iter().filter(|x| x.peer.is_some() && now - x.at_ms < PRESENCE_TTL_MS).map(move |x| (u.clone(), x.clone()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(reports
            .into_iter()
            .filter_map(|(user, h)| {
                let right = self.read(|l| l.decide(project, &user, permission, Some(owner), now)).ok()?;
                Some(weirdnet_songnotes::service::PeerRight { peer: h.peer?, user, app: h.app, right })
            })
            .collect())
    }

    /// The project whose session this node's transport plays: the one this machine's stage app last opened here.
    pub fn session_project(&self) -> Option<ProjectId> {
        lock(&self.session).clone()
    }

    /// Make `project` the session the transport plays.
    pub fn set_session_project(&self, project: &ProjectId) {
        *lock(&self.session) = Some(project.clone());
    }

    /// Whether `peer` may start, stop or retime this node's session transport: you, or whoever the session's project lets
    /// do `transport.control` (a member, or a member's app).
    pub fn may_control_transport(&self, peer: &str, now: i64) -> bool {
        let me = self.read(|l| l.me());
        if me.as_str() == peer {
            return true;
        }
        let Some(project) = self.session_project() else { return false };
        let Some(user) = self.acting_for(&project, peer, now) else { return false };
        user == me || self.read(|l| l.decide(&project, &user, weirdnet_songnotes::perm::TRANSPORT_CONTROL, None, now)).is_ok_and(|e| e.allowed())
    }

    /// Whether `peer` may follow this node's transport: you, a member of a project you host, or a member's app.
    pub fn may_follow_transport(&self, peer: &str, now: i64) -> bool {
        let me = self.read(|l| l.me());
        if me.as_str() == peer {
            return true;
        }
        let hosted = self.read(|l| l.hosted_ids());
        hosted.iter().any(|p| self.acting_for(p, peer, now).is_some())
    }

    /// The apps `user` is in now, newest report first.
    pub fn apps_of(&self, project: &ProjectId, user: &UserId, now: i64) -> Vec<Here> {
        lock(&self.here)
            .get(project)
            .and_then(|m| m.get(user))
            .map(|v| v.iter().filter(|x| now - x.at_ms < PRESENCE_TTL_MS).cloned().collect())
            .unwrap_or_default()
    }

    /// The view of `project` as `who` may see it, with live presence. On the host only.
    pub fn view_for(&self, project: &ProjectId, who: &UserId, now: i64) -> Result<ProjectView, crate::LibError> {
        self.read(|l| l.view_for(project, who, |u| self.apps_of(project, u, now), now))
    }

    /// Keep the last view of a joined project.
    pub fn set_view(&self, view: ProjectView) {
        let changed = lock(&self.views).get(&view.project).is_none_or(|old| {
            let mut a = old.clone();
            a.at_ms = view.at_ms;
            a.people.iter_mut().for_each(|p| p.apps.iter_mut().for_each(|h| h.at_ms = 0));
            let mut b = view.clone();
            b.people.iter_mut().for_each(|p| p.apps.iter_mut().for_each(|h| h.at_ms = 0));
            a != b
        });
        lock(&self.views).insert(view.project.clone(), view);
        if changed {
            self.bump();
        }
    }

    /// The last view of a joined project.
    pub fn view(&self, project: &ProjectId) -> Option<ProjectView> {
        lock(&self.views).get(project).cloned()
    }

    /// Forget the view of a project you left.
    pub fn drop_view(&self, project: &ProjectId) {
        if lock(&self.views).remove(project).is_some() {
            self.bump();
        }
    }

    /// The chat of a joined project as last pulled, and the sequence number to ask from. A
    /// hosted project's chat is in the library.
    pub fn chat(&self, project: &ProjectId) -> (u64, Vec<ChatItem>) {
        lock(&self.chats).get(project).cloned().unwrap_or_default()
    }

    /// Merge a page of chat changes for a joined project. Returns the new or changed items.
    pub fn merge_chat(&self, project: &ProjectId, page: ChatPage) -> Vec<ChatItem> {
        let mut c = lock(&self.chats);
        let e = c.entry(project.clone()).or_default();
        let changed = page.items.clone();
        weirdnet_collab::chat::merge(&mut e.1, page.items);
        e.0 = e.0.max(page.seq);
        drop(c);
        if !changed.is_empty() {
            self.bump();
        }
        changed
    }

    /// Forget the chat of a project you left.
    pub fn drop_chat(&self, project: &ProjectId) {
        lock(&self.chats).remove(project);
    }

    /// The talkback room of a project you host as everyone sees it at `now`. People who are no
    /// longer members (kicked, banned, left) lose their voice and stay muted.
    pub fn talk_state(&self, project: &ProjectId, now: i64) -> Result<TalkState, crate::LibError> {
        let (host, gone) = self.read(|l| {
            l.hosted(project).ok_or(crate::LibError::NotHost)?;
            let host = l.me();
            let mut rooms = lock(&self.rooms);
            let room = rooms.entry(project.clone()).or_default();
            let st = room.state(project, &host, now);
            let gone: Vec<UserId> =
                st.speakers.iter().map(|s| s.user.clone()).filter(|u| !matches!(l.status_of(project, u), Ok(Standing::Member(_)))).collect();
            Ok::<_, crate::LibError>((host, gone))
        })?;
        let mut rooms = lock(&self.rooms);
        let room = rooms.entry(project.clone()).or_default();
        for u in &gone {
            room.kick(u);
        }
        Ok(room.state(project, &host, now))
    }

    /// Change the talkback room of a project you host.
    pub fn talk_room<T>(&self, project: &ProjectId, f: impl FnOnce(&mut TalkRoom) -> T) -> T {
        let r = f(lock(&self.rooms).entry(project.clone()).or_default());
        self.bump();
        r
    }

    /// Set (or clear) what answers "is someone talking?".
    pub fn set_talk_probe(&self, probe: Option<TalkProbe>) {
        *lock(&self.talk_probe) = probe;
    }

    /// Whether talkback is audible on this machine in `project` now.
    pub fn talking(&self, project: &ProjectId) -> bool {
        lock(&self.talk_probe).as_ref().is_some_and(|p| p(project))
    }
}
