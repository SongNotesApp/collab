//! SongNotes collab, desktop. `collab [LINK]`: with a `weirdnet-songnotes://` link the window
//! opens with it ready to join (or open). `--version` and `--help` print and exit.
//!
//! Environment: `COLLAB_HOME` is the folder for the identity and the library (default
//! `$XDG_DATA_HOME/songnotes/collab`); `COLLAB_LISTEN` is a comma-separated list of listen
//! addresses (default all interfaces, TCP and QUIC, any port); `COLLAB_DISCOVERY=off` turns peer
//! discovery off; `COLLAB_LINK_ADDRS=1` puts this node's direct addresses in links it makes;
//! `COLLAB_NAME` is the name your contact link suggests; `COLLAB_PRESENCE=PEER_ID@ADDR` is a
//! presence directory to publish to and list who is online from; `COLLAB_LOG` prints what
//! happens; `COLLAB_EXIT_AFTER_MS` quits (for scripts); `SONGNOTES_REGISTRY` is the folder this
//! app lists itself in for stage apps on this machine (default
//! `$XDG_RUNTIME_DIR/songnotes/instances`). Talkback: `COLLAB_AUDIO` is `pipewire`, `none`, `off` (no talkback) or unset
//! (the default device) for what you hear; `COLLAB_MIC` is `off`, `tone` (a test voice), `file:PATH`
//! (a WAV in a loop) or unset (the default capture device, on the `COLLAB_AUDIO` host).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod caret;
mod x11_chromeless;

use collab_core::{Identity, Library, Net, Shared};
use collab_desktop::{paths, window::tiling_detected};
use gpui::{App, Bounds, Focusable, WindowBounds, WindowDecorations, WindowOptions, prelude::*, px, size};
use std::sync::Arc;
use std::time::Duration;
use weirdnet_net::{DiscoveryMode, NodeConfig};

const USAGE: &str = "usage: collab [weirdnet-songnotes://LINK]\n  --version and --help print and exit";

fn config() -> Result<NodeConfig, String> {
    let listen = std::env::var("COLLAB_LISTEN").unwrap_or_else(|_| "/ip4/0.0.0.0/tcp/0,/ip4/0.0.0.0/udp/0/quic-v1".into());
    let listen =
        listen.split(',').filter(|s| !s.is_empty()).map(|s| s.parse().map_err(|e| format!("COLLAB_LISTEN {s}: {e}"))).collect::<Result<_, _>>()?;
    let discovery = DiscoveryMode::from_enabled(std::env::var("COLLAB_DISCOVERY").map(|v| v != "off").unwrap_or(true));
    Ok(NodeConfig {
        listen,
        discovery,
        label: "songnotes-collab".into(),
        version: format!("songnotes-collab/{}", env!("CARGO_PKG_VERSION")),
        ..Default::default()
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let link = match args.as_slice() {
        [] => None,
        [f] if f == "--version" || f == "-V" => {
            println!("collab {}", collab_desktop::version::LONG);
            return Ok(());
        }
        [f] if f == "--help" || f == "-h" => {
            println!("collab {}\n{USAGE}", collab_desktop::version::LONG);
            return Ok(());
        }
        [l] if l.starts_with("weirdnet-songnotes://") => Some(l.clone()),
        _ => return Err(USAGE.into()),
    };
    let home = paths::home(|k| std::env::var(k).ok()).ok_or("no home folder: set COLLAB_HOME")?;
    let identity = Identity::load_or_create(&paths::identity(&home))?;
    let library_path = paths::library(&home);
    let library = Library::load(identity.key().clone(), &library_path)?;
    let contacts_path = paths::contacts(&home);
    let contacts = Arc::new(collab_core::social::load_contacts(identity.key(), &contacts_path)?);
    let shared = Arc::new(Shared::with_contacts(library, contacts));
    let name = std::env::var("COLLAB_NAME")
        .ok()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("SongNotes {}", collab_desktop::text::short_id(&weirdnet_songnotes::UserId::of_keypair(identity.key()))));
    let directory = match std::env::var("COLLAB_PRESENCE") {
        Ok(s) if !s.is_empty() => Some(collab_core::Directory::parse(&s).ok_or("COLLAB_PRESENCE: expected PEER_ID@ADDR")?),
        _ => None,
    };
    // the local registry stage apps find this app through (`SONGNOTES_REGISTRY` overrides)
    let registry = match weirdnet_songnotes::local::Registry::open(&weirdnet_songnotes::local::Registry::default_dir()) {
        Ok(r) => Some(r),
        Err(e) => {
            eprintln!("collab: no local registry, stage apps will not find this app: {e}");
            None
        }
    };
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().thread_name("collab-net").build()?;
    let net = {
        let _guard = rt.enter();
        Arc::new(Net::start_with(identity.key().clone(), config()?, shared.clone(), registry.clone())?)
    };
    let log = std::env::var_os("COLLAB_LOG").is_some();
    if log {
        println!("collab: you are {}", net.me());
    }
    if let Some(ms) = std::env::var("COLLAB_EXIT_AFTER_MS").ok().and_then(|s| s.parse::<u64>().ok()) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            println!("exit after {ms} ms");
            std::process::exit(0);
        });
    }
    let talk = if std::env::var("COLLAB_AUDIO").is_ok_and(|v| v == "off") {
        Err("off (COLLAB_AUDIO=off)".to_string())
    } else {
        let _guard = rt.enter();
        talk_devices().and_then(|(mic, out)| collab_core::talk::Talkback::start(&net, shared.clone(), mic, out))
    };
    let talk = match talk {
        Ok(t) => {
            if log {
                println!("talkback: mic {}, output {}", t.mic_device().unwrap_or("none".into()), t.out_device().unwrap_or("none".into()));
            }
            Some(t)
        }
        Err(e) => {
            eprintln!("collab: no talkback: {e}");
            None
        }
    };
    let tiling = tiling_detected(|k| std::env::var(k).ok());
    let parts = app::Parts { shared, net, rt: rt.handle().clone(), library_path, contacts_path, name, directory, log, tiling, link, registry, talk };
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1000.0), px(700.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: window_titlebar(),
            window_decorations: Some(WindowDecorations::Client),
            window_min_size: Some(size(px(720.0), px(480.0))),
            app_id: Some("org.songnotes.collab".into()),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| app::Collab::new(parts, cx));
            window.set_window_title("SongNotes collab");
            window.focus(&view.focus_handle(cx), cx);
            view.update(cx, |v, cx| v.start(cx));
            view
        })
        .expect("open window");
        cx.activate(true);
        println!("window opened");
    });
    drop(rt);
    Ok(())
}

