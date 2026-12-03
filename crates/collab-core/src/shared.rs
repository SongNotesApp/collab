//! The library shared between the window and the network service, with a revision number that
//! goes up on every change so the window can redraw and the app can save. It also keeps what is
//! not saved: who is in which app (on the host) and the last view of each joined project.
use crate::library::Library;
use std::collections::BTreeMap;
use std::sync::Mutex;
use tokio::sync::watch;
use weirdnet_songnotes::service::PRESENCE_TTL_MS;
use weirdnet_songnotes::{Activity, Here, ProjectId, ProjectView, UserId};

type Presence = BTreeMap<ProjectId, BTreeMap<UserId, Vec<Here>>>;

/// The library behind a lock, plus a change counter and the live state.
pub struct Shared {
    lib: Mutex<Library>,
    rev: watch::Sender<u64>,
    here: Mutex<Presence>,
    views: Mutex<BTreeMap<ProjectId, ProjectView>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    /// Share `lib`.
    pub fn new(lib: Library) -> Self {
        Shared { lib: Mutex::new(lib), rev: watch::channel(0).0, here: Mutex::default(), views: Mutex::default() }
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
        let mut h = lock(&self.here);
        let apps = h.entry(project.clone()).or_default().entry(user.clone()).or_default();
        let changed = !apps.iter().any(|x| x.app == app && x.activity == activity && now - x.at_ms < PRESENCE_TTL_MS);
        apps.retain(|x| x.app != app);
        apps.insert(0, Here { app: app.to_string(), activity, at_ms: now });
        drop(h);
        if changed {
            self.bump();
        }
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
}
