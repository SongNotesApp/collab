//! The words the window shows.
use weirdnet_collab::{Approval, ConsentGrant, Duration, Effect, Explained, InviteState, Step};
use weirdnet_songnotes::perm::{MIC_RECORD, ROUTE_CONNECT, STREAM_RECORD};
use weirdnet_songnotes::service::{decision_word, streams_word};
use weirdnet_songnotes::{RoleId, UserId};

/// A user id shortened for a list: the first six and last four characters.
pub fn short_id(u: &UserId) -> String {
    let s = u.as_str();
    if s.chars().count() <= 12 { s.to_string() } else { format!("{}…{}", &s[..6], &s[s.len() - 4..]) }
}

/// The roles a host gives people, in the order a list shows them.
pub const ASSIGNABLE_ROLES: [&str; 4] =
    [weirdnet_songnotes::EDITOR, weirdnet_songnotes::ENGINEER, weirdnet_songnotes::VIEWER, weirdnet_songnotes::LISTENER];

/// The roles a host gives people, as (id, name) in list order.
pub fn assignable_roles() -> Vec<(&'static str, String)> {
    ASSIGNABLE_ROLES.iter().map(|r| (*r, role_name(&RoleId::new(*r)))).collect()
}

/// The loudest volume you can set for someone, as a gain (200%).
pub const MAX_VOLUME: f32 = 2.0;

/// A volume as a percentage: "80%".
pub fn volume_percent(gain: f32) -> String {
    format!("{}%", (gain * 100.0).round() as i32)
}

/// A typed volume in percent ("80", "80%", "62.5"): the gain, held to 0 to 200%, and whether it was held. Text that is not a
/// number is refused with what to type.
pub fn typed_volume(text: &str) -> Result<(f32, bool), String> {
    let t = text.trim().trim_end_matches('%').trim();
    let pct: f32 = t
        .parse()
        .ok()
        .filter(|v: &f32| v.is_finite())
        .ok_or_else(|| format!("'{}' is not a volume; type a percentage from 0 to 200", text.trim()))?;
    let gain = (pct / 100.0).clamp(0.0, MAX_VOLUME);
    Ok((gain, gain * 100.0 != pct))
}

/// A role's name with a capital letter.
pub fn role_name(r: &RoleId) -> String {
    let mut c = r.as_str().chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// How long until `at_ms`, roughly: "in 5 min", "in 3 h", "in 2 d", or "expired".
pub fn expires(at_ms: i64, now_ms: i64) -> String {
    let left = at_ms - now_ms;
    if left <= 0 {
        return "expired".into();
    }
    let min = left / 60_000;
    if min < 1 {
        "in under a minute".into()
    } else if min < 60 {
        format!("in {min} min")
    } else if min < 48 * 60 {
        format!("in {} h", min / 60)
    } else {
        format!("in {} d", min / (24 * 60))
    }
}

/// How long ago `at_ms` was, roughly: "just now", "5 min ago", "3 h ago", "2 d ago".
pub fn ago(at_ms: i64, now_ms: i64) -> String {
    let min = (now_ms - at_ms).max(0) / 60_000;
    if min < 1 {
        "just now".into()
    } else if min < 60 {
        format!("{min} min ago")
    } else if min < 48 * 60 {
        format!("{} h ago", min / 60)
    } else {
        format!("{} d ago", min / (24 * 60))
    }
}

/// One line about a link: role, approval, use and state.
pub fn link_line(s: &InviteState, now_ms: i64) -> String {
    let spec = &s.invite.spec;
    let approval = match spec.approval {
        Approval::Auto => "joins at once",
        Approval::HostApproves => "you approve",
    };
    let uses = match spec.max_uses {
        Some(m) => format!("{}/{m} used", s.uses),
        None => format!("{} used", s.uses),
    };
    let state = if s.revoked_ms.is_some() { "revoked".to_string() } else { format!("expires {}", expires(spec.expires_ms, now_ms)) };
    let to = spec.to.as_ref().map(|u| format!(" · for {}", short_id(u))).unwrap_or_default();
    format!("{} · {approval} · {uses} · {state}{to}", role_name(&spec.role))
}

/// `s` cut into lines of at most `n` characters, for text with no spaces to wrap at.
pub fn chunks(s: &str, n: usize) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    c.chunks(n.max(1)).map(|p| p.iter().collect()).collect()
}

/// Whether a link can still be used.
pub fn link_live(s: &InviteState, now_ms: i64) -> bool {
    s.revoked_ms.is_none() && s.invite.spec.expires_ms > now_ms && s.invite.spec.max_uses.is_none_or(|m| s.uses < m)
}

/// What a gated permission lets someone do to another person's audio.
pub fn audio_verb(perm: &str) -> &'static str {
    match perm {
        STREAM_RECORD => "record",
        MIC_RECORD => "record the talkback of",
        ROUTE_CONNECT => "connect to",
        _ => "use",
    }
}

