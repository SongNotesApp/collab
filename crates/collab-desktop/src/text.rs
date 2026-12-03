//! The words the window shows.
use weirdnet_collab::{Approval, InviteState};
use weirdnet_songnotes::{RoleId, UserId};

/// A user id shortened for a list: the first six and last four characters.
pub fn short_id(u: &UserId) -> String {
    let s = u.as_str();
    if s.chars().count() <= 12 { s.to_string() } else { format!("{}…{}", &s[..6], &s[s.len() - 4..]) }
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
        let u = UserId::of_keypair(&weirdnet_songnotes::Keypair::generate_ed25519());
        let s = short_id(&u);
        assert!(s.starts_with("12D3Ko") && s.contains('…') && s.chars().count() == 11, "{s}");
    }
}