type TalkDevices = (Option<Box<dyn weirdnet_audio_engine::AudioSource>>, Option<Box<dyn weirdnet_audio_engine::AudioSink>>);

/// The talkback devices from `COLLAB_AUDIO` and `COLLAB_MIC`. A mic that cannot open leaves you
/// listening only.
fn talk_devices() -> Result<TalkDevices, String> {
    use weirdnet_audio_engine::{CpalSink, CpalSource};
    let host = std::env::var("COLLAB_AUDIO").unwrap_or_default();
    let out: Option<Box<dyn weirdnet_audio_engine::AudioSink>> = match host.as_str() {
        "none" => None,
        #[cfg(target_os = "linux")]
        "pipewire" => Some(Box::new(CpalSink::pipewire().map_err(|e| e.to_string())?)),
        _ => Some(Box::new(CpalSink::new())),
    };
    let mic: Option<Box<dyn weirdnet_audio_engine::AudioSource>> = match std::env::var("COLLAB_MIC").unwrap_or_default().as_str() {
        "off" => None,
        "tone" => Some(Box::new(collab_core::talk::LoopSource::tone())),
        f if f.starts_with("file:") => Some(Box::new(collab_core::talk::LoopSource::wav(std::path::Path::new(&f[5..]))?)),
        _ if host == "none" => None,
        #[cfg(target_os = "linux")]
        _ if host == "pipewire" => match CpalSource::pipewire() {
            Ok(s) => Some(Box::new(s)),
            Err(e) => {
                eprintln!("collab: no mic: {e}");
                None
            }
        },
        _ => Some(Box::new(CpalSource::new())),
    };
    Ok((mic, out))
}

/// No system title bar: the app draws its own. On macOS the window keeps its native buttons, so they are moved off screen and the
/// app's buttons (top left, the traditional order) take their place.
fn window_titlebar() -> Option<gpui::TitlebarOptions> {
    #[cfg(target_os = "macos")]
    {
        Some(gpui::TitlebarOptions {
            title: None,
            appears_transparent: true,
            traffic_light_position: Some(gpui::point(gpui::px(-100.0), gpui::px(-100.0))),
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}
