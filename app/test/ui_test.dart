import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:collab_app/app.dart';
import 'package:collab_app/backend.dart';
import 'package:collab_app/platform.dart';

/// A backend that records calls and holds a little state, so the UI is tested without the engine.
class FakeBackend implements CollabBackend {
  @override
  Screen? screenIfChanged() => screen();
  final List<String> calls = [];
  bool muted = true;
  bool ptt = false;
  bool pressed = false;
  bool hosted = true;
  bool project = true;
  String? link;
  List<QuestionRow> questions = [];
  List<PersonRow> pending = [];
  List<ContactRow> contacts = [];
  ConversationScreen? conversation;
  List<Notice> notices = [];
  String message = '';

  TalkScreen get talk => TalkScreen(
        available: true,
        muted: muted,
        forced: false,
        pushToTalk: ptt,
        live: !muted && (!ptt || pressed),
        canTalk: true,
        deaf: false,
        canManage: hosted,
        allMuted: false,
        state: muted ? 'Mic: muted' : 'Mic: open',
        sent: BigInt.zero,
        people: const [TalkPerson(user: 'bob', name: 'Bob', state: 'mic on', talking: false, volume: 1, micMuted: false)],
      );

  @override
  Screen screen() => Screen(
        me: 'me',
        name: 'Me',
        message: message,
        projects: [
          if (project) ProjectRow(id: 'p1', title: 'Jam', hosted: hosted, role: 'Host', selected: true, waiting: pending.length, questions: questions.length),
        ],
        waitingFor: const [],
        project: project
            ? ProjectScreen(
                id: 'p1',
                title: 'Jam',
                hosted: hosted,
                role: 'Host',
                host: 'you',
                link: link,
                qr: link == null ? null : QrImage(width: 21, dark: List.filled(21 * 21, true)),
                links: link == null ? const [] : const [LinkRow(invite: 'i1', line: 'Editor · approve · in 1 d', live: true)],
                pending: pending,
                people: const [
                  PersonRow(user: 'me', name: 'you', role: 'Owner', apps: 'collab', me: true, host: true),
                  PersonRow(user: 'bob', name: 'Bob', role: 'Editor', apps: 'collab', me: false, host: false),
                ],
                questions: questions,
                grants: const [],
                chat: const [ChatLine(id: 'c1', author: 'Bob', text: 'ready?', ago: 'now', mine: false, mentionsMe: true, deleted: false)],
                talk: talk,
              )
            : null,
        contacts: contacts,
        conversation: conversation,
        contactLink: 'weirdnet-contact://me',
        contactQr: QrImage(width: 21, dark: List.filled(21 * 21, false)),
        online: const [],
      );

  @override
  List<Notice> takeNotices() {
    final n = notices;
    notices = [];
    return n;
  }

  @override
  void select(String? p) => calls.add('select $p');
  @override
  void openConversation(String? user) {
    calls.add('conversation $user');
    conversation = user == null
        ? null
        : ConversationScreen(peer: user, name: 'Bob', request: false, trusted: true, lines: const [
            DmLine(id: 'm1', mine: false, text: 'come play', delivery: 'read', invite: InviteCard(project: 'p2', title: 'Demo', role: 'Editor')),
          ], inviteTo: const []);
  }

  @override
  String createProject(String title) {
    calls.add('create $title');
    return 'p1';
  }

  @override
  String newLink(String kind) {
    calls.add('link $kind');
    link = 'weirdnet-songnotes://join/xyz';
    return link!;
  }

  @override
  void showLink(String invite) => calls.add('show $invite');
  @override
  void revokeLink(String invite) {
    calls.add('revoke $invite');
    link = null;
  }

  @override
  void decide(String user, bool approve) {
    calls.add('decide $user $approve');
    pending = [];
  }

  @override
  Future<String> openLink(String text) async {
    calls.add('open $text');
    return text.startsWith('weirdnet-contact') ? 'contact' : 'pending';
  }

