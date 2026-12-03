//! A scripted collab peer with no window, for checking the phone app from a desktop: the other
//! side of `scripts/android/run-phone.sh`. It runs the same driver as the phone and reads one
//! command per line on stdin; everything it sees is printed as `peer: ...` lines.
//!
//! `cargo run -p collab-core --example peer -- HOME PORT LINK_ADDR` listens on 127.0.0.1:PORT and
//! puts LINK_ADDR (for an emulator, `/ip4/10.0.2.2/tcp/PORT`) in its links.
//!
//! Talkback: the mic sends a 100 ms click every 1.5 s and the output listens for it. When the
//! other side plays back what it hears (the phone app's `echo` mic), each click comes back and
//! `peer: rtt N ms` is the whole round trip: two network legs, two jitter buffers and the send
//! ticks, without device buffers.
//!
//! `PEER_MIC=echo` makes this peer the one that plays back what it hears.
//!
//! Commands: `create TITLE`, `link` (an Editor link for it), `approve` (everyone waiting),
//! `answer [no]` (the first question for you, always or no), `contact` (print your contact link), `add LINK`, `join LINK`, `ask PERMISSION STREAM`
//! (ask the host of the selected project about their audio), `accept` (trust the first message request), `dm TEXT` (to the first trusted
//! contact), `say TEXT` (project chat), `unmute`, `mute`, `screen`, `quit`.
use collab_core::driver::{Config, Devices, Driver};
use collab_core::net::now_ms;
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use weirdnet_audio_engine::{AudioSink, AudioSource, CaptureFn, RenderFn, SinkConfig, SinkError, SinkHandle, SinkStats};
use weirdnet_net::{DiscoveryMode, NodeConfig};
use weirdnet_songnotes::ProjectId;

const RATE: u32 = 48_000;
const CLICK_MS: u64 = 100;
const EVERY_MS: u64 = 1_500;

#[derive(Default)]
struct Clock {
    // when the last click started going out (ms since start), and whether it was heard back
    sent_at: AtomicI64,
    heard: AtomicBool,
}

struct Stop(Arc<AtomicBool>);
impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Runs `f` every 10 ms in real time on a thread of its own until the handle drops.
fn every_10ms(name: &str, mut f: impl FnMut(u64) + Send + 'static) -> Result<Stop, SinkError> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let start = Instant::now();
            let mut n = 0u64;
            while !flag.load(Ordering::Relaxed) {
                f(n);
                n += 1;
                if let Some(d) = (start + Duration::from_millis(n * 10)).checked_duration_since(Instant::now()) {
                    std::thread::sleep(d);
                }
            }
        })
        .map_err(|e| SinkError::Backend(e.to_string()))?;
    Ok(Stop(stop))
}

struct ClickMic(Arc<Clock>, Instant);
impl AudioSource for ClickMic {
    fn default_config(&self) -> Result<SinkConfig, SinkError> {
        Ok(SinkConfig::new(RATE, 1))
    }
    fn start(&mut self, config: SinkConfig, mut capture: CaptureFn) -> Result<SinkHandle, SinkError> {
        let (clock, t0) = (self.0.clone(), self.1);
        let stop = every_10ms("peer-click", move |n| {
            let ms = n * 10;
            let phase = ms % EVERY_MS;
            if phase == 0 {
                clock.sent_at.store(t0.elapsed().as_millis() as i64, Ordering::Relaxed);
                clock.heard.store(false, Ordering::Relaxed);
            }
            let on = phase < CLICK_MS;
            let block: Vec<f32> =
                (0..480).map(|i| if on { 0.5 * ((i as f32) * 1000.0 / RATE as f32 * std::f32::consts::TAU).sin() } else { 0.0 }).collect();
            capture(&block);
        })?;
        Ok(SinkHandle::new(config, "click", SinkStats::default(), Box::new(stop)))
    }
}

