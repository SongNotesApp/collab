//! The contacts pane (C4b): your contact link and its QR code, adding a contact, who is online,
//! message requests, the contact list with presence, trust and block, a conversation with
//! delivery states, invite cards with Join, and inviting a contact to a project you host.
use super::*;
use collab_core::social::{invite_link, invite_title, save_contacts};
use weirdnet_contacts::{Body, ContactLink, ContactState, Delivery, DirectInvite, Presence, PresenceInfo, PresenceView, SessionHint};

fn delivery_word(d: Delivery) -> &'static str {
    match d {
        Delivery::Queued => "queued",
        Delivery::Sent => "sent",
        Delivery::Delivered => "delivered",
        Delivery::Read => "read",
        Delivery::Failed => "failed",
    }
}

fn presence_word(v: Option<&Option<PresenceView>>) -> String {
    match v {
        None => "…".into(),
        Some(None) => "hidden".into(),
        Some(Some(v)) => {
            let base = match v.state {
                Presence::Online => "online",
                Presence::Away => "away",
                Presence::Busy => "busy",
                _ => "offline",
            };
            match v.detail.as_ref().and_then(|d| d.status.clone()) {
                Some(s) => format!("{base} · {s}"),
                None => base.into(),
            }
        }
    }
}

impl Collab {
    /// Say you are online to your contacts (detail for trusted ones, per the default policy).
    pub(super) fn set_online(&self) {
        self.shared.contacts().set_presence(PresenceInfo {
            state: Presence::Online,
            status: None,
            in_session: SessionHint::Hidden,
            updated_ms: now_ms(),
        });
    }

    fn contact_name(&self, u: &UserId) -> String {
        self.shared.contacts().book().get(u).map(|c| c.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| short_id(u))
    }

    pub(super) fn my_contact_link(&self) -> ContactLink {
        self.net.contact_link(&self.my_name, true)
    }

    /// Save the book when it changed, and say once what arrived.
    pub(super) fn save_contacts(&mut self, cx: &mut Context<Self>) {
        let snap = self.shared.contacts().snapshot();
        if self.saved_contacts.as_ref() == Some(&snap) {
            return;
        }
        if let Err(e) = save_contacts(self.shared.contacts(), &self.contacts_path) {
            self.say(format!("Could not save the contacts: {e}"));
        }
        self.saved_contacts = Some(snap);
        self.announce_messages(true);
        cx.notify();
    }

    /// Note every message from someone else; with `say`, tell you about the new ones.
    pub(super) fn announce_messages(&mut self, say: bool) {
        let me = self.net.me();
        let snap = self.shared.contacts().snapshot();
        for conv in &snap.conversations {
            for e in conv.entries() {
                if e.msg.from == me || !self.notified.insert(format!("dm-{}-{:?}", e.msg.from, e.msg.id)) || !say {
                    continue;
                }
                let who = self.contact_name(&e.msg.from);
                let line = match &e.msg.body {
                    Body::Text(t) if conv.request => format!("request: {who}: {t}"),
                    Body::Text(t) => format!("dm: {who}: {t}"),
                    Body::Invite(i) => format!(
                        "invite: {who} invited you to {} as {}",
                        invite_title(i).unwrap_or(&i.project),
                        role_name(&RoleId::new(i.role.as_str()))
                    ),
                };
                self.say(line);
            }
        }
    }

    /// Send what waits, take in what the open conversation has, and mark it read when shown.
    pub(super) fn deliver(&mut self, cx: &mut Context<Self>) {
        let mut peers = self.shared.contacts().outbox_peers();
        if let Some(u) = &self.contact
            && !peers.contains(u)
        {
            peers.push(u.clone());
        }
        for p in peers {
            let (net, shared, peer) = (self.net.clone(), self.shared.clone(), p.clone());
            let read = self.contacts_open && self.contact.as_ref() == Some(&p);
            self.net_task(
                cx,
                async move {
                    let r = net.exchange(&shared, &peer).await;
                    if read {
                        let _ = net.mark_read(&shared, &peer).await;
                    }
                    r
                },
                |_, _, _| {},
            );
        }
    }