  @override
  Future<void> answer(int index, String answer) async {
    calls.add('answer $index $answer');
    questions = [];
  }

  @override
  Future<void> revokeGrant(int index) async => calls.add('revoke grant $index');
  @override
  Future<void> sayChat(String text) async => calls.add('say $text');
  @override
  Future<void> react(String msg, String reaction, bool add) async => calls.add('react $msg $reaction');
  @override
  void setRole(String user, String role) => calls.add('role $user $role');
  @override
  void kick(String user) => calls.add('kick $user');
  @override
  void addContact(String link) => calls.add('add $link');
  @override
  void acceptRequest(String user) => calls.add('accept $user');
  @override
  void blockContact(String user, bool blocked) => calls.add('block $user $blocked');
  @override
  Future<void> sendText(String user, String text) async => calls.add('dm $user $text');
  @override
  Future<void> invite(String user, String project) async => calls.add('invite $user $project');
  @override
  Future<void> acceptInvite(String user, String msg) async => calls.add('join card $user $msg');
  @override
  void setMicMuted(bool m) {
    calls.add('mic ${m ? 'muted' : 'open'}');
    muted = m;
  }

  @override
  void setPushToTalk(bool enabled) {
    calls.add('ptt $enabled');
    ptt = enabled;
  }

  @override
  void setPressed(bool p) {
    calls.add('pressed $p');
    pressed = p;
  }

  @override
  void setDeaf(bool deaf) => calls.add('deaf $deaf');
  @override
  void setVolume(String user, double gain) => calls.add('volume $user $gain');
  @override
  void typeVolume(String user, String text) => calls.add('type volume $user $text');
  @override
  List<RoleChoice> assignableRoles() => const [
        RoleChoice(id: 'editor', name: 'Editor'),
        RoleChoice(id: 'engineer', name: 'Engineer'),
        RoleChoice(id: 'viewer', name: 'Viewer'),
        RoleChoice(id: 'listener', name: 'Listener'),
      ];
  @override
  Future<void> muteMic(String? user, bool m) async => calls.add('mute mic $user $m');
  @override
  String versionLabel() => 'v9.9.9 · fake';
  @override
  String versionAbout() => '9.9.9 · build fake';
}

Future<(FakeBackend, FakePlatform)> pump(WidgetTester t, {FakeBackend? be}) async {
  final b = be ?? FakeBackend();
  final p = FakePlatform();
  await t.pumpWidget(CollabApp(backend: b, platform: p, pollInterval: const Duration(milliseconds: 50)));
  await t.pump();
  return (b, p);
}

