//! A presence directory for trying contacts on a LAN or loopback:
//! `cargo run -p collab-core --example presence_directory [LISTEN_ADDR]` prints
//! `COLLAB_PRESENCE=PEER_ID@ADDR` for the collab app, then serves until killed.
use std::sync::Arc;
use weirdnet_net::{DiscoveryMode, Handler, Keypair, Node, NodeConfig, PeerId, WEIRDNET};
use weirdnet_presence::{Directory, directory::Config, service};

struct Echo;
impl Handler<String, String> for Echo {
    fn request(&self, _: &PeerId, q: String) -> String {
        q
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listen = std::env::args().nth(1).unwrap_or_else(|| "/ip4/127.0.0.1/tcp/0".into());
    let key = Keypair::generate_ed25519();
    let cfg = NodeConfig { listen: vec![listen.parse()?], discovery: DiscoveryMode::Disabled, ..Default::default() };
    let node = Arc::new(Node::start(&WEIRDNET, key.clone(), cfg, Arc::new(Echo))?);
    let _server = service::serve(&node, Arc::new(Directory::new(Config::default())))?;
    let mut addrs = vec![];
    for _ in 0..100 {
        addrs = node.reachable_addrs();
        if !addrs.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    println!("COLLAB_PRESENCE={}@{}", PeerId::from_public_key(&key.public()), addrs.join(","));
    std::future::pending::<()>().await;
    Ok(())
}
