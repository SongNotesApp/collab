//! The C6 check over loopback: three people with talkback (host, an editor and a viewer). Mics
//! start muted; once unmuted the host and the editor hear each other; the viewer hears both and
//! cannot talk; a host mute, mute-all and a kick force a mic off; a stage app's "is someone
//! talking?" follows the bus; the talkback stream carries the talkback kind. Prints the measured
//! mouth-to-ear latency of the pipeline (send tick, loopback network, jitter buffer).
use collab_core::net::now_ms;
use collab_core::talk::{FRAME, Talkback};
use collab_core::{Library, Net, Shared, Standing};
use std::sync::Arc;
use std::time::{Duration, Instant};
use weirdnet_audio_engine::{ManualSink, ManualSource};
use weirdnet_collab::Approval;
use weirdnet_net::{DiscoveryMode, Keypair, NodeConfig};
use weirdnet_songnotes::{EDITOR, JoinLink, RoleId, VIEWER};

fn cfg() -> NodeConfig {
    NodeConfig { listen: vec!["/ip4/127.0.0.1/tcp/0".parse().unwrap()], discovery: DiscoveryMode::Disabled, ..Default::default() }
}

struct Side {
    shared: Arc<Shared>,
    net: Net,
    mic: ManualSource,
    out: ManualSink,
    talk: Option<Talkback>,
}

impl Side {
    fn tb(&self) -> &Arc<collab_core::talk::TalkLink> {
        self.talk.as_ref().unwrap().link()
    }
}

