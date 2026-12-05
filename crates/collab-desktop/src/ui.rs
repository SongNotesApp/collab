//! The window's own state and its keyboard, kept free of GPUI so it is tested here.
use songnotes_theme::edit::{self, Caret, Rules};
use weirdnet_collab::Approval;
use weirdnet_songnotes::{EDITOR, VIEWER};

/// What a field takes: any printable character.
const ANY: Rules = Rules::any(4096);

/// A one-line text field with a caret (the behaviour is `songnotes_theme::edit`, shared by every SongNotes app).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    text: String,
    caret: Caret,
}

impl Field {
    /// The text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The caret and the other end of the selection.
    pub fn caret(&self) -> Caret {
        self.caret
    }

    /// Type or paste text at the caret (in place of a selection); line breaks become spaces.
    pub fn insert(&mut self, s: &str) {
        for c in s.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).filter(|c| !c.is_control()) {
            self.caret.insert(&mut self.text, c, &ANY);
        }
    }

    /// Delete the character before the caret, or the selection.
    pub fn backspace(&mut self) {
        edit::key(&mut self.text, &mut self.caret, "backspace", &ANY);
    }

    /// A caret key, as a chord (`"left"`, `"shift+end"`, `"ctrl+a"`, `"delete"`).
    pub fn key(&mut self, chord: &str) {
        edit::key(&mut self.text, &mut self.caret, chord, &ANY);
    }

    /// Puts the caret at character `at` (a click); `extend` keeps the selection's other end.
    pub fn place(&mut self, at: usize, extend: bool) {
        self.caret.set(&self.text, at, extend);
    }

    /// The selected text, for copy and cut.
    pub fn selection(&self) -> Option<String> {
        self.caret.selection(&self.text)
    }

    /// Removes the selection (cut).
    pub fn delete_selection(&mut self) -> bool {
        self.caret.delete_selection(&mut self.text)
    }

    /// Take the text, trimmed, leaving the field empty.
    pub fn take(&mut self) -> String {
        self.caret = Caret::default();
        std::mem::take(&mut self.text).trim().to_string()
    }

    /// Replace the text, the caret at its end.
    pub fn set(&mut self, s: &str) {
        self.text.clear();
        self.caret = Caret::default();
        self.insert(s);
    }
}

/// Which field has the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// None: the shortcuts work.
    #[default]
    None,
    /// The new project's title.
    NewTitle,
    /// A link to join.
    JoinLink,
    /// A chat message.
    Chat,
    /// A contact link to add.
    AddContact,
    /// A direct message.
    Dm,
    /// The volume you hear someone at, in percent (`Ui::volume_for` says who).
    Volume,
}

/// The parts of a project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// Links, QR codes and people waiting (the host only).
    #[default]
    Share,
    /// People, roles and which app each is in.
    People,
    /// The audit log.
    Activity,
    /// Rights, overrides and consent.
    Permissions,
    /// The project chat.
    Chat,
}

/// A kind of link the window can make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkKind {
    /// The role.
    pub role: &'static str,
    /// Who lets people in.
    pub approval: Approval,
    /// How long it works.
    pub ttl_ms: i64,
}

/// The standalone default: a Viewer link for a day; you approve each person.
pub const VIEWER_LINK: LinkKind = LinkKind { role: VIEWER, approval: Approval::HostApproves, ttl_ms: 86_400_000 };
/// A Viewer link for an hour that lets people in at once.
pub const OPEN_VIEWER_LINK: LinkKind = LinkKind { role: VIEWER, approval: Approval::Auto, ttl_ms: 3_600_000 };
/// An Editor link for a day; you approve each person.
pub const EDITOR_LINK: LinkKind = LinkKind { role: EDITOR, approval: Approval::HostApproves, ttl_ms: 86_400_000 };

/// What a key asks the window to do. In the Permissions tab, `ApproveFirst` and `DenyFirst`
/// answer the first consent question (always, or no).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Make a project with this title.
    Create(String),
    /// Join with this link.
    Join(String),
    /// Post this to the project chat.
    Say(String),
    /// Show or hide the contacts.
    Contacts,
    /// Add a contact from this link.
    AddContact(String),
    /// Send this to the open conversation.
    Dm(String),
    /// Set the volume you hear this user at from a typed percentage.
    Volume(String, String),
    /// Paste the clipboard into the focused field.
    Paste,
    /// Copy the link on show.
    Copy,
    /// Make a link of this kind for the selected project.
    NewLink(LinkKind),
    /// Let the first waiting person in.
    ApproveFirst,
    /// Turn the first waiting person away.
    DenyFirst,
    /// Say yes once to the first consent question.
    OnceFirst,
    /// Take back the first grant you gave.
    RevokeFirst,
    /// Select the project above or below (-1, +1).
    Move(i32),
    /// Show a part of the project.
    Tab(Tab),
    /// Quit.
    Quit,
}

