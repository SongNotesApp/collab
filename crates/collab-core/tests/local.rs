//! C5: a stage app on this machine asks the collab app for the view and the host's
//! certificate over the local control channel, for a project the collab app hosts and for one it
//! joined; its presence reaches the host; Open and Status reach the window; a stranger is refused.
use collab_core::local::LocalEvent;
use collab_core::net::now_ms;
use collab_core::{Library, Net, Shared, Standing};
use std::sync::Arc;
use std::time::Duration;
use weirdnet_collab::Approval;
use weirdnet_net::{DiscoveryMode, Handler, Keypair, Node, NodeConfig, PeerId, WEIRDNET};
use weirdnet_service::net::NetDialer;
use weirdnet_service::{Client, ServiceError};
use weirdnet_songnotes::local::{self, Entry, Registry};
use weirdnet_songnotes::stage::{Gate, Source, Stage};
use weirdnet_songnotes::{Activity, RoleId, UserId, VIEWER, perm};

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
async fn stage_apps_get_views_and_certificates_through_the_collab_app() {
    let dir = std::env::temp_dir().join(format!("collab-local-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let reg = Registry::open(&dir).unwrap();
    let host = side(Some(Registry::open(&dir).unwrap()));
    let guest = side(Some(Registry::open(&dir).unwrap()));
    let pid = host.shared.write(|lib| lib.create("Summer Beat", now_ms())).unwrap();
    let addrs = loopback(|| host.net.direct_addrs());
    let link = host.shared.write(|lib| lib.share_link(&pid, VIEWER, 60_000, None, Approval::Auto, now_ms())).unwrap().with_addrs(addrs);
    assert_eq!(guest.net.join(&guest.shared, &link, now_ms()).await.unwrap(), Standing::Member(RoleId::new(VIEWER)));

    // both collab apps and one stage app in the registry
    let he = entry_of(local::COLLAB_APP, host.net.me().to_string(), loopback(|| host.net.direct_addrs()));
    let ge = entry_of(local::COLLAB_APP, guest.net.me().to_string(), loopback(|| guest.net.direct_addrs()));
    let (dm, stranger) = (stage_app(), stage_app());
    let de = entry_of("drummachine", dm.node.peer_id().to_string(), loopback(|| dm.node.reachable_addrs()));
    let _g = [reg.register(&he).unwrap(), reg.register(&ge).unwrap(), reg.register(&de).unwrap()];
    for s in [&dm, &stranger] {
        for e in [&he, &ge] {
            s.dialer.hint(e.peer.parse().unwrap(), e.addrs.iter().map(|a| a.parse().unwrap()).collect());
        }
    }

    // the host's own collab app answers for its project, signing the certificate itself
    let v = local::view_from(&dm.client, &he, pid.as_str(), "drummachine", Activity::Active).await.unwrap();
    assert_eq!((v.me.clone(), v.view.host.clone()), (host.net.me(), host.net.me()));
    let c = v.cert.clone().expect("a certificate");
    assert!(c.verify() && c.user == host.net.me());

    // the guest's collab app asks the host; the certificate is the host's, for the guest
    let v = local::view_from(&dm.client, &ge, pid.as_str(), "drummachine", Activity::Active).await.unwrap();
    assert_eq!((v.me.clone(), v.view.host.clone()), (guest.net.me(), host.net.me()));
    let mut st = Stage::new("drummachine", v.me.clone(), v.view.project.clone(), v.view.host.clone());
    st.apply_view(v.view, now_ms());
    st.apply_cert(v.cert.expect("the host's certificate"), now_ms()).unwrap();
    assert_eq!(st.source(now_ms()), Source::Host);
    assert!(matches!(st.gate(perm::PROJECT_EDIT, now_ms(), |u: &UserId| u.to_string()), Gate::Locked { .. }), "a viewer cannot edit");
    let apps = host.shared.apps_of(&pid, &guest.net.me(), now_ms());
    assert!(apps.iter().any(|h| h.app == "drummachine"), "the host sees the guest in the drum machine: {apps:?}");

    // the collab app closes: the stored certificate still decides
    let path = dir.join("stage.json");
    st.save(&path).unwrap();
    drop(guest);
    let st2 = Stage::restore("drummachine", &pid, &path, now_ms()).expect("the stored stage");
    assert_eq!(st2.source(now_ms()), Source::Stored);
    assert!(matches!(st2.gate(perm::PROJECT_EDIT, now_ms(), |u: &UserId| u.to_string()), Gate::Locked { .. }));

    // a project nobody here knows; Open and Status reach the window
    match local::view_from(&dm.client, &he, "nope-000000", "drummachine", Activity::Idle).await {
        Err(ServiceError::Refused { reason }) => assert_eq!(reason, "unknown-project"),
        other => panic!("expected unknown-project, got {other:?}"),
    }
    let deep = format!("weirdnet-songnotes://collab/{pid}/people");
    assert_eq!(local::open_in(&dm.client, &he, &deep).await.unwrap(), local::Resp::Done);
    assert_eq!(local::open_in(&dm.client, &he, "https://example.com").await.unwrap(), local::Resp::Refused("bad-link".into()));
    assert_eq!(local::push_status(&dm.client, &he, "drummachine", pid.as_str(), "viewer, playing").await.unwrap(), local::Resp::Done);
    let events = host.net.local_events();
    assert_eq!(
        events,
        vec![
            LocalEvent::Open(deep.clone()),
            LocalEvent::Status { app: "drummachine".into(), project: pid.to_string(), line: "viewer, playing".into() }
        ]
    );

    // a process not in the registry is refused
    match local::view_from(&stranger.client, &he, pid.as_str(), "drummachine", Activity::Active).await {
        Err(ServiceError::Refused { reason }) => assert_eq!(reason, "not-local"),
        other => panic!("expected not-local, got {other:?}"),
    }
    assert!(host.net.local_events().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
