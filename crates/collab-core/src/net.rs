//! Joining over the network: the host serves `/songnotes/collab`, a guest asks it to redeem a
//! link and later asks where they stand. The caller is always the peer the transport proved, so
//! nobody can join or ask on someone else's behalf.
use crate::library::{LibError, Standing};
use crate::shared::Shared;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use weirdnet_collab::{InviteError, ProjectId};
use weirdnet_net::{Handler, Keypair, Multiaddr, Node, NodeConfig, PeerId, WEIRDNET};
use weirdnet_service::net::{NetDialer, Server};
use weirdnet_service::{Access, Admitted, Authorize, Caller, Client, ProtocolId, Service, ServiceError, SessionOptions};
use weirdnet_songnotes::{JoinLink, UserId};

/// The protocol id.
pub const PROTOCOL: &str = "/songnotes/collab";
/// The protocol version.
pub const VERSION: u32 = 1;

/// The protocol id as a [`ProtocolId`].
pub fn protocol() -> ProtocolId {
    ProtocolId::new(PROTOCOL, VERSION).expect("a valid protocol id")
}

/// A request to a host.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Req {
    /// Redeem this link (its text).
    Join {
        /// The link.
        link: String,
    },
    /// Where do I stand in this project?
    Status {
        /// The project.
        project: ProjectId,
    },
}

/// The host's answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// The project.
    pub project: ProjectId,
    /// Its title; only told to members and people waiting.
    pub title: Option<String>,
    /// Where the caller stands.
    pub standing: Standing,
}

/// The response.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Resp {
    /// The answer.
    Answer(Answer),
}

fn app(code: &str) -> ServiceError {
    ServiceError::App { code: code.into(), message: code.into() }
}

/// The error code for a refused join.
pub fn code_for(e: &LibError) -> &'static str {
    use weirdnet_collab::Error as C;
    match e {
        LibError::UnknownProject | LibError::NotHost => "unknown-project",
        LibError::Collab(C::Invite(i)) => match i {
            InviteError::Unknown => "unknown-invite",
            InviteError::BadSignature => "bad-invite",
            InviteError::Expired => "expired",
            InviteError::UsedUp => "used-up",
            InviteError::Revoked => "revoked",
            InviteError::Banned => "banned",
            InviteError::NotAddressee => "not-for-you",
            InviteError::CreatorLost => "creator-lost",
            _ => "refused",
        },
        LibError::Link(_) => "bad-link",
        _ => "refused",
    }
}

/// The host side of [`Req`].
pub struct HostService(pub Arc<Shared>);

impl HostService {
    fn answer(&self, project: &ProjectId, who: &UserId) -> Result<Answer, LibError> {
        self.0.read(|lib| {
            let standing = lib.status_of(project, who)?;
            let title = matches!(standing, Standing::Member(_) | Standing::Pending).then(|| lib.entry(project).map(|e| e.title.clone())).flatten();
            Ok(Answer { project: project.clone(), title, standing })
        })
    }

    /// Handle one request from `who`, at `now`.
    pub fn handle(&self, who: &UserId, request: Req, now: i64) -> Result<Answer, ServiceError> {
        match request {
            Req::Join { link } => {
                let link: JoinLink = link.parse().map_err(|_| app("bad-link"))?;
                let r = self.0.write(|lib| lib.handle_join(&link, who, now));
                match r {
                    Ok(_) | Err(LibError::Collab(weirdnet_collab::Error::Invite(InviteError::AlreadyMember | InviteError::AlreadyPending))) => {
                        self.answer(&link.project, who).map_err(|e| app(code_for(&e)))
                    }
                    Err(e) => Err(app(code_for(&e))),
                }
            }
            Req::Status { project } => self.answer(&project, who).map_err(|e| app(code_for(&e))),
        }
    }
}

/// Admits any peer whose id is a user id; the library decides the rest.
pub fn authorizer() -> impl Authorize {
    move |caller: &Caller, _access: &Access| {
        UserId::parse(&caller.peer).map_err(|_| ServiceError::Refused { reason: "unknown-peer".into() })?;
        Ok(Admitted::new(caller.peer.clone()).with_user(caller.peer.clone()))
    }
}

/// Milliseconds since the epoch.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Service for HostService {
    type Request = Req;
    type Response = Resp;

    fn access(&self, request: &Req) -> Access {
        Access::new(match request {
            Req::Join { .. } => "collab.join",
            Req::Status { .. } => "collab.status",
        })
    }

    async fn call(&self, who: Admitted, request: Req) -> Result<Resp, ServiceError> {
        let user = UserId::parse(&who.peer).map_err(|_| app("unknown-peer"))?;
        self.handle(&user, request, now_ms()).map(Resp::Answer)
    }
}