/// The keyboard state.
#[derive(Clone, Debug, Default)]
pub struct Ui {
    /// Which field has the keyboard.
    pub focus: Focus,
    /// The new project's title.
    pub title: Field,
    /// The link to join.
    pub join: Field,
    /// The chat message being written.
    pub chat: Field,
    /// The contact link to add.
    pub add_contact: Field,
    /// The direct message being written.
    pub dm: Field,
    /// The volume being typed, in percent.
    pub volume: Field,
    /// Whose volume is being typed.
    pub volume_for: Option<String>,
}

/// The modifier keys that matter here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    /// Ctrl.
    pub ctrl: bool,
    /// Shift.
    pub shift: bool,
}

impl Ui {
    fn field(&mut self) -> Option<&mut Field> {
        match self.focus {
            Focus::None => None,
            Focus::NewTitle => Some(&mut self.title),
            Focus::JoinLink => Some(&mut self.join),
            Focus::Chat => Some(&mut self.chat),
            Focus::AddContact => Some(&mut self.add_contact),
            Focus::Dm => Some(&mut self.dm),
            Focus::Volume => Some(&mut self.volume),
        }
    }

    /// Opens the volume field for `user`, holding `percent`.
    pub fn type_volume(&mut self, user: &str, percent: &str) {
        self.volume.set(percent);
        self.volume_for = Some(user.to_string());
        self.focus = Focus::Volume;
    }

    /// The focused field, for drawing and for a click that places its caret.
    pub fn focused(&mut self) -> Option<&mut Field> {
        self.field()
    }

    /// The selected text of the focused field (copy).
    pub fn selection(&mut self) -> Option<String> {
        self.field().and_then(|f| f.selection())
    }

    /// Cuts the selected text of the focused field: returns it.
    pub fn cut(&mut self) -> Option<String> {
        let f = self.field()?;
        let s = f.selection()?;
        f.delete_selection();
        Some(s)
    }