struct Detector(Arc<Clock>, Instant, Arc<Mutex<Vec<i64>>>);
impl AudioSink for Detector {
    fn default_config(&self) -> Result<SinkConfig, SinkError> {
        Ok(SinkConfig::new(RATE, 1))
    }
    fn start(&mut self, config: SinkConfig, mut render: RenderFn) -> Result<SinkHandle, SinkError> {
        let (clock, t0, rtts) = (self.0.clone(), self.1, self.2.clone());
        let mut buf = vec![0f32; 480 * usize::from(config.channels)];
        let stop = every_10ms("peer-ear", move |_| {
            render(&mut buf);
            let peak = buf.iter().fold(0f32, |m, s| m.max(s.abs()));
            if peak > 0.05 && !clock.heard.swap(true, Ordering::Relaxed) {
                let rtt = t0.elapsed().as_millis() as i64 - clock.sent_at.load(Ordering::Relaxed);
                println!("peer: rtt {rtt} ms (peak {peak:.2})");
                lock(&rtts).push(rtt);
            }
        })?;
        Ok(SinkHandle::new(config, "detector", SinkStats::default(), Box::new(stop)))
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [home, port, link_addr] = a.as_slice() else { return Err("usage: peer HOME PORT LINK_ADDR".into()) };
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?;
    let node = NodeConfig {
        listen: vec![format!("/ip4/127.0.0.1/tcp/{port}").parse().map_err(|e| format!("{e}"))?],
        discovery: DiscoveryMode::Disabled,
        ..Default::default()
    };
    let cfg = Config { home: home.into(), name: Some("Desk".into()), node, directory: None, link_addrs: Some(vec![link_addr.clone()]), log: true };
    let (clock, t0, rtts) = (Arc::new(Clock::default()), Instant::now(), Arc::new(Mutex::new(Vec::new())));
    let (c2, r2) = (clock.clone(), rtts.clone());
    let echo = std::env::var("PEER_MIC").is_ok_and(|m| m == "echo");
    let devices: Box<dyn FnOnce() -> Result<Devices, String> + Send> = Box::new(move || {
        if echo {
            let (s, o) = collab_core::talk::echo_pair();
            return Ok((Some(Box::new(s) as _), Some(Box::new(o) as _)));
        }
        Ok((Some(Box::new(ClickMic(c2.clone(), t0)) as _), Some(Box::new(Detector(c2, t0, r2)) as _)))
    });
    let d = {
        let _g = rt.enter();
        Driver::start(cfg, rt.handle().clone(), Some(devices))?
    };
    rt.spawn(d.clone().run());
    println!("peer: ready {}", d.me());
    {
        let d = d.clone();
        std::thread::spawn(move || {
            loop {
                for n in d.take_notices() {
                    println!("peer: notice {:?}: {}: {}", n.kind, n.title, n.body);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let (cmd, arg) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        match cmd {
            "contact" => println!("peer: contact {}", d.contact_link()),
            "add" => println!("peer: add {:?}", d.add_contact(arg)),
            "join" => println!("peer: join {:?}", rt.block_on(d.open(arg))),
            "ask" => {
                let (perm, stream) = arg.split_once(' ').unwrap_or((arg, ""));
                let s = d.screen();
                let Some(p) = s.project else {
                    println!("peer: ask: no project");
                    continue;
                };
                let host = d.shared().read(|l| l.entry(&ProjectId::new(p.id.as_str())).map(|e| e.host.clone()));
                let r = rt.block_on(d.net().can(
                    d.shared(),
                    &ProjectId::new(p.id.as_str()),
                    perm,
                    host.as_ref(),
                    Some(stream).filter(|s| !s.is_empty()),
                    true,
                    now_ms(),
                ));
                match r {
                    Ok(e) => println!("peer: can {perm} {stream}: {:?}", e.decision),
                    Err(e) => println!("peer: can {perm} {stream}: error {e}"),
                }
            }
            "dm" => {
                let s = d.screen();
                match s.contacts.iter().find(|c| c.state == "trusted") {
                    Some(c) => println!("peer: dm {:?}", rt.block_on(d.send_text(&c.user, arg))),
                    None => println!("peer: dm: no trusted contact"),
                }
            }
            "accept" => {
                let s = d.screen();
                match s.contacts.iter().find(|c| c.state == "request") {
                    Some(c) => {
                        d.accept_request(&c.user);
                        println!("peer: accept {}", c.user);
                    }
                    None => println!("peer: accept: no request"),
                }
            }
            "open" => {
                let s = d.screen();
                if let Some(c) = s.contacts.first() {
                    d.open_conversation(Some(&c.user));
                }
            }
            "create" => println!("peer: create {:?}", d.create(arg)),
            "link" => println!("peer: link {}", d.new_link(collab_core::driver::LinkKind::Editor).unwrap_or_else(|e| e)),
            "approve" => {
                for p in d.screen().project.map(|p| p.pending).unwrap_or_default() {
                    d.decide(&p.user, true);
                    println!("peer: approved {}", p.name);
                }
            }
            "answer" => println!(
                "peer: answer {:?}",
                rt.block_on(d.answer(0, if arg == "no" { collab_core::driver::Answer::No } else { collab_core::driver::Answer::Always }))
            ),
            "say" => println!("peer: say {:?}", rt.block_on(d.say_chat(arg))),
            "unmute" => d.set_mic_muted(false),
            "mute" => d.set_mic_muted(true),
            "screen" => {
                let s = d.screen();
                println!("peer: projects {:?}", s.projects.iter().map(|p| (&p.title, &p.role)).collect::<Vec<_>>());
                println!("peer: contacts {:?}", s.contacts.iter().map(|c| (&c.name, &c.state, &c.presence)).collect::<Vec<_>>());
                if let Some(c) = &s.conversation {
                    println!("peer: conversation {:?}", c.lines.iter().map(|l| (l.mine, &l.text, &l.delivery)).collect::<Vec<_>>());
                }
                if let Some(p) = &s.project {
                    println!("peer: project {} {} talk {} sent {}", p.title, p.role, p.talk.state, p.talk.sent);
                    for t in &p.talk.people {
                        println!("peer: hears {} {}", t.name, t.state);
                    }
                    println!("peer: grants {:?}", p.grants.iter().map(|g| &g.line).collect::<Vec<_>>());
                }
                let r = lock(&rtts).clone();
                if !r.is_empty() {
                    let mut v = r.clone();
                    v.sort();
                    println!("peer: rtt n {} min {} median {} max {} ms", v.len(), v[0], v[v.len() / 2], v[v.len() - 1]);
                }
            }
            "quit" => break,
            "" => {}
            other => println!("peer: unknown command {other}"),
        }
    }
    Ok(())
}