    /// Ask each trusted contact what they show you, and catch up on what they wrote.
    pub(super) fn refresh_contacts(&mut self, cx: &mut Context<Self>) {
        let trusted: Vec<UserId> =
            self.shared.contacts().book().list().filter(|c| c.state == ContactState::Trusted).map(|c| c.user.clone()).collect();
        for u in trusted {
            let (net, shared, peer) = (self.net.clone(), self.shared.clone(), u.clone());
            self.net_task(
                cx,
                async move {
                    let p = net.presence_of(&shared, &peer).await;
                    if p.is_ok() {
                        let _ = net.exchange(&shared, &peer).await;
                    }
                    p
                },
                move |this, r, _| {
                    let v = r.unwrap_or(Some(PresenceView { state: Presence::Offline, detail: None }));
                    if this.log && this.presences.get(&u) != Some(&v) {
                        println!("collab: presence: {} {}", this.contact_name(&u), presence_word(Some(&v)));
                    }
                    this.presences.insert(u, v);
                },
            );
        }
    }

    /// Publish to the presence directory and read who is online there.
    pub(super) fn directory_tick(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.directory.clone() else { return };
        self.presence_seq += 1;
        let (net, shared, name, seq) = (self.net.clone(), self.shared.clone(), self.my_name.clone(), self.presence_seq);
        self.net_task(
            cx,
            async move {
                net.publish_presence(&dir, &name, Some(weirdnet_presence::Status::Online), seq).await?;
                net.refresh_online(&shared, &dir).await
            },
            |this, r, _| match r {
                Ok(list) if this.log => println!("collab: online: {}", list.iter().map(|o| o.name.clone()).collect::<Vec<_>>().join(", ")),
                Ok(_) => {}
                Err(e) => this.say(format!("presence directory: {e}")),
            },
        );
    }

    pub(super) fn add_contact(&mut self, text: &str, cx: &mut Context<Self>) {
        match ContactLink::parse(text.trim()) {
            Ok(link) => match self.net.add_contact(&self.shared, &link, now_ms()) {
                Ok(()) => {
                    self.say(format!("contact: added {}", if link.name.is_empty() { short_id(&link.user) } else { link.name.clone() }));
                    self.contact = Some(link.user.clone());
                    self.ui.focus = Focus::Dm;
                    self.refresh_contacts(cx);
                }
                Err(e) => self.say(format!("contact: {e}")),
            },
            Err(e) => self.say(format!("Not a contact link: {e}")),
        }
    }

    pub(super) fn send_dm(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(peer) = self.contact.clone() else { return self.say("Open a conversation first") };
        let (net, shared) = (self.net.clone(), self.shared.clone());
        self.net_task(cx, async move { net.send_text(&shared, &peer, &text, now_ms()).await }, |this, r, _| match r {
            Ok(_) => this.say("dm: sent"),
            Err(e) => this.say(format!("dm: not sent: {e}")),
        });
    }

    fn invite(&mut self, project: ProjectId, peer: UserId, cx: &mut Context<Self>) {
        let (net, shared, pid) = (self.net.clone(), self.shared.clone(), project.clone());
        self.net_task(cx, async move { net.invite_contact(&shared, &pid, &peer, EDITOR, now_ms()).await }, move |this, r, _| match r {
            Ok(_) => {
                let title = this.shared.read(|l| l.entry(&project).map(|e| e.title.clone())).unwrap_or_else(|| project.to_string());
                this.say(format!("invite: sent for {title}"))
            }
            Err(e) => this.say(format!("invite: not sent: {e}")),
        });
    }

