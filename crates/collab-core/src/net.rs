//! The host side of the `/songnotes/collab` protocol (defined in [`weirdnet_songnotes::service`])
//! and this app as a client of other hosts. A guest asks a host to redeem a link, asks where it
//! stands, reads the project view (people, presence, audit) and says which app it is in. The
//! caller is always the peer the transport proved, so nobody acts on someone else's behalf.
use crate::library::{LibError, Standing};
use crate::local::{Answerer, Inbox, LocalEvent};
use crate::shared::Shared;
use std::sync::Arc;
use weirdnet_collab::{ChatItem, ConsentGrant, Duration, Explained, InviteError, ProjectId, RecordId};
use weirdnet_net::{Handler, Keypair, Multiaddr, Node, NodeConfig, PeerId, WEIRDNET};
use weirdnet_service::net::{NetDialer, Server};
use weirdnet_service::{Access, Admitted, Authorize, Caller, Client, Service, ServiceError, SessionOptions};
use weirdnet_songnotes::local::{self, ControlService, Registry};
pub use weirdnet_songnotes::service::{Answer, PROTOCOL, Req, Resp, VERSION, protocol};
use weirdnet_songnotes::service::{PEER_PERMISSIONS, client, mentions_in};
use weirdnet_songnotes::transport::TransportHost;
use weirdnet_songnotes::transport::service::TransportService;
use weirdnet_songnotes::{Activity, ConsentRequest, JoinLink, ProjectView, UserId};
use weirdnet_songnotes::{perm, talk};

/// Whether `p` looks like a network peer id (base58, as a report of one may carry).
pub(crate) fn good_peer(p: &str) -> bool {
    !p.is_empty() && p.len() <= 100 && p.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn app(code: &str) -> ServiceError {
    ServiceError::App { code: code.into(), message: code.into() }
}

/// The error code for a refused request.
pub fn code_for(e: &LibError) -> &'static str {
    use weirdnet_collab::Error as C;
    match e {
        LibError::UnknownProject | LibError::NotHost => "unknown-project",
        LibError::Collab(C::NotMember) => "not-member",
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
        LibError::TooMany => "too-many",
        LibError::Chat(c) => match c {
            weirdnet_collab::ChatError::NotAllowed => "not-allowed",
            weirdnet_collab::ChatError::BadSignature => "bad-signature",
            weirdnet_collab::ChatError::NotYours => "not-yours",
            weirdnet_collab::ChatError::NoSuchMessage => "unknown-message",
            weirdnet_collab::ChatError::UnknownMention => "unknown-mention",
            weirdnet_collab::ChatError::Duplicate => "duplicate",
            _ => "bad-message",
        },
        LibError::Collab(C::NotOwner) => "not-owner",
        LibError::Collab(C::BadSignature) => "bad-signature",
        LibError::Collab(C::Duplicate) => "duplicate",
        LibError::Collab(C::NoSuchRecord) => "unknown-grant",
        LibError::Collab(C::NotGated) => "not-gated",
        _ => "refused",
    }
}

/// The host side of [`Req`]: the shared library and the host key (which signs stage certificates).
pub struct HostService(pub Arc<Shared>, pub Keypair);

impl HostService {
    /// Whether `who` is a member and `permission` is allowed for them (a local gate, such as the
    /// mic switch, is theirs to apply).
    fn allowed(&self, project: &ProjectId, who: &UserId, permission: &str, now: i64) -> bool {
        self.0.read(|l| {
            matches!(l.status_of(project, who), Ok(Standing::Member(_)))
                && l.explain(project, who, permission, now).is_ok_and(|e| e.decision == weirdnet_collab::Decision::Allowed)
        })
    }

    fn answer(&self, project: &ProjectId, who: &UserId) -> Result<Answer, LibError> {
        self.0.read(|lib| {
            let standing = lib.status_of(project, who)?;
            let title = matches!(standing, Standing::Member(_) | Standing::Pending).then(|| lib.entry(project).map(|e| e.title.clone())).flatten();
            Ok(Answer { project: project.clone(), title, standing })
        })
    }

