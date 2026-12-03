//! CA: the collab app hosts the session transport and says who may listen. A stage app on the host's machine and one on a
//! guest's machine report their network peers through their collab apps; the host's app asks who may `route.connect` to its
//! audio and gets the guest's app with the guest's decision (needs consent, then allowed once the host says yes); the
//! guest's app follows the transport and may start it only once the guest's role has `transport.control`; a stranger is
//! not let in.
use collab_core::net::now_ms;
use collab_core::{Library, Net, Shared, Standing};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use weirdnet_collab::Approval;
use weirdnet_collab::{Duration as Dur, Permission};
use weirdnet_net::{DiscoveryMode, Handler, Keypair, Node, NodeConfig, PeerId, WEIRDNET};
use weirdnet_service::net::NetDialer;
use weirdnet_service::{Client, ServiceError};
use weirdnet_songnotes::local::{self, Entry, Registry};
use weirdnet_songnotes::stage::PeerGate;
use weirdnet_songnotes::transport::service::{control, sync};
use weirdnet_songnotes::transport::{Control, TransportFollower, monotonic_ns};
use weirdnet_songnotes::{Activity, ConsentRequest, EDITOR, ENGINEER, RoleId, perm};

fn cfg() -> NodeConfig {
    NodeConfig { listen: vec!["/ip4/127.0.0.1/tcp/0".parse().unwrap()], discovery: DiscoveryMode::Disabled, ..Default::default() }
}

