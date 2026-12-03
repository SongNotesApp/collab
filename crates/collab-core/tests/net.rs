//! Two real nodes over TCP on 127.0.0.1: the C2 check. One creates a link, the other joins by
//! link, the host approves, a link expires, a revoked link stops working, a denied person is out.
use collab_core::net::now_ms;
use collab_core::{JoinError, Library, Net, Qr, Shared, Standing};
use std::sync::Arc;
use weirdnet_collab::Approval;
use weirdnet_net::{DiscoveryMode, Keypair, NodeConfig};
use weirdnet_songnotes::{JoinLink, RoleId, VIEWER};

struct Side {
    shared: Arc<Shared>,
    net: Net,
}

fn side() -> Side {
    let key = Keypair::generate_ed25519();
    let shared = Arc::new(Shared::new(Library::new(key.clone())));
    let cfg = NodeConfig { listen: vec!["/ip4/127.0.0.1/tcp/0".parse().unwrap()], discovery: DiscoveryMode::Disabled, ..Default::default() };
    let net = Net::start(key, cfg, shared.clone()).unwrap();
    Side { shared, net }
}

/// A link with the host's loopback address in it, as "share directly" would make.
fn link(host: &Side, project: &weirdnet_songnotes::ProjectId, ttl_ms: i64, approval: Approval) -> JoinLink {
    let l = host.shared.write(|lib| lib.share_link(project, VIEWER, ttl_ms, None, approval, now_ms())).unwrap();
    let mut addrs = Vec::new();
    for _ in 0..50 {
        addrs = host.net.direct_addrs().into_iter().filter(|a| a.contains("/127.0.0.1/")).collect();
        if !addrs.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!addrs.is_empty(), "the host listens on loopback");
    l.with_addrs(addrs)
}

fn refused(r: Result<Standing, JoinError>) -> String {
    match r {
        Err(JoinError::Refused(code)) => code,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn join_by_link_approve_expire_revoke_and_deny_over_the_network() {
    let (host, guest, other) = (side(), side(), side());
    let pid = host.shared.write(|lib| lib.create("Summer Beat", now_ms())).unwrap();

    // a link that needs the host's approval, carried as text (as a QR code would)
    let l = link(&host, &pid, 60_000, Approval::HostApproves);
    let text = l.to_string();
    assert!(Qr::new(&text).unwrap().width >= 21);
    let parsed: JoinLink = text.parse().unwrap();
    assert_eq!(parsed.host, Some(host.net.me()));

    let r0 = host.shared.revision();
    assert_eq!(guest.net.join(&guest.shared, &parsed, now_ms()).await.unwrap(), Standing::Pending);
    assert!(host.shared.revision() > r0, "the host's window hears about the request");
    assert_eq!(host.shared.read(|lib| lib.pending(&pid)), vec![guest.net.me()]);
    let req = guest.shared.read(|lib| lib.requests().into_iter().cloned().collect::<Vec<_>>());
    assert_eq!((req.len(), req[0].title.as_deref()), (1, Some("Summer Beat")), "waiting people see the title");
    // asking again while waiting is harmless
    assert_eq!(guest.net.join(&guest.shared, &parsed, now_ms()).await.unwrap(), Standing::Pending);
    assert_eq!(guest.net.refresh(&guest.shared, &pid, now_ms()).await.unwrap(), Standing::Pending);

    host.shared.write(|lib| lib.approve(&pid, &guest.net.me(), now_ms())).unwrap();
    let viewer = RoleId::new(VIEWER);
    assert_eq!(guest.net.refresh(&guest.shared, &pid, now_ms()).await.unwrap(), Standing::Member(viewer.clone()));
    let e = guest.shared.read(|lib| lib.entry(&pid).cloned()).expect("the project is in the guest's list");
    assert_eq!((e.title.as_str(), &e.host, &e.role), ("Summer Beat", &host.net.me(), &viewer));
    assert!(guest.shared.read(|lib| lib.requests().is_empty()));

    // a third person is turned away
    assert_eq!(other.net.join(&other.shared, &parsed, now_ms()).await.unwrap(), Standing::Pending);
    host.shared.write(|lib| lib.deny(&pid, &other.net.me(), now_ms())).unwrap();
    assert_eq!(other.net.refresh(&other.shared, &pid, now_ms()).await.unwrap(), Standing::Out);
    assert!(other.shared.read(|lib| lib.requests().is_empty() && lib.entry(&pid).is_none()));

    // an auto link that expires
    let short = link(&host, &pid, 1, Approval::Auto);
    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    assert_eq!(refused(other.net.join(&other.shared, &short, now_ms()).await), "expired");

    // an auto link that works, then is revoked
    let auto = link(&host, &pid, 60_000, Approval::Auto);
    assert_eq!(other.net.join(&other.shared, &auto, now_ms()).await.unwrap(), Standing::Member(viewer.clone()));
    host.shared.write(|lib| lib.revoke_link(&pid, &auto.invite, false, now_ms())).unwrap();
    let late = side();
    assert_eq!(refused(late.net.join(&late.shared, &auto, now_ms()).await), "revoked");

    // nobody learns the title without a link; a made-up project is unknown
    let mut fake = JoinLink::new(weirdnet_songnotes::ProjectId::new("nope-000000"), auto.invite.clone()).with_host(host.net.me());
    fake = fake.with_addrs(auto.addrs.clone());
    assert_eq!(refused(late.net.join(&late.shared, &fake, now_ms()).await), "unknown-project");

    // your own link is not a join
    assert!(matches!(host.net.join(&host.shared, &auto, now_ms()).await, Err(JoinError::OwnProject)));
}

#[test]
fn the_network_side_can_be_shared_with_tasks() {
    fn shareable<T: Send + Sync>() {}
    shareable::<Net>();
    shareable::<Shared>();
}
