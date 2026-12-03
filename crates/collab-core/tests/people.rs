//! The C3 check over loopback: people, presence across apps, a role change reaching a live app
//! within the re-authorisation interval, kick, ban and the audit each person sees. The "stage
//! app" uses only the weirdnet-songnotes client, as the drum machine will.
use collab_core::net::now_ms;
use collab_core::{Library, Net, Shared, Standing};
use std::sync::Arc;
use std::time::{Duration, Instant};
use weirdnet_collab::Approval;
use weirdnet_net::{DiscoveryMode, Handler, Keypair, Node, NodeConfig, PeerId, WEIRDNET};
use weirdnet_service::Client;
use weirdnet_service::net::NetDialer;
use weirdnet_songnotes::service::{RE_AUTH_MS, client};
use weirdnet_songnotes::{Activity, EDITOR, JoinLink, RoleId, UserId, VIEWER};

fn cfg() -> NodeConfig {
    NodeConfig { listen: vec!["/ip4/127.0.0.1/tcp/0".parse().unwrap()], discovery: DiscoveryMode::Disabled, ..Default::default() }
}

struct Side {
    shared: Arc<Shared>,
    net: Net,
}

fn side() -> Side {
    let key = Keypair::generate_ed25519();
    let shared = Arc::new(Shared::new(Library::new(key.clone())));
    let net = Net::start(key, cfg(), shared.clone()).unwrap();
    Side { shared, net }
}

