//! A stand-in stage app for scripts: joins with a link using only the weirdnet-songnotes
//! client, then asks every half second whether it may record `OWNER`'s `STREAM`, printing each
//! new answer and its first reason.
//!
//! `cargo run -p collab-core --example stage -- LINK OWNER STREAM [SECONDS]`
use std::sync::Arc;
use std::time::{Duration, Instant};
use weirdnet_net::{DiscoveryMode, Handler, Keypair, Node, NodeConfig, PeerId, WEIRDNET};
use weirdnet_service::Client;
use weirdnet_service::net::NetDialer;
use weirdnet_songnotes::perm::STREAM_RECORD;
use weirdnet_songnotes::service::{client, decision_word, why_lines};
use weirdnet_songnotes::{Activity, JoinLink, UserId};

struct Quiet;
impl Handler<String, String> for Quiet {
    fn request(&self, _: &PeerId, q: String) -> String {
        q
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [link, owner, stream, rest @ ..] = a.as_slice() else { return Err("usage: stage LINK OWNER STREAM [SECONDS]".into()) };
    let secs: u64 = rest.first().and_then(|s| s.parse().ok()).unwrap_or(120);
    let link: JoinLink = link.parse()?;
    let owner = UserId::parse(owner)?;
    let host = link.host.clone().ok_or("the link names no host")?;
    let key = Keypair::generate_ed25519();
    println!("stage: you are {}", UserId::of_keypair(&key));
    let cfg = NodeConfig { listen: vec!["/ip4/127.0.0.1/tcp/0".parse()?], discovery: DiscoveryMode::Disabled, ..Default::default() };
    let node = Arc::new(Node::start(&WEIRDNET, key, cfg, Arc::new(Quiet))?);
    let d = NetDialer::new(node.clone());
    d.hint(host.as_str().parse()?, link.addrs.iter().filter_map(|a| a.parse().ok()).collect());
    let c = Client::new(Arc::new(d));
    let s = client::open(&c, &host).await?;
    let a = client::join(&s, &link.to_string()).await?;
    println!("stage: joined as {:?}", a.standing);
    let name = |u: &UserId| if *u == owner { "owner".to_string() } else { u.to_string() };
    let mut last = String::new();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        let _ = client::here(&s, &link.project, "stage", Activity::Active).await;
        match client::can(&s, &link.project, STREAM_RECORD, Some(&owner), Some(stream), false).await {
            Ok(e) => {
                let line = format!("{} | {}", decision_word(&e.decision, name), why_lines(&e, name).first().cloned().unwrap_or_default());
                if line != last {
                    println!("stage: {line}");
                    last = line;
                }
            }
            Err(e) => println!("stage: error {e}"),
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Ok(())
}