fn loopback(f: impl Fn() -> Vec<String>) -> Vec<String> {
    for _ in 0..100 {
        let a: Vec<String> = f().into_iter().filter(|a| a.contains("/127.0.0.1/")).collect();
        if !a.is_empty() {
            return a;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no loopback address")
}

struct Side {
    shared: Arc<Shared>,
    net: Net,
}

fn side(registry: Option<Registry>) -> Side {
    let key = Keypair::generate_ed25519();
    let shared = Arc::new(Shared::new(Library::new(key.clone())));
    let net = Net::start_with(key, cfg(), shared.clone(), registry).unwrap();
    Side { shared, net }
}

struct H;
impl Handler<String, String> for H {
    fn request(&self, _: &PeerId, q: String) -> String {
        q
    }
}

/// A stage app: its own key, a node and a client.
struct StageApp {
    node: Arc<Node<String, String>>,
    dialer: Arc<NetDialer<String, String>>,
    client: Client,
}

fn stage_app() -> StageApp {
    let node = Arc::new(Node::start(&WEIRDNET, Keypair::generate_ed25519(), cfg(), Arc::new(H)).unwrap());
    let dialer = Arc::new(NetDialer::new(node.clone()));
    StageApp { client: Client::new(dialer.clone()), dialer, node }
}

fn entry_of(app: &str, peer: String, addrs: Vec<String>) -> Entry {
    Entry { instance: format!("{app}-{}", &peer[peer.len() - 6..]), app: app.into(), pid: std::process::id(), peer, addrs, since_ms: now_ms() as u64 }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_collab_app_hosts_the_transport_and_says_who_may_listen() {
    let dir = std::env::temp_dir().join(format!("collab-session-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let reg = Registry::open(&dir).unwrap();
    let host = side(Some(Registry::open(&dir).unwrap()));
    let guest = side(Some(Registry::open(&dir).unwrap()));
    let pid = host.shared.write(|lib| lib.create("Summer Beat", now_ms())).unwrap();
    let addrs = loopback(|| host.net.direct_addrs());
    let link = host.shared.write(|lib| lib.share_link(&pid, ENGINEER, 60_000, None, Approval::Auto, now_ms())).unwrap().with_addrs(addrs);
    assert_eq!(guest.net.join(&guest.shared, &link, now_ms()).await.unwrap(), Standing::Member(RoleId::new(ENGINEER)));

    let he = entry_of(local::COLLAB_APP, host.net.me().to_string(), loopback(|| host.net.direct_addrs()));
    let ge = entry_of(local::COLLAB_APP, guest.net.me().to_string(), loopback(|| guest.net.direct_addrs()));
    let (dm, ctl, stranger) = (stage_app(), stage_app(), stage_app());
    let de = entry_of("drummachine", dm.node.peer_id().to_string(), loopback(|| dm.node.reachable_addrs()));
    let ce = entry_of("controller", ctl.node.peer_id().to_string(), loopback(|| ctl.node.reachable_addrs()));
    let _g = [reg.register(&he).unwrap(), reg.register(&ge).unwrap(), reg.register(&de).unwrap(), reg.register(&ce).unwrap()];
    for s in [&dm, &ctl, &stranger] {
        for e in [&he, &ge] {
            s.dialer.hint(e.peer.parse().unwrap(), e.addrs.iter().map(|a| a.parse().unwrap()).collect());
        }
    }

    // the host's drum machine opens the project: it becomes the session, and the view says where the host is
    let v = local::view_from(&dm.client, &he, pid.as_str(), "drummachine", Activity::Active).await.unwrap();
    assert!(!v.host_addrs.is_empty());
    assert_eq!(host.shared.session_project(), Some(pid.clone()));
    // the guest's controller opens it through the guest's collab app, which vouches for its peer
    let v = local::view_from(&ctl.client, &ge, pid.as_str(), "controller", Activity::Active).await.unwrap();
    assert!(v.host_addrs.iter().any(|a| a.contains("/127.0.0.1/")), "the host's address: {:?}", v.host_addrs);
    let ctl_peer = ctl.node.peer_id().to_string();
    assert_eq!(host.shared.user_of_peer(&pid, &ctl_peer, now_ms()), Some(guest.net.me()));
    let seen = host.shared.view_for(&pid, &guest.net.me(), now_ms()).unwrap();
    let apps = &seen.person(&guest.net.me()).unwrap().apps;
    assert!(apps.iter().any(|h| h.app == "controller" && h.peer.as_deref() == Some(ctl_peer.as_str())), "{apps:?}");

    // who may listen to the host's drum machine: the guest's controller, once the host says yes
    let mut gate = PeerGate::new(perm::ROUTE_CONNECT);
    gate.apply(&local::peers_from(&dm.client, &he, pid.as_str(), perm::ROUTE_CONNECT).await.unwrap(), now_ms());
    let no = gate.check(&ctl_peer, now_ms()).unwrap_err();
    assert!(no.contains("has not said yes"), "{no}");
    assert!(gate.check(&dm.node.peer_id().to_string(), now_ms()).is_ok(), "your own app may hear your own audio");
    assert!(gate.check(&stranger.node.peer_id().to_string(), now_ms()).is_err());
    assert!(host.shared.read(|l| l.questions_for(&pid, &host.net.me())).is_empty(), "asking who may listen queues nothing");
    let q = ConsentRequest {
        project: pid.clone(),
        requester: guest.net.me(),
        owner: host.net.me(),
        permission: Permission::new(perm::ROUTE_CONNECT),
        stream: None,
    };
    host.shared.write(|l| l.sign_grant(&q, Dur::Always, true, now_ms())).unwrap();
    gate.apply(&local::peers_from(&dm.client, &he, pid.as_str(), perm::ROUTE_CONNECT).await.unwrap(), now_ms());
    assert_eq!(gate.check(&ctl_peer, now_ms()), Ok(guest.net.me()));
    // the same question from the guest's side goes to the host, about the guest's audio
    let rows = local::peers_from(&ctl.client, &ge, pid.as_str(), perm::ROUTE_CONNECT).await.unwrap();
    assert!(rows.iter().any(|r| r.peer == ctl_peer && r.right.allowed()), "the guest's own app hears the guest");
    match local::peers_from(&dm.client, &he, pid.as_str(), perm::PROJECT_EDIT).await {
        Err(ServiceError::Refused { reason }) => assert_eq!(reason, "not-asked-for"),
        other => panic!("expected not-asked-for, got {other:?}"),
    }

    // the transport: the guest's controller follows it, but an engineer may not start it
    let host_peer = host.net.me().to_string();
    let f = Mutex::new(TransportFollower::new());
    for _ in 0..4 {
        sync(&ctl.client, &host_peer, &f, &monotonic_ns).await.unwrap();
    }
    assert!(f.lock().unwrap().plan().is_some_and(|p| !p.rolling));
    match control(&ctl.client, &host_peer, &f, Control::Start).await {
        Err(ServiceError::App { code, .. }) => assert_eq!(code, "transport.control"),
        other => panic!("expected transport.control, got {other:?}"),
    }
    // as an editor it may; the host's transport rolls and the follower sees it
    host.shared.write(|l| l.set_role(&pid, &guest.net.me(), EDITOR, now_ms())).unwrap();
    let plan = control(&ctl.client, &host_peer, &f, Control::Start).await.unwrap();
    assert!(plan.rolling);
    assert!(host.net.transport().lock().unwrap().plan().rolling);
    // the host's own drum machine may always
    let fd = Mutex::new(TransportFollower::new());
    sync(&dm.client, &host_peer, &fd, &monotonic_ns).await.unwrap();
    assert!(!control(&dm.client, &host_peer, &fd, Control::Stop).await.unwrap().rolling);

    // a stranger is not let in
    let fs = Mutex::new(TransportFollower::new());
    stranger.dialer.hint(host.net.me().as_str().parse().unwrap(), link.addrs.iter().map(|a| a.parse().unwrap()).collect());
    match sync(&stranger.client, &host_peer, &fs, &monotonic_ns).await {
        Err(ServiceError::Refused { reason }) => assert_eq!(reason, "not-member"),
        other => panic!("expected not-member, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
