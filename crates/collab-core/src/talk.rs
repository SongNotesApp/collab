//! Talkback (C6): this app captures your mic and plays everyone else's, on a bus of its own.
//!
//! * Your mic starts muted on every start and every project change; [`TalkLink::switch`] is the
//!   switch (mute, push to talk). A host mute (`mic.manage`), a mute for everyone, a kick or a
//!   missing `mic.talk` force it off.
//! * Your voice is one mono 48 kHz raw PCM stream ([`talk::stream_id`], stable for you and the
//!   project), marked with the `kind=talkback` parameter, served to members of the project only.
//! * Voices you hear play on the talkback bus with a volume and a mute per person and a mute for
//!   all ([`TalkLink::bus`]). The bus is not a music bus: nothing here reaches a take. A recorder
//!   that subscribes to a talkback stream has to ask for `mic.record` with the speaker's consent.
//! * [`TalkLink::tick`] keeps the room in step: it announces your voice to the host (or the room,
//!   if you host), reads who is talking and who is muted, and subscribes to the voices you may hear.
//! * Stage apps ask "is someone talking?" on the local channel to duck their music.
//!
//! Device handles are not `Send`, so [`Talkback`] holds them on the window's thread; the work runs in
//! the shared [`TalkLink`].
use crate::net::{JoinError, Net, hint_into};
use crate::shared::Shared;
use crossbeam_queue::ArrayQueue;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use weirdnet_audio_engine::talkback::{MicGate, MicSwitch, TalkbackControl, talkback_bus};
use weirdnet_audio_engine::{AudioSink, AudioSource, SinkConfig, SinkHandle};
use weirdnet_audio_stream::net::{Server as StreamServer, Subscriber, serve};
use weirdnet_audio_stream::{Hub, Publisher, StreamEvent, StreamId, StreamInfo, SubscribeOptions};
use weirdnet_net::{Multiaddr, Node, PeerId};
use weirdnet_service::Client;
use weirdnet_service::net::NetDialer;
use weirdnet_songnotes::service::{Req, Resp, client};
use weirdnet_songnotes::talk::{self, SAMPLE_RATE, TalkState};
use weirdnet_songnotes::{ProjectId, UserId};

/// Samples per talkback frame (10 ms).
pub const FRAME: usize = 480;
/// The jitter buffer before a voice starts playing (and again after it ran dry).
pub const JITTER_MS: u32 = 60;
/// The mic gate threshold.
pub const GATE_DB: f32 = -50.0;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A linear resampler for one mono signal.
#[derive(Clone, Debug)]
pub struct Resampler {
    step: f64,
    pos: f64,
    last: f32,
}

impl Resampler {
    /// From `from` Hz to `to` Hz.
    pub fn new(from: u32, to: u32) -> Self {
        Resampler { step: from as f64 / to.max(1) as f64, pos: 0.0, last: 0.0 }
    }

    /// Resample `input`, appending to `out`.
    pub fn run(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if (self.step - 1.0).abs() < 1e-9 {
            out.extend_from_slice(input);
            return;
        }
        // positions are relative to `last` (index -1) then input[0..]
        let at = |i: isize, last: f32| if i < 0 { last } else { input[i as usize] };
        while self.pos < input.len() as f64 - 1.0 + 1.0 {
            let i = self.pos.floor() as isize - 1;
            let f = (self.pos - self.pos.floor()) as f32;
            let (a, b) = (at(i, self.last), at(i + 1, self.last));
            out.push(a + (b - a) * f);
            self.pos += self.step;
        }
        self.pos -= input.len() as f64;
        if let Some(&l) = input.last() {
            self.last = l;
        }
    }
}

/// A capture "device" that plays a sound in a loop in real time, 10 ms at a time: a WAV file, or a
/// test voice (a 300 Hz tone, 0.8 s on and 0.4 s off). For tests and headless runs
/// (`COLLAB_MIC=tone` or `COLLAB_MIC=file:PATH`), so what is sent is known.
pub struct LoopSource {
    samples: Vec<f32>,
    rate: u32,
}