    /// A key went down. `key` is GPUI's key name, `typed` the character it types, if any.
    pub fn key(&mut self, key: &str, typed: Option<&str>, m: Mods) -> Option<Action> {
        // in a field Ctrl+A selects all and Ctrl with the arrows, Home and End move the caret by word or to the ends
        if m.ctrl && matches!(key, "a" | "left" | "right" | "home" | "end") && self.focus != Focus::None {
            let chord = format!("ctrl+{}{key}", if m.shift { "shift+" } else { "" });
            if let Some(f) = self.field() {
                f.key(&chord);
            }
            return None;
        }
        if m.ctrl {
            return match (key, m.shift) {
                ("n", _) => {
                    self.focus = Focus::NewTitle;
                    None
                }
                ("j", _) => {
                    self.focus = Focus::JoinLink;
                    None
                }
                ("v", _) if self.focus != Focus::None => Some(Action::Paste),
                ("c", _) => Some(Action::Copy),
                ("l", false) => Some(Action::NewLink(VIEWER_LINK)),
                ("l", true) => Some(Action::NewLink(OPEN_VIEWER_LINK)),
                ("e", _) => Some(Action::NewLink(EDITOR_LINK)),
                ("a", _) => Some(Action::ApproveFirst),
                ("d", _) => Some(Action::DenyFirst),
                ("o", _) => Some(Action::OnceFirst),
                ("r", _) => Some(Action::RevokeFirst),
                ("q", _) => Some(Action::Quit),
                ("1", _) => Some(Action::Tab(Tab::Share)),
                ("2", _) => Some(Action::Tab(Tab::People)),
                ("3", _) => Some(Action::Tab(Tab::Activity)),
                ("4", _) => Some(Action::Tab(Tab::Permissions)),
                ("5", _) => {
                    self.focus = Focus::Chat;
                    Some(Action::Tab(Tab::Chat))
                }
                ("t", _) => {
                    self.focus = Focus::Chat;
                    None
                }
                ("k", _) => {
                    self.focus = Focus::None;
                    Some(Action::Contacts)
                }
                _ => None,
            };
        }
        let focus = self.focus;
        if let Some(f) = self.field() {
            match key {
                "escape" => self.focus = Focus::None,
                "backspace" | "delete" | "left" | "right" | "home" | "end" => f.key(&if m.shift { format!("shift+{key}") } else { key.to_string() }),
                "enter" => {
                    let t = f.take();
                    if focus != Focus::Chat && focus != Focus::Dm {
                        self.focus = Focus::None;
                    }
                    if focus == Focus::Volume {
                        return self.volume_for.take().filter(|_| !t.is_empty()).map(|u| Action::Volume(u, t));
                    }
                    if !t.is_empty() {
                        return Some(match focus {
                            Focus::NewTitle => Action::Create(t),
                            Focus::Chat => Action::Say(t),
                            Focus::Dm => Action::Dm(t),
                            Focus::AddContact => Action::AddContact(t),
                            _ => Action::Join(t),
                        });
                    }
                }
                _ => {
                    if let Some(c) = typed {
                        f.insert(c);
                    }
                }
            }
            return None;
        }
        match key {
            "up" => Some(Action::Move(-1)),
            "down" => Some(Action::Move(1)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NO: Mods = Mods { ctrl: false, shift: false };
    const CTRL: Mods = Mods { ctrl: true, shift: false };

    fn typed(ui: &mut Ui, s: &str) {
        for c in s.chars() {
            let k = c.to_string();
            assert_eq!(ui.key(&k, Some(&k), NO), None);
        }
    }

    #[test]
    fn a_title_is_typed_and_entered() {
        let mut ui = Ui::default();
        assert_eq!(ui.key("n", None, CTRL), None);
        assert_eq!(ui.focus, Focus::NewTitle);
        typed(&mut ui, "Summer Beatt");
        ui.key("backspace", None, NO);
        assert_eq!(ui.title.text(), "Summer Beat");
        assert_eq!(ui.key("enter", None, NO), Some(Action::Create("Summer Beat".into())));
        assert_eq!((ui.focus, ui.title.text()), (Focus::None, ""));
        // an empty title does nothing
        ui.key("n", None, CTRL);
        typed(&mut ui, "   ");
        assert_eq!(ui.key("enter", None, NO), None);
    }

    #[test]
    fn a_link_is_pasted_and_joined_and_escape_leaves_the_field() {
        let mut ui = Ui::default();
        assert_eq!(ui.key("v", None, CTRL), None, "nothing to paste into");
        ui.key("j", None, CTRL);
        assert_eq!(ui.key("v", None, CTRL), Some(Action::Paste));
        ui.join.insert("weirdnet-songnotes://join/p.i\n");
        assert_eq!(ui.key("enter", None, NO), Some(Action::Join("weirdnet-songnotes://join/p.i".into())));
        ui.key("j", None, CTRL);
        typed(&mut ui, "x");
        ui.key("escape", None, NO);
        assert_eq!(ui.focus, Focus::None);
        assert_eq!(ui.join.text(), "x", "escape keeps what was typed");
    }

    #[test]
    fn shortcuts_work_outside_a_field_and_letters_do_not_leak() {
        let mut ui = Ui::default();
        assert_eq!(ui.key("l", None, CTRL), Some(Action::NewLink(VIEWER_LINK)));
        assert_eq!(ui.key("l", None, Mods { ctrl: true, shift: true }), Some(Action::NewLink(OPEN_VIEWER_LINK)));
        assert_eq!(ui.key("e", None, CTRL), Some(Action::NewLink(EDITOR_LINK)));
        assert_eq!(ui.key("a", None, CTRL), Some(Action::ApproveFirst));
        assert_eq!(ui.key("d", None, CTRL), Some(Action::DenyFirst));
        assert_eq!(ui.key("c", None, CTRL), Some(Action::Copy));
        assert_eq!(ui.key("down", None, NO), Some(Action::Move(1)));
        assert_eq!(ui.key("a", Some("a"), NO), None);
        assert_eq!((ui.title.text(), ui.join.text()), ("", ""));
        assert_eq!(ui.key("q", None, CTRL), Some(Action::Quit));
        assert_eq!(ui.key("2", None, CTRL), Some(Action::Tab(Tab::People)));
        assert_eq!(ui.key("3", None, CTRL), Some(Action::Tab(Tab::Activity)));
        assert_eq!(ui.key("1", None, CTRL), Some(Action::Tab(Tab::Share)));
        assert_eq!(ui.key("4", None, CTRL), Some(Action::Tab(Tab::Permissions)));
        assert_eq!(ui.key("o", None, CTRL), Some(Action::OnceFirst));
        assert_eq!(ui.key("r", None, CTRL), Some(Action::RevokeFirst));
    }

    #[test]
    fn chat_keeps_the_keyboard_after_sending() {
        let mut ui = Ui::default();
        assert_eq!(ui.key("5", None, CTRL), Some(Action::Tab(Tab::Chat)));
        assert_eq!(ui.focus, Focus::Chat);
        typed(&mut ui, "hi @k52w");
        assert_eq!(ui.key("enter", None, NO), Some(Action::Say("hi @k52w".into())));
        assert_eq!(ui.focus, Focus::Chat, "ready for the next line");
        assert_eq!(ui.key("enter", None, NO), None, "nothing to send");
        ui.key("escape", None, NO);
        ui.key("t", None, CTRL);
        assert_eq!(ui.focus, Focus::Chat);
    }

    #[test]
    fn a_volume_is_typed_for_one_person_and_enter_leaves_the_field() {
        let mut ui = Ui::default();
        ui.type_volume("bob", "100");
        assert_eq!(ui.focus, Focus::Volume);
        for k in ["backspace", "backspace", "backspace"] {
            ui.key(k, None, NO);
        }
        typed(&mut ui, "80");
        assert_eq!(ui.key("enter", None, NO), Some(Action::Volume("bob".into(), "80".into())));
        assert_eq!((ui.focus, ui.volume_for.as_deref()), (Focus::None, None));
        ui.type_volume("bob", "80");
        ui.key("escape", None, NO);
        assert_eq!(ui.focus, Focus::None, "escape leaves it unchanged");
    }

    #[test]
    fn contacts_add_a_link_and_a_conversation_keeps_the_keyboard() {
        let mut ui = Ui { focus: Focus::Chat, ..Default::default() };
        assert_eq!(ui.key("k", None, CTRL), Some(Action::Contacts));
        assert_eq!(ui.focus, Focus::None, "Ctrl+K leaves any field");
        ui.focus = Focus::AddContact;
        typed(&mut ui, "weirdnet-contact://x");
        assert_eq!(ui.key("enter", None, NO), Some(Action::AddContact("weirdnet-contact://x".into())));
        assert_eq!(ui.focus, Focus::None);
        ui.focus = Focus::Dm;
        typed(&mut ui, "hello");
        assert_eq!(ui.key("enter", None, NO), Some(Action::Dm("hello".into())));
        assert_eq!(ui.focus, Focus::Dm);
    }
}

#[cfg(test)]
mod caret_tests {
    use super::*;
    const NO: Mods = Mods { ctrl: false, shift: false };
    const CTRL: Mods = Mods { ctrl: true, shift: false };
    const SHIFT: Mods = Mods { ctrl: false, shift: true };

    #[test]
    fn a_field_has_a_caret_that_moves_inserts_deletes_selects_and_pastes() {
        let mut ui = Ui { focus: Focus::Chat, ..Default::default() };
        for c in ["h", "l", "l", "o"] {
            ui.key(c, Some(c), NO);
        }
        for k in ["left", "left", "left"] {
            ui.key(k, None, NO);
        }
        ui.key("e", Some("e"), NO);
        assert_eq!((ui.chat.text(), ui.chat.caret().at), ("hello", 2));
        ui.key("delete", None, NO);
        assert_eq!(ui.chat.text(), "helo", "Delete takes the one after the caret");
        ui.key("home", None, NO);
        ui.key("delete", None, NO);
        assert_eq!(ui.chat.text(), "elo");
        ui.key("end", None, SHIFT);
        assert_eq!(ui.selection().as_deref(), Some("elo"), "Shift+End selects to the end");
        assert_eq!(ui.cut().as_deref(), Some("elo"));
        assert_eq!(ui.chat.text(), "");
        ui.chat.insert("one two\nthree");
        ui.key("left", None, CTRL);
        assert_eq!(ui.chat.caret().at, 8, "Ctrl+Left to the start of the word");
        assert_eq!(ui.key("a", None, CTRL), None, "Ctrl+A in a field selects all, it does not approve");
        assert_eq!(ui.selection().as_deref(), Some("one two three"));
        ui.chat.insert("x");
        assert_eq!(ui.chat.text(), "x", "typing replaces the selection");
        ui.chat.place(0, false);
        ui.key("y", Some("y"), NO);
        assert_eq!(ui.chat.text(), "yx", "a click placed the caret");
        // outside a field Ctrl+A still approves
        ui.focus = Focus::None;
        assert_eq!(ui.key("a", None, CTRL), Some(Action::ApproveFirst));
    }
}
