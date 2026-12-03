//! The collab app's side of the local control channel ([`weirdnet_songnotes::local`]): stage
//! apps on this machine (listed in the owner-only registry) ask it for the fresh view of a
//! project and the host's certificate, ask it to open a panel, and push a status line. The
//! user's key never leaves this app: for a project you host the view and the certificate are
//! made here; for a joined project this app asks the host, and reports the stage app's presence
//! there as you.
use crate::net::code_for;
use crate::shared::Shared;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use weirdnet_net::Keypair;
use weirdnet_service::Client;
use weirdnet_service::net::NetDialer;
use weirdnet_songnotes::local::{LocalView, Req, Resp};
use weirdnet_songnotes::service::{PEER_PERMISSIONS, PeerRight, client};
use weirdnet_songnotes::stage::{CERT_TTL_MS, Cert};
use weirdnet_songnotes::{Activity, AnyLink, ProjectId, UserId};

/// Something a stage app asked for that the window acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalEvent {
    /// Open this link (a panel of a project, or a join link) and come to the front.
    Open(String),
    /// A stage app's status line for a project.
    Status {
        /// The app.
        app: String,
        /// The project.
        project: String,
        /// The line.
        line: String,
    },
}

/// Requests from stage apps waiting for the window.
#[derive(Default)]
pub struct Inbox(Mutex<VecDeque<LocalEvent>>);

impl Inbox {
    fn push(&self, e: LocalEvent) {
        let mut q = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= 64 {
            q.pop_front();
        }
        q.push_back(e);
    }

    /// Takes everything waiting.
    pub fn take(&self) -> Vec<LocalEvent> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect()
    }
}

/// A certificate is fetched again once it is this old.
const CERT_REFRESH_MS: i64 = CERT_TTL_MS / 4;

/// Answers the local control channel.
pub struct Answerer {
    pub(crate) shared: Arc<Shared>,
    pub(crate) dialer: Arc<NetDialer<String, String>>,
    pub(crate) client: Client,
    pub(crate) key: Keypair,
    pub(crate) inbox: Arc<Inbox>,
    certs: Mutex<HashMap<ProjectId, Cert>>,
    addrs: Addrs,
}

/// Where this node can be dialled directly.
pub(crate) type Addrs = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

fn good_app(name: &str) -> bool {
    !name.is_empty() && name.len() <= 40 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl Answerer {
    pub(crate) fn new(
        shared: Arc<Shared>,
        dialer: Arc<NetDialer<String, String>>,
        client: Client,
        key: Keypair,
        inbox: Arc<Inbox>,
        addrs: Addrs,
    ) -> Self {
        Answerer { shared, dialer, client, key, inbox, certs: Mutex::new(HashMap::new()), addrs }
    }

    /// One request from the stage app `_peer` (already checked against the registry).
    pub async fn answer(&self, peer: String, r: Req, now: i64) -> Resp {
        match r {
            Req::Open { link } => match link.parse::<AnyLink>() {
                Ok(_) => {
                    self.inbox.push(LocalEvent::Open(link));
                    Resp::Done
                }
                Err(_) => Resp::Refused("bad-link".into()),
            },
            Req::Status { app, project, line } => {
                if !good_app(&app) || line.len() > 200 || project.len() > 200 {
                    return Resp::Refused("bad-status".into());
                }
                self.inbox.push(LocalEvent::Status { app, project, line });
                Resp::Done
            }
            Req::Peers { project, permission } => {
                if !PEER_PERMISSIONS.contains(&permission.as_str()) {
                    return Resp::Refused("not-asked-for".into());
                }
                match self.peers(&ProjectId::new(&project), &permission, now).await {
                    Ok(rows) => Resp::Peers(rows),
                    Err(code) => Resp::Refused(code),
                }
            }
            Req::Talking { project } => Resp::Talking(self.shared.talking(&ProjectId::new(&project))),
            Req::View { project, app, activity } => {
                if !good_app(&app) {
                    return Resp::Refused("bad-app".into());
                }
                match self.view(&ProjectId::new(&project), &app, activity, &peer, now).await {
                    Ok(v) => Resp::View(Box::new(v)),
                    Err(code) => Resp::Refused(code),
                }
            }
        }
    }

    async fn peers(&self, project: &ProjectId, permission: &str, now: i64) -> Result<Vec<PeerRight>, String> {
        let me = self.shared.read(|l| l.me());
        if self.shared.read(|l| l.hosted(project).is_some()) {
            return self.shared.peer_rights(project, &me, permission, now).map_err(|e| code_for(&e).to_string());
        }
        let host: UserId = self.shared.read(|l| l.entry(project).map(|e| e.host.clone())).ok_or("unknown-project")?;
        let addrs = self.shared.read(|l| l.addrs_of(&host));
        crate::net::hint_into(&self.dialer, &host, &addrs);
        let s = client::open(&self.client, &host).await.map_err(|e| crate::net::JoinError::from(e).code())?;
        client::peers(&s, project, permission).await.map_err(|e| crate::net::JoinError::from(e).code())
    }

    async fn view(&self, project: &ProjectId, app: &str, activity: Activity, peer: &str, now: i64) -> Result<LocalView, String> {
        let me = self.shared.read(|l| l.me());
        let peer = Some(peer).filter(|p| crate::net::good_peer(p));
        if self.shared.read(|l| l.hosted(project).is_some()) {
            let view = self.shared.view_for(project, &me, now).map_err(|e| code_for(&e).to_string())?;
            self.shared.note_here_as(project, &me, app, activity, peer, now);
            // the host's own stage app opening a project makes it the session the transport plays
            self.shared.set_session_project(project);
            let cert = Cert::issue(&self.key, &view, &me, now, CERT_TTL_MS).ok();
            return Ok(LocalView { me, view, cert, host_addrs: (self.addrs)() });
        }
        let host: UserId = self.shared.read(|l| l.entry(project).map(|e| e.host.clone())).ok_or("unknown-project")?;
        let addrs = self.shared.read(|l| l.addrs_of(&host));
        crate::net::hint_into(&self.dialer, &host, &addrs);
        let s = client::open(&self.client, &host).await.map_err(|e| crate::net::JoinError::from(e).code())?;
        let view = client::sync(&s, project).await.map_err(|e| crate::net::JoinError::from(e).code())?;
        let _ = client::here_as(&s, project, app, activity, peer).await;
        let held = self.certs.lock().unwrap_or_else(|e| e.into_inner()).get(project).cloned();
        let cert = match held {
            Some(c) if now - c.issued_ms < CERT_REFRESH_MS && c.standing == view.standing && c.rights == view.rights => Some(c),
            _ => match client::cert(&s, project).await {
                Ok(c) if c.verify() && c.user == me && &c.project == project => {
                    self.certs.lock().unwrap_or_else(|e| e.into_inner()).insert(project.clone(), c.clone());
                    Some(c)
                }
                _ => held.filter(|c| c.expires_ms > now),
            },
        };
        Ok(LocalView { me, view, cert, host_addrs: addrs })
    }
}