    /// Handle one request from `who`, at `now`.
    pub fn handle(&self, who: &UserId, request: Req, now: i64) -> Result<Resp, ServiceError> {
        let fail = |e: LibError| app(code_for(&e));
        match request {
            Req::Join { link } => {
                let link: JoinLink = link.parse().map_err(|_| app("bad-link"))?;
                match self.0.write(|lib| lib.handle_join(&link, who, now)) {
                    Ok(_) | Err(LibError::Collab(weirdnet_collab::Error::Invite(InviteError::AlreadyMember | InviteError::AlreadyPending))) => {
                        self.answer(&link.project, who).map(Resp::Answer).map_err(fail)
                    }
                    Err(e) => Err(fail(e)),
                }
            }
            Req::Status { project } => self.answer(&project, who).map(Resp::Answer).map_err(fail),
            Req::Sync { project } => self.0.view_for(&project, who, now).map(|v| Resp::View(Box::new(v))).map_err(fail),
            Req::Here { project, app: name, activity, peer } => {
                match self.0.read(|l| l.status_of(&project, who)) {
                    Ok(Standing::Member(_)) => {}
                    Ok(_) => return Err(app("not-member")),
                    Err(e) => return Err(fail(e)),
                }
                if name.is_empty() || name.len() > 40 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
                    return Err(app("bad-app"));
                }
                if peer.as_deref().is_some_and(|p| !good_peer(p)) {
                    return Err(app("bad-peer"));
                }
                self.0.note_here_as(&project, who, &name, activity, peer.as_deref(), now);
                Ok(Resp::Noted)
            }
            Req::Peers { project, permission } => {
                match self.0.read(|l| l.status_of(&project, who)) {
                    Ok(Standing::Member(_)) => {}
                    Ok(_) => return Err(app("not-member")),
                    Err(e) => return Err(fail(e)),
                }
                if !PEER_PERMISSIONS.contains(&permission.as_str()) {
                    return Err(app("not-asked-for"));
                }
                self.0.peer_rights(&project, who, &permission, now).map(Resp::Peers).map_err(fail)
            }
            Req::Can { project, permission, owner, stream, act } => self
                .0
                .write(|l| l.can(&project, who, &permission, owner.as_ref(), stream.as_deref(), act, now))
                .map(|e| Resp::Decision(Box::new(e)))
                .map_err(fail),
            Req::Grant { grant, entry } => self.0.write(|l| l.accept_grant(who, grant, entry)).map(|_| Resp::Noted).map_err(fail),
            Req::Revoke { revocation, entry } => {
                // the grant names its project; find which hosted project holds it
                let project = self.0.read(|l| l.project_of_grant(&revocation.grant)).ok_or(app("unknown-grant"))?;
                self.0.write(|l| l.accept_revocation(&project, who, revocation, entry)).map(|_| Resp::Noted).map_err(fail)
            }
            Req::Decline { request } => {
                self.0.read(|l| l.status_of(&request.project, who)).map_err(fail)?;
                self.0.write(|l| l.decline(who, &request)).map(|_| Resp::Noted).map_err(fail)
            }
            Req::Say { message } => self.0.write(|l| l.say(who, message, now)).map(Resp::Seq).map_err(fail),
            Req::React { project, message, reaction, on } => {
                self.0.write(|l| l.react(&project, who, &message, &reaction, on, now)).map(Resp::Seq).map_err(fail)
            }
            Req::Unsay { project, message } => self.0.write(|l| l.unsay(&project, who, &message, now)).map(Resp::Seq).map_err(fail),
            Req::Chat { project, since } => self.0.read(|l| l.chat_since(&project, who, since, now)).map(Resp::Chat).map_err(fail),
            Req::Cert { project } => {
                let view = self.0.view_for(&project, who, now).map_err(fail)?;
                let cert = weirdnet_songnotes::stage::Cert::issue(&self.1, &view, who, now, weirdnet_songnotes::stage::CERT_TTL_MS)
                    .map_err(|_| app("refused"))?;
                Ok(Resp::Cert(Box::new(cert)))
            }
            Req::Talk { project } => {
                if !(self.allowed(&project, who, perm::MIC_LISTEN, now) || self.allowed(&project, who, perm::MIC_TALK, now)) {
                    return Err(app("not-allowed"));
                }
                self.0.talk_state(&project, now).map(|s| Resp::Talk(Box::new(s))).map_err(fail)
            }
            Req::Mic { project, peer, addrs, stream, live } => {
                if !self.allowed(&project, who, perm::MIC_TALK, now) {
                    return Err(app("not-allowed"));
                }
                if stream != talk::stream_id(&project, who) || peer.len() > 100 || addrs.len() > 16 || addrs.iter().any(|a| a.len() > 200) {
                    return Err(app("bad-stream"));
                }
                self.0.talk_room(&project, |r| r.announce(who, &peer, &addrs, &stream, live, now));
                self.0.talk_state(&project, now).map(|s| Resp::Talk(Box::new(s))).map_err(fail)
            }
            Req::MuteMic { project, user, muted } => {
                if !self.allowed(&project, who, perm::MIC_MANAGE, now) {
                    return Err(app("not-allowed"));
                }
                self.0.talk_room(&project, |r| match &user {
                    Some(u) => r.mute(u, muted),
                    None => r.mute_all(muted),
                });
                self.0.talk_state(&project, now).map(|s| Resp::Talk(Box::new(s))).map_err(fail)
            }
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

/// The session tempo before anyone sets one.
pub const DEFAULT_BPM: f64 = 120.0;

/// Admits to `/songnotes/transport` only you, members of a project you host, and their apps that reported their peer.
pub fn transport_authorizer(shared: Arc<Shared>) -> impl Authorize {
    move |caller: &Caller, _access: &Access| {
        if !shared.may_follow_transport(&caller.peer, now_ms()) {
            return Err(ServiceError::Refused { reason: "not-member".into() });
        }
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
            Req::Sync { .. } => "collab.sync",
            Req::Here { .. } => "collab.here",
            Req::Peers { .. } => "collab.peers",
            Req::Can { .. } => "collab.can",
            Req::Grant { .. } => "collab.grant",
            Req::Revoke { .. } => "collab.revoke",
            Req::Decline { .. } => "collab.decline",
            Req::Say { .. } => "collab.say",
            Req::React { .. } => "collab.react",
            Req::Unsay { .. } => "collab.unsay",
            Req::Chat { .. } => "collab.chat",
            Req::Cert { .. } => "collab.cert",
            Req::Talk { .. } => "collab.talk",
            Req::Mic { .. } => "collab.mic",
            Req::MuteMic { .. } => "collab.mute-mic",
        })
    }