impl LoopSource {
    /// The test voice at 48 kHz.
    pub fn tone() -> Self {
        let samples = (0..(SAMPLE_RATE as usize * 6 / 5))
            .map(|i| if i < SAMPLE_RATE as usize * 4 / 5 { 0.3 * (i as f32 * 300.0 / SAMPLE_RATE as f32 * std::f32::consts::TAU).sin() } else { 0.0 })
            .collect();
        LoopSource { samples, rate: SAMPLE_RATE }
    }

    /// A WAV file (mixed to mono).
    pub fn wav(path: &std::path::Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let pcm = weirdnet_media::pcm::decode_wav(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let ch = usize::from(pcm.channels.max(1));
        let samples: Vec<f32> = pcm.samples.chunks(ch).map(|f| f.iter().map(|s| *s as f32 / 32768.0).sum::<f32>() / ch as f32).collect();
        if samples.is_empty() {
            return Err(format!("{}: no audio", path.display()));
        }
        Ok(LoopSource { samples, rate: pcm.sample_rate })
    }
}

impl AudioSource for LoopSource {
    fn default_config(&self) -> Result<SinkConfig, weirdnet_audio_engine::SinkError> {
        Ok(SinkConfig::new(self.rate, 1))
    }

    fn start(&mut self, config: SinkConfig, mut capture: weirdnet_audio_engine::CaptureFn) -> Result<SinkHandle, weirdnet_audio_engine::SinkError> {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (samples, flag) = (self.samples.clone(), stop.clone());
        let block = (config.sample_rate / 100) as usize;
        std::thread::Builder::new()
            .name("collab-loop-mic".into())
            .spawn(move || {
                let (mut at, mut buf) = (0usize, vec![0f32; block]);
                let start = std::time::Instant::now();
                let mut n = 0u64;
                while !flag.load(Ordering::Relaxed) {
                    for s in buf.iter_mut() {
                        *s = samples[at];
                        at = (at + 1) % samples.len();
                    }
                    capture(&buf);
                    n += 1;
                    let due = start + std::time::Duration::from_millis(n * 10);
                    if let Some(d) = due.checked_duration_since(std::time::Instant::now()) {
                        std::thread::sleep(d);
                    }
                }
            })
            .map_err(|e| weirdnet_audio_engine::SinkError::Backend(e.to_string()))?;
        struct Stop(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for Stop {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        Ok(SinkHandle::new(config, "loop", weirdnet_audio_engine::SinkStats::default(), Box::new(Stop(stop))))
    }
}

type EchoSlot = Arc<Mutex<Option<weirdnet_audio_engine::CaptureFn>>>;

/// The capture half of [`echo_pair`].
pub struct EchoSource(EchoSlot);

/// The output half of [`echo_pair`].
pub struct EchoSink(EchoSlot);

/// A pair of test "devices" that play back what you hear: the output renders 10 ms at a time in
/// real time and hands each block straight to the capture side, so others hear their own voice
/// come back. For measuring the talkback round trip on a device with no audio (an emulator):
/// `COLLAB_MIC=echo`, or the phone app's echo mic.
pub fn echo_pair() -> (EchoSource, EchoSink) {
    let slot: EchoSlot = Arc::new(Mutex::new(None));
    (EchoSource(slot.clone()), EchoSink(slot))
}

impl AudioSource for EchoSource {
    fn default_config(&self) -> Result<SinkConfig, weirdnet_audio_engine::SinkError> {
        Ok(SinkConfig::new(SAMPLE_RATE, 1))
    }

    fn start(&mut self, config: SinkConfig, capture: weirdnet_audio_engine::CaptureFn) -> Result<SinkHandle, weirdnet_audio_engine::SinkError> {
        *lock(&self.0) = Some(capture);
        struct Clear(EchoSlot);
        impl Drop for Clear {
            fn drop(&mut self) {
                *lock(&self.0) = None;
            }
        }
        Ok(SinkHandle::new(config, "echo", weirdnet_audio_engine::SinkStats::default(), Box::new(Clear(self.0.clone()))))
    }
}

impl AudioSink for EchoSink {
    fn default_config(&self) -> Result<SinkConfig, weirdnet_audio_engine::SinkError> {
        Ok(SinkConfig::new(SAMPLE_RATE, 1))
    }

    fn start(&mut self, config: SinkConfig, mut render: weirdnet_audio_engine::RenderFn) -> Result<SinkHandle, weirdnet_audio_engine::SinkError> {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (slot, flag) = (self.0.clone(), stop.clone());
        let ch = usize::from(config.channels.max(1));
        let block = (config.sample_rate / 100) as usize;
        std::thread::Builder::new()
            .name("collab-echo".into())
            .spawn(move || {
                let (mut buf, mut mono) = (vec![0f32; block * ch], vec![0f32; block]);
                let start = std::time::Instant::now();
                let mut n = 0u64;
                while !flag.load(Ordering::Relaxed) {
                    render(&mut buf);
                    for (m, f) in mono.iter_mut().zip(buf.chunks(ch)) {
                        *m = f.iter().sum::<f32>() / ch as f32;
                    }
                    if let Some(c) = lock(&slot).as_mut() {
                        c(&mono);
                    }
                    n += 1;
                    let due = start + std::time::Duration::from_millis(n * 10);
                    if let Some(d) = due.checked_duration_since(std::time::Instant::now()) {
                        std::thread::sleep(d);
                    }
                }
            })
            .map_err(|e| weirdnet_audio_engine::SinkError::Backend(e.to_string()))?;
        struct Stop(Arc<std::sync::atomic::AtomicBool>);
        impl Drop for Stop {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        Ok(SinkHandle::new(config, "echo", weirdnet_audio_engine::SinkStats::default(), Box::new(Stop(stop))))
    }
}

/// What the talkback panel shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TalkView {
    /// The project talkback follows.
    pub project: Option<ProjectId>,
    /// The room as last read.
    pub state: Option<TalkState>,
    /// You may talk (`mic.talk`).
    pub can_talk: bool,
    /// The last error, as a short code.
    pub error: Option<String>,
    /// Voice frames sent.
    pub sent: u64,
}

struct Sub {
    stream: String,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Sub {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
struct Inner {
    project: Option<ProjectId>,
    publisher: Option<Publisher>,
    subs: HashMap<UserId, Sub>,
    state: Option<TalkState>,
    can_talk: bool,
    error: Option<String>,
}

/// The talkback work, shared with the network runtime.
pub struct TalkLink {
    node: Arc<Node<String, String>>,
    dialer: Arc<NetDialer<String, String>>,
    client: Client,
    shared: Arc<Shared>,
    me: UserId,
    switch: MicSwitch,
    bus: TalkbackControl,
    out_rate: u32,
    hub: Arc<Hub>,
    inner: Mutex<Inner>,
    prefs: Mutex<HashMap<UserId, f32>>,
    sent: AtomicU64,
    _server: Mutex<Option<StreamServer>>,
    _sender: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

/// Talkback with its devices. Dropping it stops capture, playback and the voice stream.
pub struct Talkback {
    link: Arc<TalkLink>,
    mic: Option<SinkHandle>,
    out: Option<SinkHandle>,
    mic_error: Option<String>,
}

impl Drop for Talkback {
    fn drop(&mut self) {
        self.link.shared.set_talk_probe(None);
        if let Some(t) = lock(&self.link._sender).take() {
            t.abort();
        }
        lock(&self.link.inner).subs.clear();
    }
}

impl Talkback {
    /// Start talkback on `net`'s node with a capture device and an output device (either may be
    /// missing: no mic means listen only; no output means nothing is played). Call inside the
    /// network runtime.
    pub fn start(net: &Net, shared: Arc<Shared>, mic: Option<Box<dyn AudioSource>>, out: Option<Box<dyn AudioSink>>) -> Result<Talkback, String> {
        let (out_cfg, out_handle, bus) = match out {
            Some(mut sink) => {
                let cfg = sink.default_config().map_err(|e| e.to_string())?;
                let (bus, audio) = talkback_bus(cfg, (cfg.sample_rate * JITTER_MS / 1000) as usize);
                let h = sink.start(cfg, audio.into_render()).map_err(|e| e.to_string())?;
                (cfg, Some(h), bus)
            }
            None => {
                let cfg = SinkConfig::new(SAMPLE_RATE, 1);
                (cfg, None, talkback_bus(cfg, (SAMPLE_RATE * JITTER_MS / 1000) as usize).0)
            }
        };
        let switch = MicSwitch::new();
        let voice = Arc::new(ArrayQueue::<f32>::new(SAMPLE_RATE as usize));
        let mut mic_error = None;
        let (mic_handle, mic_rate) = match mic {
            Some(mut src) => 'mic: {
                let cfg = match src.default_config() {
                    Ok(c) => c,
                    Err(e) => {
                        mic_error = Some(e.to_string());
                        break 'mic (None, SAMPLE_RATE);
                    }
                };
                let ch = usize::from(cfg.channels.max(1));
                let (sw, q) = (switch.clone(), voice.clone());
                let mut gate = MicGate::new(GATE_DB, u64::from(cfg.sample_rate) / 4);
                let mut scratch = vec![0f32; 8192];
                let capture = Box::new(move |block: &[f32]| {
                    if !sw.live() {
                        return;
                    }
                    for chunk in block.chunks(scratch.len() * ch) {
                        let n = chunk.len() / ch;
                        for (i, frame) in chunk.chunks_exact(ch).enumerate() {
                            scratch[i] = frame.iter().sum::<f32>() / ch as f32;
                        }
                        gate.process(&mut scratch[..n], 1);
                        for &s in &scratch[..n] {
                            let _ = q.force_push(s);
                        }
                    }
                });
                match src.start(cfg, capture) {
                    Ok(h) => (Some(h), cfg.sample_rate),
                    Err(e) => {
                        mic_error = Some(e.to_string());
                        (None, SAMPLE_RATE)
                    }
                }
            }
            None => (None, SAMPLE_RATE),
        };
        let hub = Arc::new(Hub::new());
        let link = Arc::new(TalkLink {
            node: net.node.clone(),
            dialer: net.dialer.clone(),
            client: net.client.clone(),
            me: net.me(),
            shared: shared.clone(),
            switch,
            bus,
            out_rate: out_cfg.sample_rate,
            hub: hub.clone(),
            inner: Mutex::default(),
            sent: AtomicU64::new(0),
            prefs: Mutex::default(),
            _server: Mutex::new(None),
            _sender: Mutex::new(None),
        });
        let auth_link = Arc::downgrade(&link);
        let server = serve(
            &net.node,
            hub,
            Arc::new(move |peer: &PeerId, stream: &StreamId| auth_link.upgrade().ok_or("closed".to_string())?.authorize(peer, stream)),
        )
        .map_err(|e| e.to_string())?;
        *lock(&link._server) = Some(server);
        let sender = tokio::spawn(send_voice(Arc::downgrade(&link), voice, mic_rate));
        *lock(&link._sender) = Some(sender);
        let probe = Arc::downgrade(&link);
        shared.set_talk_probe(Some(Arc::new(move |p: &ProjectId| probe.upgrade().is_some_and(|l| l.talking(p)))));
        Ok(Talkback { link, mic: mic_handle, out: out_handle, mic_error })
    }

    /// The shared part, for the runtime and the window.
    pub fn link(&self) -> &Arc<TalkLink> {
        &self.link
    }

    /// The capture device's description, if a mic runs.
    pub fn mic_device(&self) -> Option<String> {
        self.mic.as_ref().map(|h| h.description().to_string())
    }

    /// Why the mic did not open (you listen only).
    pub fn mic_error(&self) -> Option<&str> {
        self.mic_error.as_deref()
    }

    /// The output device's description, if one plays.
    pub fn out_device(&self) -> Option<String> {
        self.out.as_ref().map(|h| h.description().to_string())
    }
}

async fn send_voice(link: std::sync::Weak<TalkLink>, voice: Arc<ArrayQueue<f32>>, mic_rate: u32) {
    let mut rs = Resampler::new(mic_rate, SAMPLE_RATE);
    let (mut raw, mut pending) = (Vec::new(), Vec::<f32>::new());
    let (mut seq, mut pts) = (0u64, 0u64);
    let mut tick = tokio::time::interval(std::time::Duration::from_millis(10));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        let Some(link) = link.upgrade() else { return };
        raw.clear();
        while let Some(s) = voice.pop() {
            raw.push(s);
        }
        rs.run(&raw, &mut pending);
        let publisher = lock(&link.inner).publisher.clone();
        let Some(p) = publisher else {
            pending.clear();
            continue;
        };
        while pending.len() >= FRAME {
            let frame: Vec<f32> = pending.drain(..FRAME).collect();
            if p.send(weirdnet_audio_stream::Frame::pcm_f32(seq, pts, 1, &frame)).is_ok() {
                link.sent.fetch_add(1, Ordering::Relaxed);
            }
            seq += 1;
            pts += FRAME as u64;
        }
    }
}

impl TalkLink {
    /// Your mic switch (starts muted).
    pub fn switch(&self) -> &MicSwitch {
        &self.switch
    }

    /// The bus you hear: a volume and a mute per person (by user id), a mute for all.
    pub fn bus(&self) -> &TalkbackControl {
        &self.bus
    }

    /// Whether someone is audible now in `project`.
    pub fn talking(&self, project: &ProjectId) -> bool {
        lock(&self.inner).project.as_ref() == Some(project) && self.bus.active()
    }

    /// What the panel shows.
    pub fn view(&self) -> TalkView {
        let i = lock(&self.inner);
        TalkView {
            project: i.project.clone(),
            state: i.state.clone(),
            can_talk: i.can_talk,
            error: i.error.clone(),
            sent: self.sent.load(Ordering::Relaxed),
        }
    }

    fn authorize(&self, peer: &PeerId, stream: &StreamId) -> Result<(), String> {
        let project = lock(&self.inner).project.clone().ok_or("no talkback")?;
        if stream.as_str() != talk::stream_id(&project, &self.me) {
            return Err("unknown stream".into());
        }
        let user = UserId::parse(&peer.to_string()).map_err(|_| "unknown peer".to_string())?;
        let member = if self.shared.read(|l| l.hosted(&project).is_some()) {
            matches!(self.shared.read(|l| l.status_of(&project, &user)), Ok(crate::Standing::Member(_)))
        } else {
            self.shared.view(&project).is_some_and(|v| v.person(&user).is_some())
        };
        // the host gives the room (with the stream's address) only to people with mic.listen
        if member { Ok(()) } else { Err("not a member".into()) }
    }

    /// Follow `project` (or none). Changing project mutes your mic and drops every voice.
    pub fn follow(&self, project: Option<ProjectId>) {
        let mut i = lock(&self.inner);
        if i.project == project {
            return;
        }
        if let Some(p) = i.publisher.take() {
            p.finish();
            self.hub.remove(&p.info().id);
        }
        for (u, _) in i.subs.drain() {
            self.bus.remove(u.as_str());
        }
        i.project = project;
        i.state = None;
        i.can_talk = false;
        i.error = None;
        self.switch.set_muted(true);
        self.switch.set_forced_mute(true);
    }

    /// One round: announce your voice, read the room, follow the voices. Call every second or so.
    pub async fn tick(&self, now: i64) {
        let Some(project) = lock(&self.inner).project.clone() else { return };
        let stream = talk::stream_id(&project, &self.me);
        let live = self.switch.live() || (!self.switch.muted() && self.switch.push_to_talk());
        let addrs: Vec<String> = self.node.reachable_addrs().into_iter().filter(|a| !a.contains("p2p-circuit")).collect();
        let peer = self.node.peer_id().to_string();
        let hosted = self.shared.read(|l| l.hosted(&project).is_some());
        let (state, can_talk, error) = if hosted {
            self.shared.talk_room(&project, |r| r.announce(&self.me, &peer, &addrs, &stream, live, now));
            match self.shared.talk_state(&project, now) {
                Ok(s) => (Some(s), true, None),
                Err(e) => (None, false, Some(crate::net::code_for(&e).to_string())),
            }
        } else {
            match self.ask_host(&project, &peer, &addrs, &stream, live).await {
                Ok((s, can)) => (Some(s), can, None),
                Err(code) => (None, false, Some(code)),
            }
        };
        let mut i = lock(&self.inner);
        if i.project.as_ref() != Some(&project) {
            return;
        }
        i.can_talk = can_talk;
        i.error = error;
        if can_talk && i.publisher.is_none() {
            let mut info = StreamInfo::pcm_f32(&stream, "Talkback", SAMPLE_RATE, 1);
            info.params.push(talk::talkback_param());
            let p = Publisher::new(info);
            self.hub.publish(&p);
            i.publisher = Some(p);
        }
        let forced = state.as_ref().is_none_or(|s| s.forced_mute(&self.me)) || !can_talk;
        self.switch.set_forced_mute(forced);
        let audible: Vec<talk::Speaker> = state.as_ref().map(|s| s.audible(&self.me).into_iter().cloned().collect()).unwrap_or_default();
        let keep: Vec<UserId> = audible.iter().map(|s| s.user.clone()).collect();
        let gone: Vec<UserId> = i.subs.keys().filter(|u| !keep.contains(u)).cloned().collect();
        for u in gone {
            i.subs.remove(&u);
            self.bus.remove(u.as_str());
        }
        for s in audible {
            let stale = i.subs.get(&s.user).is_none_or(|x| x.stream != s.stream || x.task.is_finished());
            if stale {
                let task = tokio::spawn(listen(self.node.clone(), self.bus_input(&s.user), s.clone(), self.out_rate));
                i.subs.insert(s.user.clone(), Sub { stream: s.stream.clone(), task });
            }
        }
        i.state = state;
    }

    fn bus_input(&self, user: &UserId) -> Option<weirdnet_audio_engine::talkback::SpeakerInput> {
        let input = self.bus.add(user.as_str());
        if let Some(g) = lock(&self.prefs).get(user).copied() {
            self.bus.set_gain(user.as_str(), g);
            self.bus.set_muted(user.as_str(), g == 0.0);
        }
        input
    }

    /// How loud you hear `user` (0 is muted for you, 1 as sent, up to 2); kept when their voice
    /// comes and goes.
    pub fn set_volume(&self, user: &UserId, gain: f32) {
        let g = gain.clamp(0.0, 2.0);
        lock(&self.prefs).insert(user.clone(), g);
        self.bus.set_gain(user.as_str(), g);
        self.bus.set_muted(user.as_str(), g == 0.0);
    }

    /// The volume you set for `user` (1 if none).
    pub fn volume(&self, user: &UserId) -> f32 {
        lock(&self.prefs).get(user).copied().unwrap_or(1.0)
    }

    async fn ask_host(&self, project: &ProjectId, peer: &str, addrs: &[String], stream: &str, live: bool) -> Result<(TalkState, bool), String> {
        let host = self.shared.read(|l| l.entry(project).map(|e| e.host.clone())).ok_or("unknown-project")?;
        let host_addrs = self.shared.read(|l| l.addrs_of(&host));
        hint_into(&self.dialer, &host, &host_addrs);
        let s = client::open(&self.client, &host).await.map_err(|e| JoinError::from(e).code())?;
        let mic = Req::Mic { project: project.clone(), peer: peer.into(), addrs: addrs.to_vec(), stream: stream.into(), live };
        match s.call(&mic).await {
            Ok(Resp::Talk(st)) => return Ok((*st, true)),
            Ok(_) => return Err("unexpected".into()),
            Err(e) => {
                let code = JoinError::from(e).code();
                if code != "not-allowed" {
                    return Err(code);
                }
            }
        }
        match s.call(&Req::Talk { project: project.clone() }).await {
            Ok(Resp::Talk(st)) => Ok((*st, false)),
            Ok(_) => Err("unexpected".into()),
            Err(e) => Err(JoinError::from(e).code()),
        }
    }

    /// Mute or unmute `user` (`None`: everyone but the host) for the whole room. Needs `mic.manage`.
    pub async fn mute_mic(&self, project: &ProjectId, user: Option<UserId>, muted: bool, now: i64) -> Result<(), String> {
        if self.shared.read(|l| l.hosted(project).is_some()) {
            self.shared.talk_room(project, |r| match &user {
                Some(u) => r.mute(u, muted),
                None => r.mute_all(muted),
            });
            let st = self.shared.talk_state(project, now).map_err(|e| crate::net::code_for(&e).to_string())?;
            lock(&self.inner).state = Some(st);
            return Ok(());
        }
        let host = self.shared.read(|l| l.entry(project).map(|e| e.host.clone())).ok_or("unknown-project")?;
        let s = client::open(&self.client, &host).await.map_err(|e| JoinError::from(e).code())?;
        match s.call(&Req::MuteMic { project: project.clone(), user, muted }).await {
            Ok(Resp::Talk(st)) => {
                lock(&self.inner).state = Some(*st);
                Ok(())
            }
            Ok(_) => Err("unexpected".into()),
            Err(e) => Err(JoinError::from(e).code()),
        }
    }
}

async fn listen(node: Arc<Node<String, String>>, input: Option<weirdnet_audio_engine::talkback::SpeakerInput>, s: talk::Speaker, out_rate: u32) {
    let Some(input) = input else { return };
    let Ok(peer) = s.peer.parse::<PeerId>() else { return };
    let addrs: Vec<Multiaddr> = s.addrs.iter().filter_map(|a| a.parse().ok()).collect();
    let Ok(mut sub) = Subscriber::connect(&node, peer, &addrs, &StreamId::new(&s.stream), SubscribeOptions::default()).await else {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        return;
    };
    if !talk::is_talkback(&sub.info().params) {
        return;
    }
    let mut rs = Resampler::new(SAMPLE_RATE, out_rate);
    let mut out = Vec::new();
    while let Some(ev) = sub.next().await {
        match ev {
            StreamEvent::Frame(f) => {
                out.clear();
                rs.run(&f.f32_samples(), &mut out);
                input.push(&out);
            }
            StreamEvent::Ended => return,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resampler_keeps_the_rate_and_the_shape() {
        let mut r = Resampler::new(44_100, 48_000);
        let input: Vec<f32> = (0..44_100).map(|i| (i as f32 / 44_100.0 * 440.0 * std::f32::consts::TAU).sin()).collect();
        let mut out = Vec::new();
        for c in input.chunks(441) {
            r.run(c, &mut out);
        }
        assert!((out.len() as i64 - 48_000).abs() <= 2, "{}", out.len());
        let same = Resampler::new(48_000, 48_000);
        let mut o2 = Vec::new();
        same.clone().run(&[0.5; 10], &mut o2);
        assert_eq!(o2, vec![0.5; 10]);
    }
}
