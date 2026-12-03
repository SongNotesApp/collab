//! The C4b contacts check over loopback: contact links, message requests, trust, presence
//! (base for anyone, detail for trusted), queued delivery, inviting a contact to a project,
//! blocking, a banned identity refused, and a presence directory listing who is online.
use collab_core::net::now_ms;
use collab_core::{Directory, Library, Net, Shared, Standing};
use std::sync::Arc;
use std::time::Duration;
use weirdnet_contacts::{Body, ContactState, Delivery, Presence, PresenceInfo, SessionHint};
use weirdnet_net::{DiscoveryMode, Handler, Keypair, Node, NodeConfig, PeerId, WEIRDNET};
use weirdnet_presence::Status;
use weirdnet_songnotes::{EDITOR, UserId};

fn cfg() -> NodeConfig {
    NodeConfig { listen: vec!["/ip4/127.0.0.1/tcp/0".parse().unwrap()], discovery: DiscoveryMode::Disabled, ..Default::default() }
}

struct Side {
    shared: Arc<Shared>,
    net: Net,
}

fn side_with(key: Keypair) -> Side {
    let shared = Arc::new(Shared::new(Library::new(key.clone())));
    let net = Net::start(key, cfg(), shared.clone()).unwrap();
    Side { shared, net }
}

fn side() -> Side {
    side_with(Keypair::generate_ed25519())
}