    async fn call(&self, who: Admitted, request: Req) -> Result<Resp, ServiceError> {
        let user = UserId::parse(&who.peer).map_err(|_| app("unknown-peer"))?;
        self.handle(&user, request, now_ms())
    }
}

/// Why a call to a host failed.
#[derive(Debug, thiserror::Error)]
pub enum JoinError {
    /// The link does not name a host.
    #[error("the link does not say who hosts the project")]
    NoHost,
    /// It is your own project.
    #[error("that is your own project")]
    OwnProject,
    /// You have no request for, or membership in, that project.
    #[error("no join request or membership for that project")]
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

impl JoinError {
    /// A short code for this error, as sent on the local control channel.
    pub fn code(&self) -> String {
        match self {
            JoinError::Refused(c) => c.clone(),
            JoinError::Lib(e) => code_for(e).into(),
            JoinError::Net(_) => "host-unreachable".into(),
            JoinError::NoHost | JoinError::NoRequest => "unknown-project".into(),
            JoinError::OwnProject => "own-project".into(),
        }
    }
}

/// Remember addresses to try for `peer` on `dialer`.
pub(crate) fn hint_into(dialer: &NetDialer<String, String>, peer: &UserId, addrs: &[String]) {
    let Ok(p) = peer.as_str().parse::<PeerId>() else { return };
    let addrs: Vec<Multiaddr> = addrs.iter().filter_map(|a| a.parse().ok()).collect();
    if !addrs.is_empty() {
        dialer.hint(p, addrs);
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
    pub(crate) node: Arc<Node<String, String>>,
    pub(crate) dialer: Arc<NetDialer<String, String>>,
    pub(crate) client: Client,
    pub(crate) key: Keypair,
    inbox: Arc<Inbox>,
    transport: Arc<std::sync::Mutex<TransportHost>>,
    // behind a lock only so `Net` is `Sync` and can be shared with tasks; never locked
    _server: std::sync::Mutex<Server>,
}

impl Net {
    /// Start a node with `key` and `cfg` and serve `shared`. Call inside a Tokio runtime.
    pub fn start(key: Keypair, cfg: NodeConfig, shared: Arc<Shared>) -> Result<Net, String> {
        Net::start_with(key, cfg, shared, None)
    }

    /// [`Net::start`], also serving the local control channel to the stage apps in `registry`
    /// (their requests wait in [`Net::local_events`]).
    pub fn start_with(key: Keypair, cfg: NodeConfig, shared: Arc<Shared>, registry: Option<Registry>) -> Result<Net, String> {
        let node = Arc::new(Node::start(&WEIRDNET, key.clone(), cfg, Arc::new(NoRequests)).map_err(|e| e.to_string())?);
        let dialer = Arc::new(NetDialer::new(node.clone()));
        let client = Client::new(dialer.clone());
        let inbox = Arc::new(Inbox::default());
        let transport = Arc::new(std::sync::Mutex::new(TransportHost::new(DEFAULT_BPM, 4)));
        let control = {
            let shared = shared.clone();
            Arc::new(move |peer: &str| shared.may_control_transport(peer, now_ms()))
        };
        let svc = TransportService { host: transport.clone(), clock: Arc::new(weirdnet_songnotes::transport::monotonic_ns), may_control: control };
        let mut builder = Server::builder(&node)
            .service(
                &weirdnet_songnotes::transport::protocol(),
                Arc::new(svc),
                Arc::new(transport_authorizer(shared.clone())),
                SessionOptions::default(),
            )
            .service(&protocol(), Arc::new(HostService(shared.clone(), key.clone())), Arc::new(authorizer()), SessionOptions::default())
            .service(
                &weirdnet_contacts::service::protocol(),
                Arc::new(weirdnet_contacts::service::ContactsService(shared.contacts().clone())),
                Arc::new(weirdnet_contacts::service::authorizer(shared.contacts().clone())),
                SessionOptions::default(),
            );
        if let Some(registry) = registry {
            let n = node.clone();
            let addrs: crate::local::Addrs = Arc::new(move || n.reachable_addrs().into_iter().filter(|a| !a.contains("p2p-circuit")).collect());
            let answerer = Arc::new(Answerer::new(shared.clone(), dialer.clone(), client.clone(), key.clone(), inbox.clone(), addrs));
            let svc = ControlService::new(registry, move |peer: String, r: local::Req| {
                let a = answerer.clone();
                async move { a.answer(peer, r, now_ms()).await }
            });
            builder = builder.service(&local::protocol(), svc, Arc::new(local::authorizer()), SessionOptions::default());
        }
        let server = builder.start().map_err(|e| e.to_string())?;
        Ok(Net { node, dialer, client, key, inbox, transport, _server: std::sync::Mutex::new(server) })
    }

    /// The session transport this node hosts on `/songnotes/transport` (its clock is
    /// [`weirdnet_songnotes::transport::monotonic_ns`]). Members' apps follow it; whoever the session's project lets do
    /// `transport.control` starts, stops and retimes it ([`Shared::may_control_transport`]).
    pub fn transport(&self) -> &Arc<std::sync::Mutex<TransportHost>> {
        &self.transport
    }

    /// What stage apps asked for since the last call.
    pub fn local_events(&self) -> Vec<LocalEvent> {
        self.inbox.take()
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
        hint_into(&self.dialer, peer, addrs);
    }

    pub(crate) async fn session(&self, shared: &Shared, host: &UserId) -> Result<weirdnet_service::Session<Req, Resp>, JoinError> {
        let addrs = shared.read(|l| l.addrs_of(host));
        self.hint(host, &addrs);
        Ok(client::open(&self.client, host).await?)
    }

    /// Ask the link's host to let you in. A member is remembered at once; someone waiting is
    /// remembered as a request until [`Net::refresh`] sees the host's answer.
    pub async fn join(&self, shared: &Shared, link: &JoinLink, now: i64) -> Result<Standing, JoinError> {
        let host = link.host.clone().ok_or(JoinError::NoHost)?;
        if host == shared.read(|l| l.me()) || shared.read(|l| l.hosted(&link.project).is_some()) {
            return Err(JoinError::OwnProject);
        }
        if !link.addrs.is_empty() {
            shared.write(|l| l.remember_addrs(&host, &link.addrs));
        }
        let s = self.session(shared, &host).await?;
        let a = client::join(&s, &link.to_string()).await?;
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
        let s = self.session(shared, &req.host).await?;
        let a = client::status(&s, project).await?;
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

    /// Read a joined project from its host: your role and its title follow the host, the view is
    /// kept for the window, and if you are out the project leaves your list. Call every
    /// [`weirdnet_songnotes::service::RE_AUTH_MS`].
    pub async fn sync(&self, shared: &Shared, project: &ProjectId) -> Result<Standing, JoinError> {
        let host = shared.read(|l| l.entry(project).map(|e| e.host.clone())).ok_or(JoinError::NoRequest)?;
        let s = self.session(shared, &host).await?;
        match client::sync(&s, project).await {
            Ok(view) => {
                let standing = view.standing.clone();
                if shared.write(|l| l.apply_view(&view)) {
                    shared.set_view(view);
                } else {
                    shared.drop_view(project);
                }
                Ok(standing)
            }
            Err(ServiceError::App { code, .. }) if code == "not-member" || code == "unknown-project" => {
                let banned = client::status(&s, project).await.map(|a| a.standing == Standing::Banned).unwrap_or(false);
                shared.write(|l| l.left(project));
                shared.drop_view(project);
                shared.drop_chat(project);
                Ok(if banned { Standing::Banned } else { Standing::Out })
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Tell a joined project's host that you are in `app`.
    pub async fn here(&self, shared: &Shared, project: &ProjectId, app: &str, activity: Activity) -> Result<(), JoinError> {
        let host = shared.read(|l| l.entry(project).map(|e| e.host.clone())).ok_or(JoinError::NoRequest)?;
        let s = self.session(shared, &host).await?;
        Ok(client::here(&s, project, app, activity).await?)
    }

    pub(crate) fn host_of(shared: &Shared, project: &ProjectId) -> Result<UserId, JoinError> {
        shared.read(|l| l.entry(project).map(|e| e.host.clone())).ok_or(JoinError::NoRequest)
    }

    /// Ask a joined project's host whether you may do something (as a stage app does). In a
    /// project you host, the answer is made here.
    #[allow(clippy::too_many_arguments)]
    pub async fn can(
        &self,
        shared: &Shared,
        project: &ProjectId,
        permission: &str,
        owner: Option<&UserId>,
        stream: Option<&str>,
        act: bool,
        now: i64,
    ) -> Result<Explained, JoinError> {
        if shared.read(|l| l.hosted(project).is_some()) {
            let me = shared.read(|l| l.me());
            return Ok(shared.write(|l| l.can(project, &me, permission, owner, stream, act, now))?);
        }
        let s = self.session(shared, &Self::host_of(shared, project)?).await?;
        Ok(client::can(&s, project, permission, owner, stream, act).await?)
    }

    /// Say yes to a question about your audio: signed here and, for a joined project, handed to
    /// the host. Returns the grant.
    pub async fn grant(&self, shared: &Shared, q: &ConsentRequest, how: Duration, all_streams: bool, now: i64) -> Result<ConsentGrant, JoinError> {
        let (g, entry) = shared.write(|l| l.sign_grant(q, how, all_streams, now))?;
        if shared.read(|l| l.hosted(&q.project).is_none()) {
            let s = self.session(shared, &Self::host_of(shared, &q.project)?).await?;
            client::grant(&s, g.clone(), entry).await?;
        }
        Ok(g)
    }

    /// Take back a grant you gave.
    pub async fn revoke(&self, shared: &Shared, g: &ConsentGrant, now: i64) -> Result<(), JoinError> {
        let (r, entry) = shared.write(|l| l.sign_revocation(g, now))?;
        if shared.read(|l| l.hosted(&g.project).is_none()) {
            let s = self.session(shared, &Self::host_of(shared, &g.project)?).await?;
            client::revoke(&s, r, entry).await?;
        }
        Ok(())
    }

    /// Say no to a question about your audio.
    pub async fn decline(&self, shared: &Shared, q: &ConsentRequest) -> Result<(), JoinError> {
        if shared.read(|l| l.hosted(&q.project).is_some()) {
            let me = shared.read(|l| l.me());
            shared.write(|l| l.decline(&me, q))?;
            return Ok(());
        }
        let s = self.session(shared, &Self::host_of(shared, &q.project)?).await?;
        Ok(client::decline(&s, q.clone()).await?)
    }

    /// Post `text` to a project's chat; `@word` mentions resolve against its people.
    pub async fn say(&self, shared: &Shared, project: &ProjectId, text: &str, now: i64) -> Result<(), JoinError> {
        if shared.read(|l| l.hosted(project).is_some()) {
            shared.write(|l| l.say_own(project, text, now))?;
            return Ok(());
        }
        let people: Vec<UserId> = shared.view(project).map(|v| v.people.iter().map(|p| p.user.clone()).collect()).unwrap_or_default();
        let s = self.session(shared, &Self::host_of(shared, project)?).await?;
        client::say(&s, &self.key, project, text, mentions_in(text, &people), now).await?;
        Ok(())
    }

    /// Add or take back a reaction.
    pub async fn react(&self, shared: &Shared, project: &ProjectId, msg: &RecordId, reaction: &str, on: bool, now: i64) -> Result<(), JoinError> {
        if shared.read(|l| l.hosted(project).is_some()) {
            let me = self.me();
            shared.write(|l| l.react(project, &me, msg, reaction, on, now))?;
            return Ok(());
        }
        let s = self.session(shared, &Self::host_of(shared, project)?).await?;
        client::react(&s, project, msg, reaction, on).await?;
        Ok(())
    }

    /// Delete a message.
    pub async fn unsay(&self, shared: &Shared, project: &ProjectId, msg: &RecordId, now: i64) -> Result<(), JoinError> {
        if shared.read(|l| l.hosted(project).is_some()) {
            let me = self.me();
            shared.write(|l| l.unsay(project, &me, msg, now))?;
            return Ok(());
        }
        let s = self.session(shared, &Self::host_of(shared, project)?).await?;
        client::unsay(&s, project, msg).await?;
        Ok(())
    }

    /// Pull a joined project's chat changes from its host. Returns the new or changed messages.
    pub async fn pull_chat(&self, shared: &Shared, project: &ProjectId) -> Result<Vec<ChatItem>, JoinError> {
        let since = shared.chat(project).0;
        let s = self.session(shared, &Self::host_of(shared, project)?).await?;
        let page = client::chat(&s, project, since).await?;
        Ok(shared.merge_chat(project, page))
    }

    /// A project's chat, every message: from the library if you host it, else as last pulled.
    pub fn chat(shared: &Shared, project: &ProjectId) -> Vec<ChatItem> {
        if shared.read(|l| l.hosted(project).is_some()) { shared.read(|l| l.chat_items(project)) } else { shared.chat(project).1 }
    }

    /// The last view of a joined project (for the window).
    pub fn view(shared: &Shared, project: &ProjectId) -> Option<ProjectView> {
        shared.view(project)
    }
}