    fn accept_card(&mut self, from: UserId, card: DirectInvite, cx: &mut Context<Self>) {
        let (net, shared, pid) = (self.net.clone(), self.shared.clone(), ProjectId::new(card.project.as_str()));
        self.say("Asking the host…");
        self.net_task(cx, async move { net.accept_invite(&shared, &from, &card, now_ms()).await }, move |this, r, cx| match r {
            Ok(Standing::Member(role)) => {
                this.selected = Some(pid);
                this.contacts_open = false;
                this.say(format!("join: in as {}", role_name(&role)));
                this.report_here(cx);
                this.sync_joined(cx);
            }
            Ok(Standing::Pending) => this.say("join: waiting for the host to let you in"),
            Ok(Standing::Banned) => this.say("join: you are banned from that project"),
            Ok(Standing::Out) => this.say("join: the host did not let you in"),
            Err(e) => this.say(format!("join refused: {e}")),
        });
    }

    fn open_conversation(&mut self, u: UserId, cx: &mut Context<Self>) {
        self.contact = Some(u);
        self.ui.focus = Focus::Dm;
        self.deliver(cx);
    }

    pub(super) fn contacts_pane(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let me = self.net.me();
        let now = now_ms();
        let c = self.shared.contacts();
        let book = c.book();
        let requests = c.requests();
        let mut main = div().id("contacts").flex_1().h_full().flex().flex_col().gap_2().p_3().overflow_y_scroll();
        main = main.child(div().text_xl().text_color(rgb(TEXT)).child("Contacts")).child(div().text_sm().text_color(rgb(DIM)).child(format!(
            "You are {} · {}",
            self.my_name,
            short_id(&me)
        )));

        // Your link.
        let uri = self.my_contact_link().to_uri();
        main = main.child(Self::heading("Your contact link: send it, or let them scan it")).child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .items_center()
                .child(self.button("copy-contact", "Copy my link", BUTTON_ON, cx, |t, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(t.my_contact_link().to_uri()));
                    t.say("Contact link copied");
                }))
                .child(self.button("qr-contact", if self.show_my_qr { "Hide QR" } else { "QR" }, BUTTON, cx, |t, _| t.show_my_qr = !t.show_my_qr))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(chunks(&uri, 72).first().cloned().unwrap_or_default()),
                ),
        );
        if self.show_my_qr
            && let Ok(q) = Qr::new(&uri)
        {
            main = main.child(Self::qr(&q));
        }

        // Add.
        main = main.child(Self::heading("Add a contact")).child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(div().flex_1().child(self.field(
                    "add-contact",
                    &self.ui.add_contact,
                    Focus::AddContact,
                    "Paste a weirdnet-contact:// link (Ctrl+V), Enter adds",
                    cx,
                )))
                .child(self.button("add-contact-btn", "Add", BUTTON, cx, |t, cx| {
                    let s = t.ui.add_contact.take();
                    t.ui.focus = Focus::None;
                    if !s.is_empty() {
                        t.add_contact(&s, cx);
                    }
                })),
        );

        // Online now.
        if self.directory.is_some() {
            let online = self.shared.online();
            main = main.child(Self::heading(format!("Online now ({})", online.len())));
            for o in online {
                let known = book.state_of(&o.user) == ContactState::Trusted;
                let mut row =
                    div().flex().flex_row().gap_2().items_center().child(div().text_sm().text_color(rgb(TEXT)).child(o.name.clone())).child(
                        div().text_xs().text_color(rgb(DIM)).child(format!("{} · {}", format!("{:?}", o.status).to_lowercase(), short_id(&o.user))),
                    );
                if !known {
                    let (u, n) = (o.user.clone(), o.name.clone());
                    row = row.child(self.button(eid(format!("trust-online-{}", o.user)), "Add", BUTTON, cx, move |t, cx| {
                        t.shared.contacts().trust(&u, &n, now_ms());
                        t.say(format!("contact: added {n}"));
                        t.refresh_contacts(cx);
                    }));
                }
                main = main.child(row);
            }
        }

        // Requests.
        if !requests.is_empty() {
            main = main.child(Self::heading(format!("Message requests ({})", requests.len())));
            for u in &requests {
                let first = c
                    .conversation(u)
                    .and_then(|cv| cv.entries().first().map(|e| if let Body::Text(t) = &e.msg.body { t.clone() } else { "an invite".into() }))
                    .unwrap_or_default();
                let (a, b, o) = (u.clone(), u.clone(), u.clone());
                main = main.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .items_center()
                        .child(div().text_sm().text_color(rgb(TEXT)).child(self.contact_name(u)))
                        .child(div().text_xs().text_color(rgb(DIM)).child(first))
                        .child(self.button(eid(format!("accept-{u}")), "Accept", OK, cx, move |t, cx| {
                            let n = t.contact_name(&a);
                            t.shared.contacts().trust(&a, &n, now_ms());
                            t.say(format!("contact: trusted {n}"));
                            t.open_conversation(a.clone(), cx);
                        }))
                        .child(self.button(eid(format!("open-req-{u}")), "Open", BUTTON, cx, move |t, cx| t.open_conversation(o.clone(), cx)))
                        .child(self.button(eid(format!("block-req-{u}")), "Block", NO, cx, move |t, _| {
                            t.shared.contacts().block(&b, now_ms());
                            t.say(format!("contact: blocked {}", short_id(&b)));
                        })),
                );
            }
        }

        // The list.
        let list: Vec<_> = book.list().filter(|k| !requests.contains(&k.user) && k.state != ContactState::Unknown).cloned().collect();
        main = main.child(Self::heading(format!("Contacts ({})", list.len())));
        if list.is_empty() {
            main = main.child(div().text_sm().text_color(rgb(DIM)).child("None yet: add someone by their contact link."));
        }
        for k in &list {
            let sel = self.contact.as_ref() == Some(&k.user);
            let unread = c
                .conversation(&k.user)
                .map(|cv| cv.entries().iter().filter(|e| e.msg.from != me && e.delivery == Delivery::Delivered).count())
                .unwrap_or(0);
            let state = match k.state {
                ContactState::Blocked if book.is_banned(&k.user) => "banned".to_string(),
                ContactState::Blocked => "blocked".to_string(),
                _ => presence_word(self.presences.get(&k.user)),
            };
            let mut row = div()
                .flex()
                .flex_row()
                .gap_2()
                .items_center()
                .px_2()
                .rounded_md()
                .bg(rgb(if sel { SELECTED } else { BG }))
                .child(div().text_sm().text_color(rgb(TEXT)).child(k.name.clone()))
                .child(div().text_xs().text_color(rgb(if state.starts_with("online") { OK_TEXT } else { DIM })).child(state));
            if unread > 0 {
                row = row.child(div().text_xs().text_color(rgb(OK_TEXT)).child(format!("{unread} new")));
            }
            let (m, b, r) = (k.user.clone(), k.user.clone(), k.user.clone());
            if k.state == ContactState::Blocked {
                if !book.is_banned(&k.user) {
                    row = row.child(self.button(eid(format!("unblock-{}", k.user)), "Unblock", BUTTON, cx, move |t, _| {
                        t.shared.contacts().unblock(&b, now_ms());
                        t.say(format!("contact: unblocked {}", short_id(&b)));
                    }));
                }
            } else {
                row = row
                    .child(self.button(eid(format!("msg-{}", k.user)), "Message", BUTTON, cx, move |t, cx| t.open_conversation(m.clone(), cx)))
                    .child(self.button(eid(format!("block-{}", k.user)), "Block", NO, cx, move |t, _| {
                        t.shared.contacts().block(&b, now_ms());
                        if t.contact.as_ref() == Some(&b) {
                            t.contact = None;
                        }
                        t.say(format!("contact: blocked {}", short_id(&b)));
                    }));
            }
            row = row.child(self.button(eid(format!("remove-{}", k.user)), "Remove", BUTTON, cx, move |t, _| {
                t.shared.contacts().remove(&r);
                if t.contact.as_ref() == Some(&r) {
                    t.contact = None;
                }
                t.say(format!("contact: removed {}", short_id(&r)));
            }));
            main = main.child(row);
        }

        // The conversation.
        let Some(peer) = self.contact.clone().filter(|u| book.state_of(u) != ContactState::Blocked) else { return main };
        main = main.child(Self::heading(format!("Conversation with {} · Enter sends", self.contact_name(&peer))));
        let entries = c.conversation(&peer).map(|cv| cv.entries().to_vec()).unwrap_or_default();
        for e in entries.iter().rev().take(60).collect::<Vec<_>>().into_iter().rev() {
            let mine = e.msg.from == me;
            let who = if mine { "you".to_string() } else { self.contact_name(&e.msg.from) };
            let mut head = div()
                .flex()
                .flex_row()
                .gap_2()
                .items_center()
                .child(div().text_sm().text_color(rgb(TEXT)).child(who))
                .child(div().text_xs().text_color(rgb(DIM)).child(collab_desktop::text::ago(e.msg.sent_ms, now)));
            if mine {
                head = head.child(
                    div().text_xs().text_color(rgb(if e.delivery == Delivery::Failed { FAILED_TEXT } else { DIM })).child(delivery_word(e.delivery)),
                );
            }
            let body = match &e.msg.body {
                Body::Text(t) => div().text_sm().text_color(rgb(TEXT)).child(t.clone()),
                Body::Invite(card) => {
                    let expired = card.expires_ms.is_some_and(|x| x <= now);
                    let line = format!(
                        "Invite to {} as {}{}",
                        invite_title(card).map(|t| format!("{t} ({})", card.project)).unwrap_or_else(|| card.project.clone()),
                        role_name(&RoleId::new(card.role.as_str())),
                        if expired { " (expired)" } else { "" }
                    );
                    // Join first, so it stays put whatever the project is called.
                    let mut d = div().flex().flex_row().gap_2().items_center();
                    let text = div().text_sm().text_color(rgb(OK_TEXT)).child(line);
                    let joined = self.shared.read(|l| l.entry(&ProjectId::new(card.project.as_str())).is_some());
                    if !mine && !expired && !joined && invite_link(&e.msg.from, card).is_some() {
                        let (from, card) = (e.msg.from.clone(), card.clone());
                        d = d.child(self.button(eid(format!("join-card-{:?}", e.msg.id)), "Join", OK, cx, move |t, cx| {
                            t.accept_card(from.clone(), card.clone(), cx)
                        }));
                    } else if joined && !mine {
                        d = d.child(div().text_xs().text_color(rgb(DIM)).child("you are in"));
                    }
                    d.child(text)
                }
            };
            main = main.child(div().flex().flex_col().gap(px(2.0)).py_1().border_b_1().border_color(rgb(LINE)).child(head).child(body));
        }
        main = main.child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(div().flex_1().child(self.field("dm", &self.ui.dm, Focus::Dm, "Write a message, Enter sends", cx)))
                .child(self.button("dm-send", "Send", BUTTON, cx, |t, cx| {
                    let s = t.ui.dm.take();
                    if !s.is_empty() {
                        t.send_dm(s, cx);
                    }
                })),
        );
        let hosted: Vec<(ProjectId, String)> =
            self.shared.read(|l| l.entries().iter().filter(|e| e.host == me).map(|e| (e.id.clone(), e.title.clone())).collect());
        if !hosted.is_empty() && book.state_of(&peer) == ContactState::Trusted {
            let mut row = div().flex().flex_row().flex_wrap().gap_1().child(div().text_xs().text_color(rgb(DIM)).child("Invite as Editor to:"));
            for (pid, title) in hosted {
                let u = peer.clone();
                row = row.child(self.button(eid(format!("invite-{pid}")), title, BUTTON, cx, move |t, cx| t.invite(pid.clone(), u.clone(), cx)));
            }
            main = main.child(row);
        }
        main
    }
}
