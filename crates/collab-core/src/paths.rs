//! Where the app keeps its files: `COLLAB_HOME`, else `$XDG_DATA_HOME/songnotes/collab`, else
//! `~/.local/share/songnotes/collab`.
use std::path::PathBuf;

/// The app's folder, from environment variables read through `get`.
pub fn home(get: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(h) = get("COLLAB_HOME").filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(h));
    }
    let data =
        get("XDG_DATA_HOME").filter(|s| !s.is_empty()).map(PathBuf::from).or_else(|| get("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("songnotes").join("collab"))
}

/// The identity key file.
pub fn identity(home: &std::path::Path) -> PathBuf {
    home.join("identity.key")
}

/// The saved library.
pub fn library(home: &std::path::Path) -> PathBuf {
    home.join("library.json")
}

/// The contact book and direct messages.
pub fn contacts(home: &std::path::Path) -> PathBuf {
    home.join("contacts.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_folder_follows_the_variables() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        assert_eq!(home(env(&[("COLLAB_HOME", "/x"), ("HOME", "/h")])), Some(PathBuf::from("/x")));
        assert_eq!(home(env(&[("XDG_DATA_HOME", "/d"), ("HOME", "/h")])), Some(PathBuf::from("/d/songnotes/collab")));
        assert_eq!(home(env(&[("HOME", "/h")])), Some(PathBuf::from("/h/.local/share/songnotes/collab")));
        assert_eq!(home(env(&[])), None);
    }
}
