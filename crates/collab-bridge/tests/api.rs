//! The bridge API on Linux, as Dart calls it: start once (a second start returns the same id),
//! make a project and a link with its QR code, mute and unmute, and read the screen. Talkback runs
//! on the test voice with no output.
use collab_bridge::api;

#[test]
fn start_create_link_and_screen() {
    let home = std::env::temp_dir().join(format!("collab-bridge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let opts = || api::StartOptions {
        home: home.display().to_string(),
        name: "Phone".into(),
        listen: vec!["/ip4/127.0.0.1/tcp/0".into()],
        discovery: false,
        link_addrs: vec!["self".into()],
        presence: String::new(),
        mic: "tone".into(),
        output: "none".into(),
        log: false,
    };
    let me = api::start(opts()).unwrap();
    assert_eq!(api::start(opts()).unwrap(), me);
    let s = api::screen().unwrap();
    assert_eq!((s.me.as_str(), s.name.as_str()), (me.as_str(), "Phone"));
    assert!(s.contact_link.starts_with("weirdnet-contact"), "{}", s.contact_link);
    let id = api::create_project("Jam".into()).unwrap();
    let link = api::new_link("editor".into()).unwrap();
    assert!(link.starts_with("weirdnet-songnotes://"), "{link}");
    let p = api::screen().unwrap().project.unwrap();
    assert_eq!((p.id.as_str(), p.title.as_str(), p.hosted), (id.as_str(), "Jam", true));
    assert_eq!(p.link.as_deref(), Some(link.as_str()));
    assert!(p.qr.is_some() && p.links.len() == 1);
    // the mic starts muted; unmuting shows in the next screen
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let t = api::screen().unwrap().project.unwrap().talk;
    assert!(t.available && t.muted && t.can_talk, "{}", t.state);
    api::set_mic_muted(false).unwrap();
    let t = api::screen().unwrap().project.unwrap().talk;
    assert!(!t.muted && t.state == "Mic: open", "{}", t.state);
    assert!(api::take_notices().unwrap().is_empty());
}
