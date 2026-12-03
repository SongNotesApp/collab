//! Contacts outside any project: contact links, the trust and block lists, presence (base for
//! everyone online through a presence directory, detail node to node for trusted contacts),
//! text direct messages with delivery state, and inviting a contact to a project you host.
//! The book and the conversations are [`weirdnet_contacts`]; the directory is
//! [`weirdnet_presence`].
use crate::Standing;
use crate::library::LibError;
use crate::net::{JoinError, Net};
use crate::shared::Shared;
use std::path::Path;
use std::sync::Arc;
use weirdnet_collab::{ProjectId, RecordId};
use weirdnet_contacts::contacts::Limits;
use weirdnet_contacts::{Body, ContactLink, Contacts, DirectInvite, MessageId, PresenceView, Snapshot};
use weirdnet_presence::{Signed, Status};
use weirdnet_service::{ServiceError, Session};
use weirdnet_songnotes::{JoinLink, UserId};

/// The app tag on presence records.
pub const PRESENCE_APP: &str = "songnotes";
/// How long a published presence record lasts.
pub const PRESENCE_TTL_MS: i64 = 60_000;
/// How long a direct invite to a contact works.
pub const INVITE_TTL_MS: i64 = 7 * 86_400_000;

/// Someone the directory lists as online.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Online {
    /// Who.
    pub user: UserId,
    /// The name they publish.
    pub name: String,
    /// Online, away or busy.
    pub status: Status,
}

/// A presence directory to publish to and list from: its peer id and addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Directory {
    /// The directory node's peer id.
    pub peer: UserId,
    /// Addresses to dial it at.
    pub addrs: Vec<String>,
}

impl Directory {
    /// `PEER_ID@ADDR[,ADDR...]`, as in `COLLAB_PRESENCE`.
    pub fn parse(s: &str) -> Option<Directory> {
        let (peer, addrs) = s.split_once('@').unwrap_or((s, ""));
        Some(Directory {
            peer: UserId::parse(peer.trim()).ok()?,
            addrs: addrs.split(',').map(str::trim).filter(|a| !a.is_empty()).map(String::from).collect(),
        })
    }
}

/// The contact book saved at `path`, or a new one.
pub fn load_contacts(key: &weirdnet_net::Keypair, path: &Path) -> Result<Contacts, LibError> {
    if !path.exists() {
        return Ok(Contacts::new(key.clone()));
    }
    let s: Snapshot = serde_json::from_slice(&std::fs::read(path)?).map_err(|e| LibError::Saved(e.to_string()))?;
    Ok(Contacts::restore(key.clone(), s, Limits::default()))
}

/// Save the contact book to `path` (temporary file, then rename).
pub fn save_contacts(c: &Contacts, path: &Path) -> Result<(), LibError> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let bytes = serde_json::to_vec_pretty(&c.snapshot()).map_err(|e| LibError::Saved(e.to_string()))?;
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// The project title a card carries after the invite id, if any.
pub fn invite_title(inv: &DirectInvite) -> Option<&str> {
    inv.note.split_once(' ').map(|(_, t)| t.trim()).filter(|t| !t.is_empty())
}

/// What a direct invite card says to open: the project, and the invite to redeem. The note is the
/// invite id, then the project title.
pub fn invite_link(from: &UserId, inv: &DirectInvite) -> Option<JoinLink> {
    let invite = inv.note.split_whitespace().next().filter(|i| i.starts_with('i'))?;
    Some(JoinLink::new(ProjectId::new(inv.project.as_str()), RecordId::new(invite)).with_host(from.clone()))
}

impl Net {
    async fn contact_session(
        &self,
        shared: &Shared,
        peer: &UserId,
    ) -> Result<Session<weirdnet_contacts::service::Req, weirdnet_contacts::service::Resp>, JoinError> {
        let addrs = shared.read(|l| l.addrs_of(peer));
        self.hint(peer, &addrs);
        Ok(weirdnet_contacts::client::open_session(&self.client, peer).await?)
    }

    /// Your contact link, with your direct addresses when `with_addrs`.
    pub fn contact_link(&self, name: &str, with_addrs: bool) -> ContactLink {
        ContactLink { user: self.me(), name: name.into(), addrs: if with_addrs { self.direct_addrs() } else { vec![] } }
    }

    /// Add someone from their contact link: trusted, under the name it suggests.
    pub fn add_contact(&self, shared: &Shared, link: &ContactLink, now: i64) -> Result<(), JoinError> {
        if link.user == self.me() {
            return Err(JoinError::OwnProject);
        }
        shared.contacts().trust(&link.user, &link.name, now);
        if !link.addrs.is_empty() {
            shared.write(|l| l.remember_addrs(&link.user, &link.addrs));
        }
        shared.touch();
        Ok(())
    }

