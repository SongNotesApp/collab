//! The C4 check over loopback: a project-level override changes a person's right in every app,
//! the audio owner answers consent questions (once, always, one stream, decline) and revokes an
//! always grant, and the explainer names the rule that decided. The stage app uses only the
//! weirdnet-songnotes client.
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
async fn overrides_consent_and_the_why() {
    use weirdnet_collab::{Decision, Duration as Dur, Effect, Subject};
    use weirdnet_songnotes::perm::{CHAT_WRITE, PROJECT_EDIT, STREAM_RECORD};
    use weirdnet_songnotes::service::{decision_word, why_lines};
    let (host, owner) = (side(), side());
    let me = host.net.me();
    let ana = owner.net.me();
    let pid = host.shared.write(|l| l.create("Jam", now_ms())).unwrap();
    let addrs = loopback(&host.net);
    let link = |role: &str| -> JoinLink {
        host.shared.write(|l| l.share_link(&pid, role, 60_000, None, Approval::Auto, now_ms())).unwrap().with_addrs(addrs.clone())
    };

    owner.net.join(&owner.shared, &link(EDITOR), now_ms()).await.unwrap();
    let st = stage(&me, &addrs);
    let s = client::open(&st.client, &me).await.unwrap();
    client::join(&s, &link(ENGINEER).to_string()).await.unwrap();
    let name = |u: &UserId| {
        if *u == me {
            "Host".to_string()
        } else if *u == ana {
            "Ana".to_string()
        } else {
            "Eng".to_string()
        }
    };

    // recording Ana's guitar needs her consent, and asking puts the question in her queue
    let e = client::can(&s, &pid, STREAM_RECORD, Some(&ana), Some("guitar"), false).await.unwrap();
    assert_eq!(e.decision, Decision::NeedsConsent { owner: ana.clone() });
    assert!(why_lines(&e, name).contains(&"Ana has not said yes".to_string()));
    owner.net.sync(&owner.shared, &pid).await.unwrap();
    let qs = owner.shared.view(&pid).unwrap().consent_requests;
    assert_eq!(qs.len(), 1);
    assert_eq!((qs[0].requester.clone(), qs[0].stream.as_ref().map(|s| s.to_string())), (st.user.clone(), Some("guitar".into())));

    // the host cannot answer for her
    assert!(host.shared.write(|l| l.sign_grant(&qs[0], Dur::Always, false, now_ms())).is_err());

    // she says yes, always, for this stream; the stage app may record it, not her vocals
    let always = owner.net.grant(&owner.shared, &qs[0], Dur::Always, false, now_ms()).await.unwrap();
    let e = client::can(&s, &pid, STREAM_RECORD, Some(&ana), Some("guitar"), true).await.unwrap();
    assert_eq!(decision_word(&e.decision, name), "allowed");
    assert!(why_lines(&e, name).contains(&"Ana said yes, always".to_string()));
    assert!(client::can(&s, &pid, STREAM_RECORD, Some(&ana), Some("guitar"), true).await.unwrap().allowed(), "always stays");
    owner.net.sync(&owner.shared, &pid).await.unwrap();
    let ov = owner.shared.view(&pid).unwrap();
    assert!(ov.consent_requests.is_empty(), "answered");
    assert_eq!(ov.grants, vec![always.clone()]);

    // someone else replaying her grant or revoking it is refused
    let err = client::grant(&s, always.clone(), None).await.unwrap_err();
    assert!(err.to_string().contains("not-owner"), "{err}");

    // vocals: once, used up by the take
    let e = client::can(&s, &pid, STREAM_RECORD, Some(&ana), Some("vocals"), false).await.unwrap();
    assert!(!e.allowed());
    owner.net.sync(&owner.shared, &pid).await.unwrap();
    let q = owner.shared.view(&pid).unwrap().consent_requests.remove(0);
    owner.net.grant(&owner.shared, &q, Dur::Once, false, now_ms()).await.unwrap();
    let e = client::can(&s, &pid, STREAM_RECORD, Some(&ana), Some("vocals"), true).await.unwrap();
    assert!(why_lines(&e, name).contains(&"Ana said yes once".to_string()), "{:?}", why_lines(&e, name));
    assert!(!client::can(&s, &pid, STREAM_RECORD, Some(&ana), Some("vocals"), false).await.unwrap().allowed(), "spent");

    // a declined question leaves her queue
    owner.net.sync(&owner.shared, &pid).await.unwrap();
    let q = owner.shared.view(&pid).unwrap().consent_requests.remove(0);
    owner.net.decline(&owner.shared, &q).await.unwrap();
    owner.net.sync(&owner.shared, &pid).await.unwrap();
    assert!(owner.shared.view(&pid).unwrap().consent_requests.is_empty());

    // she revokes the always grant: the next decision says no
    owner.net.revoke(&owner.shared, &always, now_ms()).await.unwrap();
    let e = client::can(&s, &pid, STREAM_RECORD, Some(&ana), Some("guitar"), true).await.unwrap();
    assert_eq!(decision_word(&e.decision, name), "needs Ana's consent");
    owner.net.sync(&owner.shared, &pid).await.unwrap();
    assert!(owner.shared.view(&pid).unwrap().grants.is_empty());

    // a project-level override for the engineer: it holds in every app (the collab app's view
    // and the stage app's own question agree) and the explainer names it
    assert!(!client::can(&s, &pid, PROJECT_EDIT, None, None, false).await.unwrap().allowed(), "an engineer cannot edit by default");
    let rule = host.shared.write(|l| l.set_override(&pid, Subject::Member(st.user.clone()), PROJECT_EDIT, Effect::Allow, now_ms())).unwrap();
    let deny = host.shared.write(|l| l.set_override(&pid, Subject::Member(st.user.clone()), CHAT_WRITE, Effect::Deny, now_ms())).unwrap();
    let e = client::can(&s, &pid, PROJECT_EDIT, None, None, false).await.unwrap();
    assert!(e.allowed());
    let lines = why_lines(&e, name);
    assert_eq!(lines[0], format!("a rule for this person allows it (rule {rule}, set by Host)"));
    let v = client::sync(&s, &pid).await.unwrap();
    assert!(v.right(PROJECT_EDIT).unwrap().allowed() && !v.right(CHAT_WRITE).unwrap().allowed(), "the view any app reads agrees");
    assert_eq!(why_lines(v.right(CHAT_WRITE).unwrap(), name)[0], format!("a rule for this person denies it (rule {deny}, set by Host)"));
    // replacing and clearing
    host.shared.write(|l| l.set_override(&pid, Subject::Member(st.user.clone()), CHAT_WRITE, Effect::Allow, now_ms())).unwrap();
    assert_eq!(host.shared.read(|l| l.overrides(&pid).len()), 2, "one per person and permission");
    assert!(client::can(&s, &pid, CHAT_WRITE, None, None, false).await.unwrap().allowed());
    assert!(host.shared.write(|l| l.clear_override(&pid, &Subject::Member(st.user.clone()), PROJECT_EDIT, now_ms())).unwrap());
    assert!(!client::can(&s, &pid, PROJECT_EDIT, None, None, false).await.unwrap().allowed(), "back to the role default");

    // who may record whom, for the host's table
    let table = host.shared.read(|l| l.who_records_whom(&pid, now_ms()));
    let row = table.iter().find(|(r, o, _)| *r == st.user && *o == ana).unwrap();
    assert!(matches!(row.2.decision, Decision::NeedsConsent { .. }));

    // the host's audit names the grants given on the host and the rules
    let lines: Vec<String> =
        host.shared.view_for(&pid, &me, now_ms()).unwrap().audit.iter().map(|e| weirdnet_songnotes::service::audit_line(e, name)).collect();
    assert!(lines.iter().any(|l| l.contains("PROJECT_EDIT") || l.contains("project.edit")), "{lines:?}");
    // grants signed on her node are in the audit as hers
    assert!(lines.iter().any(|l| l == "Ana let Eng stream.record"), "{lines:?}");
    let hv = host.shared.view_for(&pid, &me, now_ms()).unwrap();
    assert!(hv.audit_verifies());
    assert!(hv.audit.iter().any(|e| e.by == ana && matches!(e.kind, weirdnet_collab::AuditKind::ConsentRevoked { .. })), "and so is her revocation");
}
