//! The phone app's engine (C7) over loopback: two drivers, as two phones would run them. A link
//! is made and approved, a consent question arrives as a notice and is answered, a contact is
//! added and written to (a message request, then trusted), a mention and an invite card arrive
//! as notices, and once the guest unmutes, the host hears their voice.
use collab_core::driver::{Answer, Config, Devices, Driver, LinkKind, Notice, NoticeKind};
use collab_core::net::now_ms;
use std::sync::Arc;
use std::time::{Duration, Instant};
use weirdnet_audio_engine::{ManualSink, ManualSource};
use weirdnet_net::{DiscoveryMode, NodeConfig};
use weirdnet_songnotes::{ProjectId, perm};

fn home(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("collab-driver-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn driver(rt: &tokio::runtime::Runtime, name: &str, mic: ManualSource, out: ManualSink) -> Arc<Driver> {
    let node = NodeConfig { listen: vec!["/ip4/127.0.0.1/tcp/0".parse().unwrap()], discovery: DiscoveryMode::Disabled, ..Default::default() };
    let cfg = Config { home: home(name), name: Some(name.into()), node, directory: None, link_addrs: Some(vec![]), log: false };
    let devices: Box<dyn FnOnce() -> Result<Devices, String> + Send> = Box::new(move || Ok((Some(Box::new(mic) as _), Some(Box::new(out) as _))));
    let _g = rt.enter();
    let d = Driver::start(cfg, rt.handle().clone(), Some(devices)).unwrap();
    rt.spawn(d.clone().run());
    d
}

/// Wait for a notice of `kind`, keeping the others in `seen`.
fn notice(d: &Driver, seen: &mut Vec<Notice>, kind: NoticeKind) -> Notice {
    let t = Instant::now();
    loop {
        seen.extend(d.take_notices());
        if let Some(i) = seen.iter().position(|n| n.kind == kind) {
            return seen.remove(i);
        }
        assert!(t.elapsed() < Duration::from_secs(20), "no {kind:?} notice; have {seen:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(20), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn two_phones_link_consent_contacts_mentions_invites_and_talk() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build().unwrap();
    let (ana_out, bob_mic) = (ManualSink::new(), ManualSource::new());
    let ana = driver(&rt, "ana", ManualSource::new(), ana_out.clone());
    let bob = driver(&rt, "bob", bob_mic.clone(), ManualSink::new());
    let (mut an, mut bn) = (vec![], vec![]);

    // a link, made and approved
    let pid = ana.create("Jam").unwrap();
    let link = ana.new_link(LinkKind::Editor).unwrap();
    let s = ana.screen();
    let p = s.project.as_ref().unwrap();
    assert_eq!(p.link.as_deref(), Some(link.as_str()));
    assert!(p.qr.as_ref().is_some_and(|q| q.width > 20 && q.dark.len() == (q.width * q.width) as usize));
    assert_eq!(rt.block_on(bob.open(&link)).unwrap(), "pending");
    let n = notice(&ana, &mut an, NoticeKind::JoinRequest);
    assert!(n.body.contains("asks to join Jam"), "{n:?}");
    assert_eq!(ana.screen().project.unwrap().pending.len(), 1);
    ana.decide(&bob.me().to_string(), true);
    let n = notice(&bob, &mut bn, NoticeKind::Standing);
    assert_eq!(n.title, "You are in Jam");
    until("bob sees the project", || bob.screen().project.is_some_and(|p| p.title == "Jam" && p.role == "Editor"));

    // a consent question for Bob, answered from the notice's screen
    let id = ProjectId::new(pid.as_str());
    let e = rt.block_on(ana.net().can(ana.shared(), &id, perm::STREAM_RECORD, Some(&bob.me()), Some("guitar"), true, now_ms())).unwrap();
    assert_ne!(e.decision, weirdnet_collab::Decision::Allowed);
    let n = notice(&bob, &mut bn, NoticeKind::Consent);
    assert!(n.body.contains("asks to record your audio (guitar)"), "{n:?}");
    assert_eq!(bob.screen().project.unwrap().questions.len(), 1);
    rt.block_on(bob.answer(0, Answer::Always)).unwrap();
    until("ana holds the grant", || ana.screen().project.is_some_and(|p| p.grants.iter().any(|g| g.line.contains("lets you record"))));
    until("the question is gone for bob", || bob.screen().project.is_some_and(|p| p.questions.is_empty()));

    // contacts: Bob writes first (a request), Ana trusts him and answers
    bob.add_contact(&ana.contact_link()).unwrap();
    rt.block_on(bob.send_text(&ana.me().to_string(), "hi ana")).unwrap();
    let n = notice(&ana, &mut an, NoticeKind::MessageRequest);
    assert_eq!(n.body, "hi ana");
    assert!(ana.screen().contacts.iter().any(|c| c.user == bob.me().as_str() && c.state == "request"));
    ana.accept_request(&bob.me().to_string());
    rt.block_on(ana.send_text(&bob.me().to_string(), "hello bob")).unwrap();
    let n = notice(&bob, &mut bn, NoticeKind::Message);
    assert_eq!((n.title.as_str(), n.body.as_str()), ("ana", "hello bob"));
    bob.open_conversation(Some(&ana.me().to_string()));
    until("bob's message is delivered", || {
        bob.screen()
            .conversation
            .is_some_and(|c| c.lines.iter().any(|l| l.mine && l.text == "hi ana" && (l.delivery == "delivered" || l.delivery == "read")))
    });

    // a mention by the end of Bob's id
    let tail: String = bob.me().as_str().chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    rt.block_on(ana.say_chat(&format!("ready @{tail}?"))).unwrap();
    let n = notice(&bob, &mut bn, NoticeKind::Mention);
    assert_eq!((n.title.as_str(), n.body.as_str()), ("ana in Jam", &*format!("ready @{tail}?")));

    // an invite card to a second project, joined from the conversation
    let other = ana.create("Demo").unwrap();
    rt.block_on(ana.invite(&bob.me().to_string(), &other)).unwrap();
    let n = notice(&bob, &mut bn, NoticeKind::Invite);
    assert!(n.body.starts_with("Demo as Editor"), "{n:?}");
    let msg = bob.screen().conversation.unwrap().lines.iter().find(|l| l.invite.is_some()).unwrap().id.clone();
    rt.block_on(bob.accept_invite(&ana.me().to_string(), &msg)).unwrap();
    until("bob is in Demo", || bob.screen().projects.iter().any(|p| p.title == "Demo"));

    // talk: back to Jam on both; Bob's mic starts muted and sends nothing; unmuted, Ana hears him
    ana.select(Some(&pid));
    bob.select(Some(&pid));
    std::thread::sleep(Duration::from_millis(1500));
    let bt = bob.screen().project.unwrap().talk;
    assert!(bt.available && bt.muted && bt.can_talk, "{bt:?}");
    assert_eq!(bob.talk_link().unwrap().view().sent, 0);
    bob.set_mic_muted(false);
    let pump = std::thread::spawn(move || {
        let block: Vec<f32> = (0..480).map(|i| 0.3 * (i as f32 * 440.0 / 48_000.0 * std::f32::consts::TAU).sin()).collect();
        for _ in 0..400 {
            bob_mic.push(&block);
            // Ana's output pulls what she hears (a device would)
            let _ = ana_out.render_block(480);
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    until("bob sends", || bob.talk_link().unwrap().view().sent > 0);
    until("ana hears bob", || {
        ana.screen().project.is_some_and(|p| p.talk.people.iter().any(|t| t.user == bob.me().as_str() && t.state == "talking"))
    });
    // the host mutes Bob's mic from her screen
    rt.block_on(ana.mute_mic(Some(&bob.me().to_string()), true)).unwrap();
    until("bob is forced off", || bob.screen().project.is_some_and(|p| p.talk.forced));
    pump.join().unwrap();
}

#[test]
fn contact_links_carry_the_link_addresses() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let node = NodeConfig { listen: vec!["/ip4/127.0.0.1/tcp/0".parse().unwrap()], discovery: DiscoveryMode::Disabled, ..Default::default() };
    let link_addrs = Some(vec!["/ip4/10.0.2.2/tcp/4111".to_string()]);
    let cfg = Config { home: home("addrs"), name: Some("Desk".into()), node, directory: None, link_addrs, log: false };
    let _g = rt.enter();
    let d = Driver::start(cfg, rt.handle().clone(), None).unwrap();
    let l = d.contact_link();
    assert!(l.contains(&format!("addr=/ip4/10.0.2.2/tcp/4111/p2p/{}", d.me())), "{l}");
    assert!(!l.contains("127.0.0.1"), "{l}");
}