/// One line about a live consent grant, from `me`'s side.
pub fn grant_line(g: &ConsentGrant, me: &UserId, name: impl Fn(&UserId) -> String) -> String {
    let how = if g.duration == Duration::Once { "once" } else { "always" };
    let streams = streams_word(g);
    if &g.owner == me {
        format!("{} may {} your audio ({streams}) · {how}", name(&g.grantee), audio_verb(g.permission.as_str()))
    } else {
        format!("{} lets you {} their audio ({streams}) · {how}", name(&g.owner), audio_verb(g.permission.as_str()))
    }
}

/// What an override chip says after the permission: nothing, " · set allow" or " · set deny".
pub fn override_word(e: Option<Effect>) -> &'static str {
    match e {
        None => "",
        Some(Effect::Allow) => " · set allow",
        Some(Effect::Deny) => " · set deny",
    }
}

/// The next override when a chip is clicked: none, allow, deny, none.
pub fn next_override(e: Option<Effect>) -> Option<Effect> {
    match e {
        None => Some(Effect::Allow),
        Some(Effect::Allow) => Some(Effect::Deny),
        Some(Effect::Deny) => None,
    }
}

/// A decision for a permission chip, asked with no audio named: a gated permission the person
/// otherwise has reads "with the owner's consent" rather than "denied".
pub fn chip_word(e: &Explained, name: impl Fn(&UserId) -> String) -> String {
    if matches!(e.chain.last(), Some(Step::NoOwnerNamed)) { "with the owner's consent".into() } else { decision_word(&e.decision, name) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        assert_eq!(expires(10, 20), "expired");
        assert_eq!(ago(0, 30_000), "just now");
        assert_eq!(ago(0, 7 * 60_000), "7 min ago");
        assert_eq!(ago(0, 5 * 3_600_000), "5 h ago");
        assert_eq!(ago(0, 4 * 86_400_000), "4 d ago");
        assert_eq!(expires(30_000, 0), "in under a minute");
        assert_eq!(expires(5 * 60_000, 0), "in 5 min");
        assert_eq!(expires(3 * 3_600_000 + 1, 0), "in 3 h");
        assert_eq!(expires(3 * 86_400_000, 0), "in 3 d");
        assert_eq!(chunks("abcdefg", 3), ["abc", "def", "g"]);
        assert!(chunks("", 3).is_empty());
        assert_eq!(role_name(&RoleId::new("viewer")), "Viewer");
        assert_eq!(typed_volume("80"), Ok((0.8, false)));
        assert_eq!(typed_volume(" 62.5 % "), Ok((0.625, false)));
        assert_eq!(typed_volume("500"), Ok((MAX_VOLUME, true)), "held to 200%");
        assert_eq!(typed_volume("-5"), Ok((0.0, true)));
        assert!(typed_volume("loud").unwrap_err().contains("a percentage from 0 to 200"));
        assert_eq!((volume_percent(0.625), volume_percent(2.0)), ("63%".to_string(), "200%".to_string()));
        assert_eq!(ASSIGNABLE_ROLES.map(|r| role_name(&RoleId::new(r))), ["Editor", "Engineer", "Viewer", "Listener"]);
        let u = UserId::of_keypair(&weirdnet_songnotes::Keypair::generate_ed25519());
        let s = short_id(&u);
        assert!(s.starts_with("12D3Ko") && s.contains('…') && s.chars().count() == 11, "{s}");
        assert_eq!(next_override(None), Some(Effect::Allow));
        assert_eq!(next_override(Some(Effect::Allow)), Some(Effect::Deny));
        assert_eq!(next_override(Some(Effect::Deny)), None);
        assert_eq!(override_word(Some(Effect::Deny)), " · set deny");
        let e = |chain| Explained {
            who: UserId::of_keypair(&weirdnet_songnotes::Keypair::generate_ed25519()),
            permission: STREAM_RECORD.into(),
            decision: weirdnet_collab::Decision::Denied,
            chain,
        };
        assert_eq!(
            chip_word(&e(vec![Step::RoleDefault { role: RoleId::new("editor"), granted: true }, Step::NoOwnerNamed]), |_| String::new()),
            "with the owner's consent"
        );
        assert_eq!(chip_word(&e(vec![Step::DefaultDeny]), |_| String::new()), "denied");
    }

    #[test]
    fn grant_lines_from_both_sides() {
        use weirdnet_collab::{GrantStreams, ProjectId};
        let (ana, eng) = (weirdnet_songnotes::Keypair::generate_ed25519(), weirdnet_songnotes::Keypair::generate_ed25519());
        let (a, e) = (UserId::of_keypair(&ana), UserId::of_keypair(&eng));
        let g =
            ConsentGrant::sign(&ana, "g1", &e, &ProjectId::new("jam"), STREAM_RECORD, GrantStreams::Only(vec!["guitar".into()]), Duration::Always, 0)
                .unwrap();
        let name = |u: &UserId| if *u == a { "Ana".to_string() } else { "Eng".to_string() };
        assert_eq!(grant_line(&g, &a, name), "Eng may record your audio (guitar) · always");
        assert_eq!(grant_line(&g, &e, name), "Ana lets you record their audio (guitar) · always");
    }
}
