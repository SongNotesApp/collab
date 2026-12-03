//! The collab app's projects, links, joins and saved state.
use collab_core::*;
use weirdnet_collab::{Approval, Redeemed, RoleId, Step};
use weirdnet_songnotes::{Keypair, Panel, UserId, perm};

const T: i64 = 1_800_000_000_000;
const DAY: i64 = 86_400_000;

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("collab-core-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn an_identity_is_kept_in_a_private_file() {
    let dir = tmp("identity");
    let path = dir.join("identity.key");
    let a = Identity::load_or_create(&path).unwrap();
    let b = Identity::load_or_create(&path).unwrap();
    assert_eq!(a.user_id(), b.user_id(), "the same identity comes back");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    std::fs::write(&path, b"junk").unwrap();
    assert!(Identity::load(&path).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn creating_projects_gives_distinct_readable_ids_newest_first() {
    let mut lib = Library::new(Keypair::generate_ed25519());
    let a = lib.create("Summer Beat!", T).unwrap();
    let b = lib.create("Summer Beat!", T + 1).unwrap();
    let c = lib.create("  ", T + 2).unwrap();
    assert!(a.as_str().starts_with("summer-beat-"), "{a}");
    assert_ne!(a, b);
    assert!(c.as_str().starts_with("project-"));
    let order: Vec<_> = lib.entries().iter().map(|e| e.id.clone()).collect();
    assert_eq!(order, [c.clone(), b.clone(), a.clone()]);
    let e = lib.entry(&a).unwrap();
    assert_eq!((e.title.as_str(), e.role.as_str()), ("Summer Beat!", "host"));
    assert_eq!(e.host, lib.me());
    lib.rename(&a, " Winter ").unwrap();
    assert_eq!(lib.entry(&a).unwrap().title, "Winter");
    lib.remove(&c).unwrap();
    assert!(lib.hosted(&c).is_none() && lib.entry(&c).is_none());
}

#[test]
fn a_share_link_with_host_approval_then_a_join() {
    let mut lib = Library::new(Keypair::generate_ed25519());
    let p = lib.create("Jam", T).unwrap();
    let link = lib.share_link(&p, "viewer", DAY, None, Approval::HostApproves, T).unwrap();
    let text = link.to_string();
    assert!(text.starts_with("weirdnet-songnotes://join/jam-"));
    let guest = UserId::of_keypair(&Keypair::generate_ed25519());
    assert_eq!(lib.open(&text).unwrap(), Opened::OwnLink(link.clone()));
    assert_eq!(lib.handle_join(&link, &guest, T + 1).unwrap(), Redeemed::Pending);
    assert_eq!(lib.pending(&p), std::slice::from_ref(&guest));
    lib.approve(&p, &guest, T + 2).unwrap();
    assert!(lib.explain(&p, &guest, perm::RECORDING_LISTEN, T + 3).unwrap().allowed());
    let e = lib.explain(&p, &guest, perm::PROJECT_EDIT, T + 3).unwrap();
    assert_eq!(e.chain, [Step::RoleDefault { role: RoleId::new("viewer"), granted: false }, Step::DefaultDeny]);
}

#[test]
fn direct_invites_and_denials() {
    let mut lib = Library::new(Keypair::generate_ed25519());
    let p = lib.create("Jam", T).unwrap();
    let ana = UserId::of_keypair(&Keypair::generate_ed25519());
    let link = lib.invite_contact(&p, &ana, "editor", DAY, T).unwrap();
    let other = UserId::of_keypair(&Keypair::generate_ed25519());
    assert!(lib.handle_join(&link, &other, T + 1).is_err(), "only Ana can use it");
    assert_eq!(lib.handle_join(&link, &ana, T + 1).unwrap(), Redeemed::Joined(RoleId::new("editor")));
    let open = lib.share_link(&p, "viewer", DAY, None, Approval::HostApproves, T).unwrap();
    lib.handle_join(&open, &other, T + 2).unwrap();
    lib.deny(&p, &other, T + 3).unwrap();
    assert!(lib.pending(&p).is_empty());
    assert!(!lib.explain(&p, &other, perm::PRESENCE_READ, T + 4).unwrap().allowed());
}

#[test]
fn opening_links_from_others() {
    let mut host = Library::new(Keypair::generate_ed25519());
    let p = host.create("Jam", T).unwrap();
    let link = host.share_link(&p, "viewer", DAY, None, Approval::Auto, T).unwrap();
    let mut me = Library::new(Keypair::generate_ed25519());
    assert_eq!(me.open(&link.to_string()).unwrap(), Opened::Join(link.clone()));
    let deep = format!("weirdnet-songnotes://collab/{p}/people");
    assert!(matches!(me.open(&deep).unwrap(), Opened::UnknownProject(_)));
    me.joined(&p, "Jam", &host.me(), &RoleId::new("viewer"), T + 5);
    assert_eq!(me.open(&deep).unwrap(), Opened::Open(p.clone(), Panel::People));
    assert!(me.open("https://example.com").is_err());
    // a joined project is listed but this app is not its host
    assert!(matches!(me.share_link(&p, "viewer", DAY, None, Approval::Auto, T), Err(LibError::NotHost)));
    assert!(matches!(me.explain(&p, &me.me(), perm::CHAT_READ, T), Err(LibError::NotHost)));
}

#[test]
fn the_library_saves_and_loads() {
    let dir = tmp("lib");
    let path = dir.join("library.json");
    let key = Keypair::generate_ed25519();
    let mut lib = Library::new(key.clone());
    let p = lib.create("Jam", T).unwrap();
    let link = lib.share_link(&p, "viewer", DAY, None, Approval::HostApproves, T).unwrap();
    let g = UserId::of_keypair(&Keypair::generate_ed25519());
    lib.handle_join(&link, &g, T + 1).unwrap();
    lib.save(&path).unwrap();
    let back = Library::load(key.clone(), &path).unwrap();
    assert_eq!(back.entries(), lib.entries());
    assert_eq!(back.pending(&p), std::slice::from_ref(&g), "the pending request survives a restart");
    assert_eq!(serde_json::to_string(back.hosted(&p).unwrap()).unwrap(), serde_json::to_string(lib.hosted(&p).unwrap()).unwrap());
    let empty = Library::load(key, &dir.join("none.json")).unwrap();
    assert!(empty.entries().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn qr_codes_and_requests_and_link_listing() {
    let q = collab_core::Qr::new("weirdnet-songnotes://join/p.i").unwrap();
    assert_eq!(q.dark.len(), q.width * q.width);
    assert!(q.is_dark(0, 0) && q.is_dark(6, 6) && !q.is_dark(7, 7), "finder pattern corners");
    assert_eq!(q.to_text(2).lines().count(), q.width + 4);

    let host = weirdnet_songnotes::Keypair::generate_ed25519();
    let mut lib = collab_core::Library::new(host.clone());
    let pid = lib.create("A", 1).unwrap();
    let a = lib.share_link(&pid, "viewer", 1000, Some(2), weirdnet_collab::Approval::Auto, 2).unwrap();
    let b = lib.share_link(&pid, "editor", 1000, None, weirdnet_collab::Approval::HostApproves, 3).unwrap();
    let ids: Vec<_> = lib.links(&pid).iter().map(|s| s.invite.id.clone()).collect();
    assert_eq!(ids, vec![a.invite.clone(), b.invite.clone()]);
    assert_eq!(lib.link_for(&pid, &a.invite), a);
    lib.revoke_link(&pid, &a.invite, false, 4).unwrap();
    assert!(lib.links(&pid)[0].revoked_ms.is_some());

    // a join request survives save and load
    let mut guest = collab_core::Library::new(weirdnet_songnotes::Keypair::generate_ed25519());
    assert!(matches!(
        guest.requested(&weirdnet_songnotes::JoinLink::new(pid.clone(), b.invite.clone()), None, 5),
        Err(collab_core::LibError::NoHost)
    ));
    guest.requested(&b, Some("A".into()), 5).unwrap();
    let dir = std::env::temp_dir().join(format!("collab-req-{}", std::process::id()));
    let path = dir.join("library.json");
    guest.save(&path).unwrap();
    let back = collab_core::Library::load(weirdnet_songnotes::Keypair::generate_ed25519(), &path).unwrap();
    assert_eq!(back.requests().len(), 1);
    assert_eq!(back.requests()[0].title.as_deref(), Some("A"));
    std::fs::remove_dir_all(dir).unwrap();
}
