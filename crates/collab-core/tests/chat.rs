//! The C4b chat check over loopback: a member and an SDK-only stage app chat with the host, with
//! mentions, reactions, deletion and a mute through an override.
use collab_core::net::now_ms;
use collab_core::{Library, Net, Shared};
use std::sync::Arc;
use std::time::Duration;
use weirdnet_collab::Approval;
use weirdnet_net::{DiscoveryMode, Handler, Keypair, Node, NodeConfig, PeerId, WEIRDNET};
use weirdnet_service::Client;
use weirdnet_service::net::NetDialer;
use weirdnet_songnotes::service::client;
use weirdnet_songnotes::{EDITOR, ENGINEER, JoinLink, UserId};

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
    key: Keypair,
}

fn stage(host: &UserId, addrs: &[String]) -> Stage {
    let key = Keypair::generate_ed25519();
    let user = UserId::of_keypair(&key);
    let node = Arc::new(Node::start(&WEIRDNET, key.clone(), cfg(), Arc::new(H)).unwrap());
    let d = NetDialer::new(node.clone());
    d.hint(host.as_str().parse().unwrap(), addrs.iter().map(|a| a.parse().unwrap()).collect());
    Stage { _node: node, client: Client::new(Arc::new(d)), user, key }
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_with_mentions_reactions_deletion_and_mute() {
    use weirdnet_collab::{Effect, Subject};
    use weirdnet_songnotes::perm::CHAT_WRITE;
    let (host, ana) = (side(), side());
    let me = host.net.me();
    let pid = host.shared.write(|l| l.create("Jam", now_ms())).unwrap();
    let addrs = loopback(&host.net);
    let link = |role: &str| -> JoinLink {
        host.shared.write(|l| l.share_link(&pid, role, 60_000, None, Approval::Auto, now_ms())).unwrap().with_addrs(addrs.clone())
    };
    ana.net.join(&ana.shared, &link(EDITOR), now_ms()).await.unwrap();
    let st = stage(&me, &addrs);
    let s = client::open(&st.client, &me).await.unwrap();
    client::join(&s, &link(ENGINEER).to_string()).await.unwrap();
    ana.net.sync(&ana.shared, &pid).await.unwrap(); // so Ana knows who is in, for mentions

    // Ana mentions the stage app by the end of its id; the stage app pulls with the SDK
    let tail: String = st.user.as_str().chars().skip(st.user.as_str().len() - 4).collect();
    ana.net.say(&ana.shared, &pid, &format!("ready @{tail}?"), now_ms()).await.unwrap();
    let page = client::chat(&s, &pid, 0).await.unwrap();
    assert_eq!(page.items.len(), 1);
    assert!(page.items[0].mentions(&st.user) && page.items[0].message.author == ana.net.me());

    // the stage app answers and reacts; the host posts too
    let reply = client::say(&s, &st.key, &pid, "ready", vec![], now_ms()).await.unwrap();
    client::react(&s, &pid, &page.items[0].message.id, "👍", true).await.unwrap();
    host.net.say(&host.shared, &pid, "rolling", now_ms()).await.unwrap();

    // Ana's pull merges all of it; a second pull brings only what changed
    let first = ana.net.pull_chat(&ana.shared, &pid).await.unwrap();
    assert_eq!(first.len(), 3);
    let chat = Net::chat(&ana.shared, &pid);
    assert_eq!(
        chat.iter().map(|i| i.message.text.as_str()).collect::<Vec<_>>(),
        ["ready @".to_string() + &tail + "?", "ready".into(), "rolling".into()]
    );
    assert_eq!(chat[0].reactions["👍"].iter().collect::<Vec<_>>(), [&st.user]);
    assert!(ana.net.pull_chat(&ana.shared, &pid).await.unwrap().is_empty());

    // a bad reaction is refused, and nobody deletes someone else's message without chat.manage
    let err = ana.net.react(&ana.shared, &pid, &reply.id, "bad word", true, now_ms()).await.unwrap_err();
    assert!(err.to_string().contains("bad-message"), "{err}");
    let err = ana.net.unsay(&ana.shared, &pid, &reply.id, now_ms()).await.unwrap_err();
    assert!(err.to_string().contains("not-allowed"), "{err}");
    let s2 = client::open(
        &Client::new(Arc::new({
            let d = NetDialer::new(Arc::new(Node::start(&WEIRDNET, Keypair::generate_ed25519(), cfg(), Arc::new(H)).unwrap()));
            d.hint(me.as_str().parse().unwrap(), addrs.iter().map(|a| a.parse().unwrap()).collect());
            d
        })),
        &me,
    )
    .await
    .unwrap();
    assert!(client::chat(&s2, &pid, 0).await.is_err(), "outsiders cannot read");

    // the host deletes the stage app's reply; Ana's next pull sees it gone, in place
    host.net.unsay(&host.shared, &pid, &reply.id, now_ms()).await.unwrap();
    let changed = ana.net.pull_chat(&ana.shared, &pid).await.unwrap();
    assert_eq!(changed.len(), 1);
    let chat = Net::chat(&ana.shared, &pid);
    assert!(chat[1].deleted.is_some() && chat[1].message.text.is_empty() && chat.len() == 3);

    // mute: an override denying chat.write; reading still works
    host.shared.write(|l| l.set_override(&pid, Subject::Member(ana.net.me()), CHAT_WRITE, Effect::Deny, now_ms())).unwrap();
    let err = ana.net.say(&ana.shared, &pid, "let me speak", now_ms()).await.unwrap_err();
    assert!(err.to_string().contains("not-allowed"), "{err}");
    assert!(ana.net.pull_chat(&ana.shared, &pid).await.is_ok());
}