    /// Send queued messages to `peer` and take in what they wrote to you. Returns (sent, new).
    pub async fn exchange(&self, shared: &Shared, peer: &UserId) -> Result<(usize, usize), JoinError> {
        let c = shared.contacts();
        let s = self.contact_session(shared, peer).await?;
        let sent = weirdnet_contacts::client::flush(c, &s, peer).await?;
        let got = weirdnet_contacts::client::pull(c, &s, peer).await?;
        if sent + got > 0 {
            shared.touch();
        }
        Ok((sent, got))
    }

    /// Write `text` to `peer`; it is queued, then sent if they can be reached now.
    pub async fn send_text(&self, shared: &Shared, peer: &UserId, text: &str, now: i64) -> Result<MessageId, JoinError> {
        let id = shared.contacts().compose(peer, Body::Text(text.into()), now).map_err(|e| JoinError::Refused(e.to_string()))?;
        shared.touch();
        match self.exchange(shared, peer).await {
            Ok(_) | Err(JoinError::Net(_)) => Ok(id),
            Err(e) => Err(e),
        }
    }

    /// Tell `peer` you read what they wrote.
    pub async fn mark_read(&self, shared: &Shared, peer: &UserId) -> Result<usize, JoinError> {
        let s = self.contact_session(shared, peer).await?;
        let n = weirdnet_contacts::client::send_read(shared.contacts(), &s, peer).await?;
        if n > 0 {
            shared.touch();
        }
        Ok(n)
    }

    /// What `peer` lets you see of their presence (`None`: they blocked you).
    pub async fn presence_of(&self, shared: &Shared, peer: &UserId) -> Result<Option<PresenceView>, JoinError> {
        let s = self.contact_session(shared, peer).await?;
        Ok(weirdnet_contacts::client::presence(&s).await?)
    }

    /// Invite a contact to a project you host, as `role`: an invite only they can use, sent as
    /// a card in your conversation with them.
    pub async fn invite_contact(&self, shared: &Shared, project: &ProjectId, peer: &UserId, role: &str, now: i64) -> Result<MessageId, JoinError> {
        let link = shared.write(|l| l.invite_contact(project, peer, role, INVITE_TTL_MS, now))?;
        let title: String = shared.read(|l| l.entry(project).map(|e| e.title.clone())).unwrap_or_default().chars().take(150).collect();
        let note = format!("{} {title}", link.invite).trim().to_string();
        let card = DirectInvite { project: project.to_string(), role: role.into(), note, expires_ms: Some(now + INVITE_TTL_MS) };
        let id = shared.contacts().compose(peer, Body::Invite(card), now).map_err(|e| JoinError::Refused(e.to_string()))?;
        shared.touch();
        match self.exchange(shared, peer).await {
            Ok(_) | Err(JoinError::Net(_)) => Ok(id),
            Err(e) => Err(e),
        }
    }

    /// Accept an invite card `from` sent you: ask them, as the host, to let you in.
    pub async fn accept_invite(&self, shared: &Shared, from: &UserId, card: &DirectInvite, now: i64) -> Result<Standing, JoinError> {
        let link = invite_link(from, card).ok_or(JoinError::Refused("bad-invite".into()))?;
        let link = link.with_addrs(shared.read(|l| l.addrs_of(from)));
        self.join(shared, &link, now).await
    }

    /// Publish your presence to a directory (`status`; `None` withdraws, for Invisible).
    pub async fn publish_presence(&self, dir: &Directory, name: &str, status: Option<Status>, seq: u64) -> Result<(), JoinError> {
        self.hint(&dir.peer, &dir.addrs);
        let s = weirdnet_presence::client::open_session(&self.client, dir.peer.as_str()).await?;
        let rec = Signed::sign(&self.key, PRESENCE_APP, name, status.unwrap_or(Status::Online), seq, PRESENCE_TTL_MS, status.is_none())
            .map_err(|e| JoinError::Net(ServiceError::App { code: "sign".into(), message: e.to_string() }))?;
        Ok(weirdnet_presence::client::publish(&s, rec).await?)
    }

    /// Ask a directory who is online (every record verified), leaving out yourself and anyone
    /// you blocked or who is banned; keep the list in `shared`.
    pub async fn refresh_online(&self, shared: &Shared, dir: &Directory) -> Result<Vec<Online>, JoinError> {
        self.hint(&dir.peer, &dir.addrs);
        let s = weirdnet_presence::client::open_session(&self.client, dir.peer.as_str()).await?;
        let me = self.me();
        let list: Vec<Online> = weirdnet_presence::client::list(&s, PRESENCE_APP, 200)
            .await?
            .into_iter()
            .filter_map(|r| {
                let pk = weirdnet_net::PublicKey::try_decode_protobuf(&r.key).ok()?;
                let user = UserId::parse(&weirdnet_net::PeerId::from_public_key(&pk).to_string()).ok()?;
                Some(Online { user, name: r.name, status: r.status })
            })
            .filter(|o| o.user != me && shared.contacts().state_of(&o.user) != weirdnet_contacts::ContactState::Blocked)
            .collect();
        shared.set_online(list.clone());
        Ok(list)
    }
}

/// The contact book, shared.
pub type Book = Arc<Contacts>;