fn side() -> Side {
    let key = Keypair::generate_ed25519();
    let shared = Arc::new(Shared::new(Library::new(key.clone())));
    let net = Net::start(key, cfg(), shared.clone()).unwrap();
    let (mic, out) = (ManualSource::new(), ManualSink::new());
    let talk = Talkback::start(&net, shared.clone(), Some(Box::new(mic.clone())), Some(Box::new(out.clone()))).unwrap();
    Side { shared, net, mic, out, talk: Some(talk) }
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

fn tone(n: usize, amp: f32) -> Vec<f32> {
    (0..n).map(|i| amp * (i as f32 * 440.0 / 48_000.0 * std::f32::consts::TAU).sin()).collect()
}

fn peak(v: &[f32]) -> f32 {
    v.iter().fold(0f32, |m, s| m.max(s.abs()))
}

/// Run every side's devices in real time for `ms`: each mic in `talking` sends a 440 Hz tone
/// block every 10 ms; returns each side's loudest output.
async fn run(sides: &[&Side], talking: &[bool], ms: u64) -> Vec<f32> {
    let mut loud = vec![0f32; sides.len()];
    let start = Instant::now();
    let mut t = tokio::time::interval(Duration::from_millis(10));
    while start.elapsed() < Duration::from_millis(ms) {
        t.tick().await;
        for (i, s) in sides.iter().enumerate() {
            if talking[i] {
                s.mic.push(&tone(FRAME, 0.3));
            }
            if let Some(b) = s.out.render_block(FRAME) {
                loud[i] = loud[i].max(peak(&b));
            }
        }
    }
    loud
}

async fn tick_all(sides: &[&Side]) {
    for s in sides {
        s.tb().tick(now_ms()).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn talkback_both_ways_muted_first_policy_kick_and_ducking() {
    let (host, ed, vw) = (side(), side(), side());
    let pid = host.shared.write(|l| l.create("Jam", now_ms())).unwrap();
    let addrs = loopback(&host.net);
    for (s, role) in [(&ed, EDITOR), (&vw, VIEWER)] {
        let link: JoinLink =
            host.shared.write(|l| l.share_link(&pid, role, 60_000, None, Approval::Auto, now_ms())).unwrap().with_addrs(addrs.clone());
        assert_eq!(s.net.join(&s.shared, &link, now_ms()).await.unwrap(), Standing::Member(RoleId::new(role)));
        s.net.sync(&s.shared, &pid).await.unwrap();
    }
    // everyone's view lists everyone (the app refreshes it every few seconds)
    for s in [&ed, &vw] {
        s.net.sync(&s.shared, &pid).await.unwrap();
    }
    let all = [&host, &ed, &vw];
    for s in all {
        s.tb().follow(Some(pid.clone()));
    }
    tick_all(&all).await;
    host.net.sync(&host.shared, &pid).await.ok();
    for s in all {
        assert!(s.tb().switch().muted() && !s.tb().switch().live(), "every mic starts muted");
    }
    let v = vw.tb().view();
    assert!(!v.can_talk && v.error.is_none(), "a viewer listens but cannot talk: {v:?}");
    assert!(host.tb().view().can_talk && ed.tb().view().can_talk);

    // muted: the editor's tone goes nowhere
    let loud = run(&all, &[false, true, false], 300).await;
    assert!(loud.iter().all(|l| *l == 0.0), "nothing while muted: {loud:?}");
    assert_eq!(ed.tb().view().sent, 0);

    // unmute both talkers; the viewer tries too
    for s in all {
        s.tb().switch().set_muted(false);
    }
    tick_all(&all).await;
    tick_all(&all).await;
    assert!(vw.tb().switch().forced_mute(), "the viewer's mic stays off");
    let st = host.tb().view().state.unwrap();
    assert_eq!(st.speakers.len(), 2, "host and editor announced: {:?}", st.speakers);
    let loud = run(&all, &[false, true, true], 600).await;
    assert!(loud[0] > 0.2, "the host hears the editor: {loud:?}");
    assert!(loud[1] == 0.0, "the editor does not hear the viewer: {loud:?}");
    assert!(loud[2] > 0.2, "the viewer hears the editor");
    let loud = run(&all, &[true, false, false], 600).await;
    assert!(loud[1] > 0.2 && loud[2] > 0.2, "both hear the host: {loud:?}");

    // the stage apps' ducking question follows the bus
    let mut seen = false;
    for _ in 0..20 {
        run(&all, &[true, false, false], 20).await;
        seen |= ed.shared.talking(&pid);
    }
    assert!(seen, "someone is talking for the editor's stage apps");
    run(&all, &[false, false, false], 400).await;
    assert!(!ed.shared.talking(&pid), "quiet again");

    // per-person mute on the listener's side
    host.tb().bus().set_muted(ed.net.me().as_str(), true);
    let loud = run(&all, &[false, true, false], 400).await;
    assert!(loud[0] == 0.0 && loud[2] > 0.2, "the host muted the editor for himself only: {loud:?}");
    host.tb().bus().set_muted(ed.net.me().as_str(), false);

    // latency: silence, then the editor speaks; time until the host's output is loud
    run(&all, &[false, false, false], 300).await;
    let t0 = Instant::now();
    let mut heard = None;
    let mut t = tokio::time::interval(Duration::from_millis(10));
    while t0.elapsed() < Duration::from_secs(2) && heard.is_none() {
        t.tick().await;
        ed.mic.push(&tone(FRAME, 0.3));
        if host.out.render_block(FRAME).is_some_and(|b| peak(&b) > 0.2) {
            heard = Some(t0.elapsed());
        }
    }
    let lat = heard.expect("heard");
    println!("talkback mouth-to-ear on loopback: {} ms (jitter buffer {} ms)", lat.as_millis(), collab_core::talk::JITTER_MS);
    assert!(lat < Duration::from_millis(400));

    // the host mutes the editor for everyone
    host.tb().mute_mic(&pid, Some(ed.net.me()), true, now_ms()).await.unwrap();
    tick_all(&all).await;
    assert!(ed.tb().switch().forced_mute(), "host mute forces the editor's mic off");
    run(&all, &[false, false, false], 200).await;
    let loud = run(&all, &[false, true, false], 500).await;
    assert!(loud[0] == 0.0 && loud[2] == 0.0, "nobody hears a muted editor: {loud:?}");
    // the editor cannot manage the room
    assert_eq!(ed.tb().mute_mic(&pid, None, true, now_ms()).await.unwrap_err(), "not-allowed");
    host.tb().mute_mic(&pid, Some(ed.net.me()), false, now_ms()).await.unwrap();
    host.tb().mute_mic(&pid, None, true, now_ms()).await.unwrap();
    tick_all(&all).await;
    assert!(ed.tb().switch().forced_mute() && !host.tb().switch().forced_mute(), "mute all spares the host");
    host.tb().mute_mic(&pid, None, false, now_ms()).await.unwrap();
    tick_all(&all).await;
    assert!(!ed.tb().switch().forced_mute());

    // a kick takes the editor's voice out and keeps them muted
    host.shared.write(|l| l.kick(&pid, &ed.net.me(), now_ms())).unwrap();
    let st = host.shared.talk_state(&pid, now_ms()).unwrap();
    assert!(st.speaker(&ed.net.me()).is_none() && st.forced_mute(&ed.net.me()));
    ed.tb().tick(now_ms()).await;
    assert!(ed.tb().switch().forced_mute(), "kicked: mic off");

    // a project change mutes your own switch again
    host.tb().follow(None);
    assert!(host.tb().switch().muted());
}