fn loopback(net: &Net) -> Vec<String> {
    for _ in 0..50 {
        let a: Vec<String> = net.direct_addrs().into_iter().filter(|a| a.contains("/127.0.0.1/")).collect();
        if !a.is_empty() {
            return a;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no loopback address")
}

struct H;
impl Handler<String, String> for H {
    fn request(&self, _: &PeerId, q: String) -> String {
        q
    }
}

/// A stage app: its own node and only the SDK client.
struct Stage {
    _node: Arc<Node<String, String>>,
    client: Client,
    user: UserId,
}

fn stage(host: &UserId, addrs: &[String]) -> Stage {
    let key = Keypair::generate_ed25519();
    let user = UserId::of_keypair(&key);
    let node = Arc::new(Node::start(&WEIRDNET, key, cfg(), Arc::new(H)).unwrap());
    let d = NetDialer::new(node.clone());
    d.hint(host.as_str().parse().unwrap(), addrs.iter().map(|a| a.parse().unwrap()).collect());
    Stage { _node: node, client: Client::new(Arc::new(d)), user }
}

#[tokio::test(flavor = "multi_thread")]
async fn people_presence_role_change_kick_ban_and_audit() {
    let (host, guest) = (side(), side());
    let me = host.net.me();
    let pid = host.shared.write(|l| l.create("Jam", now_ms())).unwrap();
    let link: JoinLink =
        host.shared.write(|l| l.share_link(&pid, VIEWER, 60_000, None, Approval::Auto, now_ms())).unwrap().with_addrs(loopback(&host.net));

    // the collab app joins and says it is here
    assert_eq!(guest.net.join(&guest.shared, &link, now_ms()).await.unwrap(), Standing::Member(RoleId::new(VIEWER)));
    guest.net.here(&guest.shared, &pid, "collab", Activity::Active).await.unwrap();

    // a stage app joins with the SDK alone and says it is in the drum machine
    let st = stage(&me, &link.addrs);
    let s = client::open(&st.client, &me).await.unwrap();
    assert_eq!(client::join(&s, &link.to_string()).await.unwrap().standing, Standing::Member(RoleId::new(VIEWER)));
    client::here(&s, &pid, "drummachine", Activity::Active).await.unwrap();
    host.shared.note_here(&pid, &me, "collab", Activity::Active, now_ms());

    // presence shows the app each person is in, on the host and on a member's view
    let hv = host.shared.view_for(&pid, &me, now_ms()).unwrap();
    assert_eq!(hv.people[0].user, me, "the host first");
    let app_of = |v: &weirdnet_songnotes::ProjectView, u: &UserId| v.person(u).map(|p| p.apps.iter().map(|h| h.app.clone()).collect::<Vec<_>>());
    assert_eq!(app_of(&hv, &guest.net.me()), Some(vec!["collab".into()]));
    assert_eq!(app_of(&hv, &st.user), Some(vec!["drummachine".into()]));
    assert_eq!(guest.net.sync(&guest.shared, &pid).await.unwrap(), Standing::Member(RoleId::new(VIEWER)));
    let gv = guest.shared.view(&pid).unwrap();
    assert_eq!(app_of(&gv, &st.user), Some(vec!["drummachine".into()]));
    assert_eq!(app_of(&gv, &me), Some(vec!["collab".into()]));
    assert!(gv.audit_verifies());
    assert!(gv.audit.iter().all(|e| e.kind.involves(&guest.net.me())), "a member sees only their part of the audit");
    assert!(hv.audit.len() > gv.audit.len(), "the host sees it all");

    // a role change reaches the live stage app within the re-authorisation interval
    let changed = Instant::now();
    host.shared.write(|l| l.set_role(&pid, &st.user, EDITOR, now_ms())).unwrap();
    let mut seen = None;
    while changed.elapsed() < Duration::from_millis(3 * RE_AUTH_MS as u64) {
        let v = client::sync(&s, &pid).await.unwrap();
        if v.standing == Standing::Member(RoleId::new(EDITOR)) {
            seen = Some(changed.elapsed());
            break;
        }
        tokio::time::sleep(Duration::from_millis(RE_AUTH_MS as u64)).await;
    }
    let seen = seen.expect("the stage app sees its new role");
    assert!(seen <= Duration::from_millis(RE_AUTH_MS as u64 + 1000), "seen after {seen:?}");

    // the host's role change also reaches the collab app's list
    host.shared.write(|l| l.set_role(&pid, &guest.net.me(), EDITOR, now_ms())).unwrap();
    guest.net.sync(&guest.shared, &pid).await.unwrap();
    assert_eq!(guest.shared.read(|l| l.entry(&pid).unwrap().role.clone()), RoleId::new(EDITOR));

    // kick: the guest is out, the project leaves their list, and they can no longer report presence
    host.shared.write(|l| l.kick(&pid, &guest.net.me(), now_ms())).unwrap();
    assert_eq!(guest.net.sync(&guest.shared, &pid).await.unwrap(), Standing::Out);
    assert!(guest.shared.read(|l| l.entry(&pid).is_none()) && guest.shared.view(&pid).is_none());
    let st2 = stage(&me, &link.addrs);
    let s2 = client::open(&st2.client, &me).await.unwrap();
    let err = client::here(&s2, &pid, "drummachine", Activity::Active).await.unwrap_err();
    assert!(err.to_string().contains("not-member"), "{err}");

    // ban: the stage app's view is refused, its status says banned, the link no longer lets it in
    host.shared.write(|l| l.ban(&pid, &st.user, now_ms())).unwrap();
    assert!(client::sync(&s, &pid).await.is_err());
    assert_eq!(client::status(&s, &pid).await.unwrap().standing, Standing::Banned);
    assert!(client::join(&s, &link.to_string()).await.is_err());

    // the host's audit tells the story
    let lines: Vec<String> = host
        .shared
        .view_for(&pid, &me, now_ms())
        .unwrap()
        .audit
        .iter()
        .map(|e| {
            weirdnet_songnotes::service::audit_line(e, |u| {
                if *u == me {
                    "host".into()
                } else if *u == st.user {
                    "stage".into()
                } else {
                    "guest".into()
                }
            })
        })
        .collect();
    for want in ["host changed stage from viewer to editor", "host removed guest", "host banned stage"] {
        assert!(lines.iter().any(|l| l == want), "{want} in {lines:?}");
    }
}
