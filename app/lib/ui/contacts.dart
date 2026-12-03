import 'package:material_ui/material_ui.dart';
import 'package:collab_app/app.dart';
import 'package:collab_app/backend.dart';
import 'package:collab_app/ui/qr.dart';

/// Contacts, outside any project: your contact link, adding someone by theirs, the list with
/// presence and message requests, and one conversation at a time.
class ContactsTab extends StatefulWidget {
  const ContactsTab({super.key, required this.screen, required this.home});
  final Screen screen;
  final HomeState home;

  @override
  State<ContactsTab> createState() => _ContactsTabState();
}

class _ContactsTabState extends State<ContactsTab> {
  final add = TextEditingController();
  final text = TextEditingController();
  bool showQr = false;

  HomeState get h => widget.home;
  CollabBackend get be => h.be;

  @override
  Widget build(BuildContext context) {
    final s = widget.screen;
    final c = s.conversation;
    if (c != null) return conversation(c);
    return ListView(padding: const EdgeInsets.fromLTRB(12, 12, 12, 96), children: [
      Card(
        child: Padding(
          padding: const EdgeInsets.all(12),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text('You are ${s.name}', style: const TextStyle(fontWeight: FontWeight.bold)),
            const SizedBox(height: 4),
            const Text('Send your contact link to someone, or let them scan it.', style: TextStyle(color: dim)),
            Row(children: [
              TextButton(key: const Key('share-contact'), onPressed: () => h.widget.platform.share(s.contactLink), child: const Text('Share my link')),
              TextButton(key: const Key('contact-qr'), onPressed: () => setState(() => showQr = !showQr), child: Text(showQr ? 'Hide QR' : 'Show QR')),
            ]),
            if (showQr && s.contactQr != null) Center(child: QrView(qr: s.contactQr!)),
          ]),
        ),
      ),
      Row(children: [
        Expanded(
          child: TextField(
            key: const Key('add-contact-field'),
            controller: add,
            decoration: const InputDecoration(hintText: 'Paste a contact link'),
          ),
        ),
        TextButton(
          key: const Key('add-contact'),
          onPressed: () => h.act(() {
            be.addContact(add.text);
            add.clear();
          }),
          child: const Text('Add'),
        ),
      ]),
      if (s.online.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 8), child: Text('Online now: ${s.online.join(', ')}', style: const TextStyle(color: dim))),
      const SizedBox(height: 8),
      if (s.contacts.isEmpty) const Text('No contacts yet.', style: TextStyle(color: dim)),
      for (final ct in s.contacts)
        ListTile(
          key: Key('contact-${ct.user}'),
          title: Text(ct.name),
          subtitle: Text([
            if (ct.state == 'request') 'wants to write to you',
            if (ct.state == 'blocked') 'blocked',
            if (ct.presence.isNotEmpty) ct.presence,
            if (ct.last.isNotEmpty) ct.last,
          ].join(' · '), maxLines: 2, overflow: TextOverflow.ellipsis),
          trailing: ct.state == 'request'
              ? Row(mainAxisSize: MainAxisSize.min, children: [
                  TextButton(onPressed: () => h.act(() => be.acceptRequest(ct.user)), child: const Text('Accept')),
                  TextButton(onPressed: () => h.act(() => be.blockContact(ct.user, true)), child: const Text('Block')),
                ])
              : null,
          onTap: () => h.act(() => be.openConversation(ct.user)),
        ),
    ]);
  }

  Widget conversation(ConversationScreen c) {
    final s = widget.screen;
    return Column(children: [
      Row(children: [
        IconButton(key: const Key('back'), icon: const Icon(Icons.arrow_back), onPressed: () => h.act(() => be.openConversation(null))),
        Expanded(child: Text(c.name, style: const TextStyle(fontSize: 18))),
        if (c.request) TextButton(onPressed: () => h.act(() => be.acceptRequest(c.peer)), child: const Text('Accept')),
        if (c.inviteTo.isNotEmpty)
          PopupMenuButton<String>(
            key: const Key('invite-menu'),
            tooltip: 'Invite to a project',
            icon: const Icon(Icons.group_add),
            onSelected: (p) => h.later(() => be.invite(c.peer, p)),
            itemBuilder: (_) => [for (final p in c.inviteTo) PopupMenuItem(value: p.id, child: Text('Invite as Editor to ${p.title}'))],
          ),
        PopupMenuButton<String>(
          onSelected: (v) => h.act(() => be.blockContact(c.peer, v == 'block')),
          itemBuilder: (_) => const [PopupMenuItem(value: 'block', child: Text('Block')), PopupMenuItem(value: 'unblock', child: Text('Unblock'))],
        ),
      ]),
      Expanded(
        child: ListView(reverse: true, padding: const EdgeInsets.all(12), children: [
          for (final l in c.lines.reversed)
            Align(
              alignment: l.mine ? Alignment.centerRight : Alignment.centerLeft,
              child: Card(
                color: l.mine ? accent.withValues(alpha: 0.35) : panel,
                child: Padding(
                  padding: const EdgeInsets.all(10),
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(l.text),
                    if (l.mine) Text(l.delivery, style: const TextStyle(color: dim, fontSize: 11)),
                    if (l.invite != null && !l.mine)
                      TextButton(
                        key: Key('join-${l.id}'),
                        onPressed: () => h.later(() async {
                          await be.acceptInvite(c.peer, l.id);
                          h.go(AppTab.project);
                        }),
                        child: Text('Join ${l.invite!.title} as ${l.invite!.role}'),
                      ),
                  ]),
                ),
              ),
            ),
        ]),
      ),
      Row(children: [
        Expanded(
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: TextField(key: const Key('dm-field'), controller: text, decoration: const InputDecoration(hintText: 'Write a message'), onSubmitted: (_) => send(c)),
          ),
        ),
        TextButton(key: const Key('dm-send'), onPressed: () => send(c), child: const Text('Send')),
      ]),
      if (s.message.isNotEmpty) const SizedBox(height: 4),
    ]);
  }

  void send(ConversationScreen c) {
    final t = text.text;
    text.clear();
    h.later(() => be.sendText(c.peer, t));
  }
}