void main() {
  testWidgets('the build\'s version shows small in the header, with About on a long press', (t) async {
    await pump(t);
    expect(find.text('v9.9.9 · fake'), findsOneWidget);
    final tip = t.widget<Tooltip>(find.ancestor(of: find.byKey(const Key('version')), matching: find.byType(Tooltip)));
    expect(tip.message, 'About: SongNotes collab 9.9.9 · build fake');
  });

  testWidgets('a selected project opens on its tab with the mic button first, muted', (t) async {
    final (be, _) = await pump(t);
    expect(find.text('Unmute mic'), findsOneWidget);
    expect(find.text('Mic: muted'), findsOneWidget);
    await t.tap(find.byKey(const Key('mic-button')));
    await t.pump();
    expect(be.calls, contains('mic open'));
    expect(find.descendant(of: find.byKey(const Key('mic-button')), matching: find.text('Mute mic')), findsOneWidget);
    await t.tap(find.byKey(const Key('mic-button')));
    await t.pump();
    expect(be.calls.last, 'mic muted');
  });

  testWidgets('push to talk: holding the mic button talks, letting go stops', (t) async {
    final (be, _) = await pump(t);
    await t.tap(find.byKey(const Key('ptt')));
    await t.pump();
    be.muted = false;
    await t.pump(const Duration(milliseconds: 60));
    expect(find.text('Hold to talk'), findsOneWidget);
    final g = await t.startGesture(t.getCenter(find.byKey(const Key('mic-button'))));
    await t.pump();
    expect(be.calls, contains('pressed true'));
    expect(find.text('Talking'), findsOneWidget);
    await g.up();
    await t.pump();
    expect(be.calls.last, 'pressed false');
  });

  testWidgets('the talkback service follows the open project and the mic', (t) async {
    final (be, p) = await pump(t);
    await t.pump(const Duration(milliseconds: 60));
    expect(p.calls, contains('service Talkback in Jam: mic muted'));
    be.setMicMuted(false);
    await t.pump(const Duration(milliseconds: 60));
    expect(p.calls.last, 'service Talkback in Jam: mic live');
    be.project = false;
    await t.pump(const Duration(milliseconds: 60));
    expect(p.calls.last, 'service off');
  });

  testWidgets('a consent question arrives as a notification and is answered once', (t) async {
    final be = FakeBackend()
      ..questions = [const QuestionRow(index: 0, line: 'Eng asks to record your audio (guitar)')]
      ..notices = [const Notice(kind: 'consent', key: 'consent:p1', title: 'Permission asked in Jam', body: 'Eng asks to record your audio (guitar)')];
    final (_, p) = await pump(t, be: be);
    await t.pump(const Duration(milliseconds: 60));
    expect(p.calls, contains('notify Permission asked in Jam: Eng asks to record your audio (guitar)'));
    expect(find.text('Eng asks to record your audio (guitar)'), findsOneWidget);
    await t.tap(find.byKey(const Key('always-0')));
    await t.pump(const Duration(milliseconds: 60));
    expect(be.calls, contains('answer 0 always'));
    expect(find.text('Eng asks to record your audio (guitar)'), findsNothing);
    // told once only
    expect(p.calls.where((c) => c.startsWith('notify')).length, 1);
  });

  testWidgets('a join request is let in from the project screen', (t) async {
    final be = FakeBackend()..pending = [const PersonRow(user: 'carl', name: 'Carl', role: '', apps: '', me: false, host: false)];
    await pump(t, be: be);
    expect(find.text('Carl asks to join'), findsOneWidget);
    await t.tap(find.byKey(const Key('approve-carl')));
    await t.pump();
    expect(be.calls, contains('decide carl true'));
    expect(find.text('Carl asks to join'), findsNothing);
  });

  testWidgets('a link is made with its QR code, and revoked', (t) async {
    final (be, _) = await pump(t);
    await t.scrollUntilVisible(find.byKey(const Key('link-editor')), 200, scrollable: find.byType(Scrollable).first);
    await t.tap(find.byKey(const Key('link-editor')));
    await t.pump();
    expect(be.calls, contains('link editor'));
    expect(find.text('weirdnet-songnotes://join/xyz'), findsOneWidget);
    expect(find.byType(CustomPaint), findsWidgets);
    await t.scrollUntilVisible(find.text('Revoke'), 200, scrollable: find.byType(Scrollable).first);
    await t.tap(find.text('Revoke'));
    await t.pump();
    expect(be.calls, contains('revoke i1'));
    expect(find.text('weirdnet-songnotes://join/xyz'), findsNothing);
  });

  testWidgets('contacts: a message request is accepted, a conversation sends and its invite joins', (t) async {
    final be = FakeBackend()
      ..project = false
      ..contacts = [const ContactRow(user: 'bob', name: 'Bob', state: 'request', presence: '', last: 'hi')];
    await pump(t, be: be);
    expect(find.text('Contacts'), findsWidgets);
    expect(find.textContaining('wants to write to you'), findsOneWidget);
    await t.tap(find.text('Accept'));
    await t.pump();
    expect(be.calls, contains('accept bob'));
    await t.tap(find.text('Bob'));
    await t.pump();
    expect(find.text('come play'), findsOneWidget);
    await t.enterText(find.byKey(const Key('dm-field')), 'on my way');
    await t.tap(find.byKey(const Key('dm-send')));
    await t.pump();
    expect(be.calls, contains('dm bob on my way'));
    await t.tap(find.byKey(const Key('join-m1')));
    await t.pump();
    expect(be.calls, contains('join card bob m1'));
  });

  testWidgets('adding a contact by link, and a contact link opened from outside', (t) async {
    final be = FakeBackend()..project = false;
    final (_, p) = await pump(t, be: be);
    await t.enterText(find.byKey(const Key('add-contact-field')), 'weirdnet-contact://bob');
    await t.tap(find.byKey(const Key('add-contact')));
    await t.pump();
    expect(be.calls, contains('add weirdnet-contact://bob'));
    p.linkHandler!('weirdnet-songnotes://join/abc');
    await t.pump();
    expect(be.calls, contains('open weirdnet-songnotes://join/abc'));
  });

  testWidgets('projects: make one and join with a link', (t) async {
    final be = FakeBackend()..project = false;
    await pump(t, be: be);
    await t.tap(find.text('Projects'));
    await t.pump();
    await t.enterText(find.byKey(const Key('new-title')), 'Demo');
    await t.tap(find.byKey(const Key('create')));
    await t.pump();
    expect(be.calls, contains('create Demo'));
    await t.tap(find.text('Projects'));
    await t.pump();
    await t.enterText(find.byKey(const Key('join-field')), 'weirdnet-songnotes://join/abc');
    await t.tap(find.byKey(const Key('join')));
    await t.pump();
    expect(be.calls, contains('open weirdnet-songnotes://join/abc'));
  });

  testWidgets('chat shows a mention and sends', (t) async {
    final (be, _) = await pump(t);
    await t.tap(find.text('Chat'));
    await t.pump();
    expect(find.text('ready?'), findsOneWidget);
    await t.enterText(find.byKey(const Key('chat-field')), 'yes');
    await t.tap(find.byKey(const Key('chat-send')));
    await t.pump();
    expect(be.calls, contains('say yes'));
  });

  testWidgets('a host mutes one person and sets their volume', (t) async {
    final (be, _) = await pump(t);
    await t.scrollUntilVisible(find.byKey(const Key('person-bob')), 200, scrollable: find.byType(Scrollable).first);
    await t.tap(find.descendant(of: find.byKey(const Key('person-bob')), matching: find.text('Mute mic')));
    await t.pump();
    expect(be.calls, contains('mute mic bob true'));
    await t.tap(find.byTooltip('Mute for me'));
    await t.pump();
    expect(be.calls, contains('volume bob 0.0'));
  });

  testWidgets('a volume is typed beside the slider', (t) async {
    final (be, _) = await pump(t);
    await t.scrollUntilVisible(find.byKey(const Key('volume-bob')), 200, scrollable: find.byType(Scrollable).first);
    expect(find.descendant(of: find.byKey(const Key('volume-bob')), matching: find.text('100')), findsOneWidget);
    await t.enterText(find.byKey(const Key('volume-bob')), '80');
    await t.testTextInput.receiveAction(TextInputAction.done);
    await t.pump();
    expect(be.calls, contains('type volume bob 80'));
    expect(find.byType(Slider), findsWidgets, reason: 'the slider stays');
  });

  testWidgets('a host picks a role from the list', (t) async {
    final (be, _) = await pump(t);
    await t.scrollUntilVisible(find.byKey(const Key('role-bob')), 200, scrollable: find.byType(Scrollable).first);
    expect(find.descendant(of: find.byKey(const Key('role-bob')), matching: find.text('Editor')), findsOneWidget);
    await t.tap(find.byKey(const Key('role-bob')));
    await t.pumpAndSettle();
    await t.tap(find.text('Listener').last);
    await t.pumpAndSettle();
    expect(be.calls, contains('role bob listener'));
  });

  testWidgets('serviceText says nothing without a project', (t) async {
    final be = FakeBackend()..project = false;
    expect(serviceText(be.screen()), isNull);
    be.project = true;
    expect(serviceText(be.screen()), 'Talkback in Jam: mic muted');
  });
}