fn loopback(addrs: impl Fn() -> Vec<String>) -> Vec<String> {
    for _ in 0..50 {
        let a: Vec<String> = addrs().into_iter().filter(|a| a.contains("/127.0.0.1/")).collect();
        if !a.is_empty() {
            return a;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no loopback address")
}

fn link(s: &Side, name: &str) -> weirdnet_contacts::ContactLink {
    loopback(|| s.net.direct_addrs());
    let mut l = s.net.contact_link(name, true);
    l.addrs.retain(|a| a.contains("/127.0.0.1/"));
    l
}

fn texts(s: &Side, with: &UserId) -> Vec<(String, Delivery)> {
    s.shared
        .contacts()
        .conversation(with)
        .map(|c| c.entries().iter().filter_map(|e| if let Body::Text(t) = &e.msg.body { Some((t.clone(), e.delivery)) } else { None }).collect())
        .unwrap_or_default()
}

struct H;
impl Handler<String, String> for H {
    fn request(&self, _: &PeerId, q: String) -> String {
        q
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn contacts_presence_messages_and_invites() {
    let (ana, bob, carol) = (side(), side(), side());
    let (a, b, c) = (ana.net.me(), bob.net.me(), carol.net.me());

    // Bob adds Ana by her contact link; his first message is a request on her side.
    let ana_link = weirdnet_contacts::ContactLink::parse(&link(&ana, "Ana").to_uri()).unwrap();
    bob.net.add_contact(&bob.shared, &ana_link, now_ms()).unwrap();
    assert_eq!(bob.shared.contacts().state_of(&a), ContactState::Trusted);
    bob.net.send_text(&bob.shared, &a, "hi, it's Bob", now_ms()).await.unwrap();
    assert_eq!(ana.shared.contacts().requests(), vec![b.clone()]);
    assert_eq!(texts(&ana, &b), vec![("hi, it's Bob".to_string(), Delivery::Delivered)]);
    assert_eq!(texts(&bob, &a)[0].1, Delivery::Delivered);

    // Ana accepts by adding him back; the request is gone and she can write back.
    ana.net.add_contact(&ana.shared, &link(&bob, "Bob"), now_ms()).unwrap();
    assert!(ana.shared.contacts().requests().is_empty());
    ana.net.send_text(&ana.shared, &b, "hey Bob", now_ms()).await.unwrap();
    assert_eq!(texts(&bob, &a)[1], ("hey Bob".to_string(), Delivery::Delivered));
    // Read receipts.
    bob.net.mark_read(&bob.shared, &a).await.unwrap();
    assert_eq!(texts(&ana, &b)[1].1, Delivery::Read);

    // Presence: base for anyone, the status line only for trusted contacts.
    ana.shared.contacts().set_presence(PresenceInfo {
        state: Presence::Busy,
        status: Some("mixing".into()),
        in_session: SessionHint::Anonymous,
        updated_ms: now_ms(),
    });
    let pb = bob.net.presence_of(&bob.shared, &a).await.unwrap().unwrap();
    assert_eq!(pb.state, Presence::Busy);
    assert_eq!(pb.detail.unwrap().status.as_deref(), Some("mixing"));
    carol.shared.write(|l| l.remember_addrs(&a, &ana_link.addrs));
    let pc = carol.net.presence_of(&carol.shared, &a).await.unwrap().unwrap();
    assert_eq!(pc.state, Presence::Busy);
    assert!(pc.detail.is_none(), "a stranger sees no detail");

    // Queued delivery: Dave is not up yet; the message waits, then goes once he is.
    let dk = Keypair::generate_ed25519();
    let d = UserId::of_keypair(&dk);
    bob.shared.contacts().trust(&d, "Dave", now_ms());
    bob.net.send_text(&bob.shared, &d, "for later", now_ms()).await.unwrap();
    assert_eq!(texts(&bob, &d), vec![("for later".to_string(), Delivery::Queued)]);
    let dave = side_with(dk);
    bob.shared.write(|l| l.remember_addrs(&d, &link(&dave, "Dave").addrs));
    bob.net.exchange(&bob.shared, &d).await.unwrap();
    assert_eq!(texts(&bob, &d)[0].1, Delivery::Delivered);
    assert_eq!(texts(&dave, &b)[0].0, "for later");

    // Ana invites Bob to a project she hosts; he accepts the card and is in.
    let pid = ana.shared.write(|l| l.create("Jam", now_ms())).unwrap();
    ana.net.invite_contact(&ana.shared, &pid, &b, EDITOR, now_ms()).await.unwrap();
    let card = bob
        .shared
        .contacts()
        .conversation(&a)
        .unwrap()
        .entries()
        .iter()
        .find_map(|e| if let Body::Invite(i) = &e.msg.body { Some(i.clone()) } else { None })
        .expect("invite card");
    assert_eq!(card.project, pid.to_string());
    assert_eq!(collab_core::social::invite_title(&card), Some("Jam"));
    let st = bob.net.accept_invite(&bob.shared, &a, &card, now_ms()).await.unwrap();
    assert!(matches!(st, Standing::Member { .. }), "{st:?}");
    // The card works for Bob only.
    assert!(carol.net.accept_invite(&carol.shared, &a, &card, now_ms()).await.is_err());

    // Blocking: Ana blocks Carol; Carol's message never lands.
    carol.shared.contacts().trust(&a, "Ana", now_ms());
    ana.shared.contacts().block(&c, now_ms());
    let _ = carol.net.send_text(&carol.shared, &a, "let me in", now_ms()).await;
    assert!(texts(&ana, &c).is_empty());
    assert_ne!(texts(&carol, &a)[0].1, Delivery::Delivered);

    // A banned identity is refused too: Ana bans Bob from Jam, and his next message is refused.
    ana.shared.ban(&pid, &b, now_ms()).unwrap();
    assert_eq!(ana.shared.contacts().state_of(&b), ContactState::Blocked);
    let _ = bob.net.send_text(&bob.shared, &a, "why?", now_ms()).await;
    assert!(!texts(&ana, &b).iter().any(|(t, _)| t == "why?"));

    // The presence directory lists who is online, without those you blocked.
    let dkey = Keypair::generate_ed25519();
    let dnode = Arc::new(Node::start(&WEIRDNET, dkey.clone(), cfg(), Arc::new(H)).unwrap());
    let dir = Arc::new(weirdnet_presence::Directory::new(weirdnet_presence::directory::Config::default()));
    let _srv = weirdnet_presence::service::serve(&dnode, dir).unwrap();
    let daddrs = loopback(|| dnode.reachable_addrs().into_iter().collect());
    let directory = Directory::parse(&format!("{}@{}", UserId::of_keypair(&dkey), daddrs.join(","))).unwrap();
    ana.net.publish_presence(&directory, "Ana", Some(Status::Busy), 1).await.unwrap();
    carol.net.publish_presence(&directory, "Carol", Some(Status::Online), 1).await.unwrap();
    dave.net.publish_presence(&directory, "Dave", None, 1).await.unwrap(); // invisible
    let seen = bob.net.refresh_online(&bob.shared, &directory).await.unwrap();
    let names: Vec<_> = seen.iter().map(|o| (o.name.as_str(), o.status)).collect();
    assert!(names.contains(&("Ana", Status::Busy)) && names.contains(&("Carol", Status::Online)), "{names:?}");
    assert!(!names.iter().any(|(n, _)| *n == "Dave"));
    assert_eq!(bob.shared.online(), seen);
    let ana_sees = ana.net.refresh_online(&ana.shared, &directory).await.unwrap();
    assert!(ana_sees.iter().all(|o| o.user != c && o.user != a), "blocked and self left out");
}