/// Why a join from this side failed.
#[derive(Debug, thiserror::Error)]
pub enum JoinError {
    /// The link does not name a host.
    #[error("the link does not say who hosts the project")]
    NoHost,
    /// It is your own project.
    #[error("that is your own project")]
    OwnProject,
    /// You have no request for that project.
    #[error("no join request for that project")]
    NoRequest,
    /// The host refused, with a code such as `expired` or `revoked`.
    #[error("the host said: {0}")]
    Refused(String),
    /// The host could not be reached or the call failed.
    #[error("{0}")]
    Net(ServiceError),
    /// The library refused.
    #[error("{0}")]
    Lib(#[from] LibError),
}

impl From<ServiceError> for JoinError {
    fn from(e: ServiceError) -> Self {
        match e {
            ServiceError::App { code, .. } => JoinError::Refused(code),
            ServiceError::Refused { reason } => JoinError::Refused(reason),
            other => JoinError::Net(other),
        }
    }
}

struct NoRequests;
impl Handler<String, String> for NoRequests {
    fn request(&self, _: &PeerId, _: String) -> String {
        String::new()
    }
}

/// This app on the network: a node, the host service and a client for asking other hosts.
pub struct Net {
    node: Arc<Node<String, String>>,
    dialer: Arc<NetDialer<String, String>>,
    client: Client,
    // behind a lock only so `Net` is `Sync` and can be shared with tasks; never locked
    _server: std::sync::Mutex<Server>,
}

impl Net {
    /// Start a node with `key` and `cfg` and serve `shared`. Call inside a Tokio runtime.
    pub fn start(key: Keypair, cfg: NodeConfig, shared: Arc<Shared>) -> Result<Net, String> {
        let node = Arc::new(Node::start(&WEIRDNET, key, cfg, Arc::new(NoRequests)).map_err(|e| e.to_string())?);
        let server = Server::builder(&node)
            .service(&protocol(), Arc::new(HostService(shared)), Arc::new(authorizer()), SessionOptions::default())
            .start()
            .map_err(|e| e.to_string())?;
        let dialer = Arc::new(NetDialer::new(node.clone()));
        let client = Client::new(dialer.clone());
        Ok(Net { node, dialer, client, _server: std::sync::Mutex::new(server) })
    }

    /// This node's user id.
    pub fn me(&self) -> UserId {
        UserId::parse(&self.node.peer_id().to_string()).expect("a peer id is a user id")
    }

    /// Addresses others can dial directly (no relay circuits).
    pub fn direct_addrs(&self) -> Vec<String> {
        self.node.reachable_addrs().into_iter().filter(|a| !a.contains("p2p-circuit")).collect()
    }

    /// Remember addresses to try for `peer`.
    pub fn hint(&self, peer: &UserId, addrs: &[String]) {
        let Ok(p) = peer.as_str().parse::<PeerId>() else { return };
        let addrs: Vec<Multiaddr> = addrs.iter().filter_map(|a| a.parse().ok()).collect();
        if !addrs.is_empty() {
            self.dialer.hint(p, addrs);
        }
    }

    async fn ask(&self, host: &UserId, req: Req) -> Result<Answer, JoinError> {
        let session = self.client.session::<Req, Resp>(host.as_str(), &protocol()).await?;
        let Resp::Answer(a) = session.call(&req).await?;
        Ok(a)
    }

    /// Ask the link's host to let you in. A member is remembered at once; someone waiting is
    /// remembered as a request until [`Net::refresh`] sees the host's answer.
    pub async fn join(&self, shared: &Shared, link: &JoinLink, now: i64) -> Result<Standing, JoinError> {
        let host = link.host.clone().ok_or(JoinError::NoHost)?;
        if host == shared.read(|l| l.me()) || shared.read(|l| l.hosted(&link.project).is_some()) {
            return Err(JoinError::OwnProject);
        }
        self.hint(&host, &link.addrs);
        let a = self.ask(&host, Req::Join { link: link.to_string() }).await?;
        shared.write(|lib| -> Result<(), LibError> {
            match &a.standing {
                Standing::Member(role) => lib.joined(&a.project, a.title.as_deref().unwrap_or(a.project.as_str()), &host, role, now),
                Standing::Pending => lib.requested(link, a.title.clone(), now)?,
                Standing::Out | Standing::Banned => {}
            }
            Ok(())
        })?;
        Ok(a.standing)
    }

    /// Ask the host of a waiting request where you stand now. In: the project joins your list.
    /// Turned away or banned: the request is dropped.
    pub async fn refresh(&self, shared: &Shared, project: &ProjectId, now: i64) -> Result<Standing, JoinError> {
        let req = shared.read(|l| l.requests().into_iter().find(|r| &r.project == project).cloned()).ok_or(JoinError::NoRequest)?;
        if let Ok(link) = req.link.parse::<JoinLink>() {
            self.hint(&req.host, &link.addrs);
        }
        let a = self.ask(&req.host, Req::Status { project: project.clone() }).await?;
        shared.write(|lib| match &a.standing {
            Standing::Member(role) => {
                let title = a.title.clone().or(req.title.clone()).unwrap_or_else(|| project.to_string());
                lib.joined(project, &title, &req.host, role, now)
            }
            Standing::Pending => {}
            Standing::Out | Standing::Banned => {
                lib.forget_request(project);
            }
        });
        Ok(a.standing)
    }
}
