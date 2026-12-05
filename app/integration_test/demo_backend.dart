import 'package:collab_app/backend.dart';

/// Demo data for the store screenshots: a believable session and nothing from a real person. It implements the same
/// interface as the engine, so the screens are the app's own; every action is a no-op.
class DemoBackend implements CollabBackend {
  bool muted = false, withRequests = false;
  ConversationScreen? conversation;
  String message = '';

  static QrImage qr(int seed) {
    // A look-alike (three finder squares and a scatter of modules), not a scannable code.
    const w = 29;
    var x = seed;
    final dark = List<bool>.filled(w * w, false);
    for (var i = 0; i < dark.length; i++) {
      x = (x * 1103515245 + 12345) & 0x7fffffff;
      dark[i] = (x >> 16) % 3 != 0;
    }
    void finder(int r0, int c0) {
      for (var r = -1; r <= 7; r++) {
        for (var c = -1; c <= 7; c++) {
          final rr = r0 + r, cc = c0 + c;
          if (rr < 0 || cc < 0 || rr >= w || cc >= w) continue;
          final ring = r == 0 || r == 6 || c == 0 || c == 6;
          final core = r >= 2 && r <= 4 && c >= 2 && c <= 4;
          dark[rr * w + cc] = r >= 0 && r <= 6 && c >= 0 && c <= 6 && (ring || core);
        }
      }
    }
    finder(0, 0);
    finder(0, w - 7);
    finder(w - 7, 0);
    return QrImage(width: w, dark: dark);
  }

  TalkScreen get talk => TalkScreen(
        available: true,
        muted: muted,
        forced: false,
        pushToTalk: false,
        live: !muted,
        canTalk: true,
        deaf: false,
        canManage: true,
        allMuted: false,
        state: muted ? 'Mic: muted' : 'Mic: open',
        sent: BigInt.from(48210),
        people: const [
          TalkPerson(user: 'jonas', name: 'Jonas', state: 'mic on · talking', talking: true, volume: 1, micMuted: false),
          TalkPerson(user: 'priya', name: 'Priya', state: 'mic on', talking: false, volume: 0.8, micMuted: false),
          TalkPerson(user: 'sam', name: 'Sam', state: 'mic muted', talking: false, volume: 1, micMuted: true),
        ],
      );

  static const people = [
    PersonRow(user: 'maya', name: 'Maya (you)', role: 'Owner', apps: 'collab · drum machine', me: true, host: true),
    PersonRow(user: 'jonas', name: 'Jonas', role: 'Editor', apps: 'drum machine', me: false, host: false),
    PersonRow(user: 'priya', name: 'Priya', role: 'Engineer', apps: 'monitor', me: false, host: false),
    PersonRow(user: 'sam', name: 'Sam', role: 'Viewer', apps: 'collab', me: false, host: false),
  ];

  @override
  Screen screen() => Screen(
        me: 'maya',
        name: 'Maya',
        message: message,
        projects: [
          ProjectRow(id: 'p1', title: 'Night Drive', hosted: true, role: 'Owner', selected: true, waiting: withRequests ? 1 : 0, questions: withRequests ? 1 : 0),
          const ProjectRow(id: 'p2', title: 'Basement Tapes', hosted: false, role: 'Editor', selected: false, waiting: 0, questions: 0),
          const ProjectRow(id: 'p3', title: 'Dub Sessions', hosted: true, role: 'Owner', selected: false, waiting: 0, questions: 0),
          const ProjectRow(id: 'p4', title: 'Rooftop Loops', hosted: false, role: 'Viewer', selected: false, waiting: 0, questions: 0),
        ],
        waitingFor: const [],
        project: ProjectScreen(
          id: 'p1',
          title: 'Night Drive',
          hosted: true,
          role: 'Owner',
          host: 'you',
          link: withRequests ? 'weirdnet-songnotes://join/k7Qp2xWm9dLr' : null,
          qr: withRequests ? qr(7) : null,
          links: withRequests ? const [LinkRow(invite: 'i1', line: 'Editor · approve · in 1 d', live: true)] : const [],
          pending: withRequests ? const [PersonRow(user: 'lena', name: 'Lena', role: 'Editor', apps: 'drum machine', me: false, host: false)] : const [],
          people: people,
          questions: withRequests ? const [QuestionRow(index: 0, line: 'Jonas asks to record your audio (vocals)')] : const [],
          grants: const [GrantRow(index: 0, line: 'Priya may record your audio (vocals) · always', mine: true)],
          chat: const [
            ChatLine(id: 'c1', author: 'Jonas', text: 'Kick is hitting hard on the new loop', ago: '12 min', mine: false, mentionsMe: false, deleted: false),
            ChatLine(id: 'c2', author: 'Maya', text: 'Nice. Try the pitch plugin on the snare', ago: '10 min', mine: true, mentionsMe: false, deleted: false),
            ChatLine(id: 'c3', author: 'Priya', text: '@Maya levels look good from here', ago: '6 min', mine: false, mentionsMe: true, deleted: false),
            ChatLine(id: 'c4', author: 'Jonas', text: 'Recording the chorus take in two', ago: '2 min', mine: false, mentionsMe: false, deleted: false),
            ChatLine(id: 'c5', author: 'Maya', text: 'Ready when you are', ago: 'now', mine: true, mentionsMe: false, deleted: false),
          ],
          talk: talk,
        ),
        contacts: const [
          ContactRow(user: 'jonas', name: 'Jonas', state: 'trusted', presence: 'online', last: 'Come play'),
          ContactRow(user: 'priya', name: 'Priya', state: 'trusted', presence: 'online', last: 'Levels look good'),
          ContactRow(user: 'lena', name: 'Lena', state: 'request', presence: '', last: ''),
          ContactRow(user: 'sam', name: 'Sam', state: 'trusted', presence: '', last: 'See you Friday'),
        ],
        conversation: conversation,
        contactLink: 'weirdnet-contact://maya-4f9c2a',
        contactQr: qr(11),
        online: const ['jonas', 'priya'],
      );

  @override
  Screen? screenIfChanged() => screen();
  @override
  List<Notice> takeNotices() => const [];
  @override
  void select(String? project) {}
  @override
  void openConversation(String? user) {
    conversation = user == null
        ? null
        : const ConversationScreen(peer: 'jonas', name: 'Jonas', request: false, trusted: true, lines: [
            DmLine(id: 'm1', mine: false, text: 'Come play on Night Drive tonight?', delivery: 'read', invite: InviteCard(project: 'p1', title: 'Night Drive', role: 'Editor')),
            DmLine(id: 'm2', mine: true, text: 'Yes, joining now', delivery: 'read', invite: null),
            DmLine(id: 'm3', mine: false, text: 'Great, the kick loop is ready', delivery: 'read', invite: null),
            DmLine(id: 'm4', mine: true, text: 'Nice. I will add a snare pass', delivery: 'delivered', invite: null),
          ], inviteTo: []);
  }

  @override
  String createProject(String title) => 'p1';
  @override
  String newLink(String kind) => '';
  @override
  void showLink(String invite) {}
  @override
  void revokeLink(String invite) {}
  @override
  void decide(String user, bool approve) {}
  @override
  Future<String> openLink(String text) async => 'pending';
  @override
  Future<void> answer(int index, String answer) async {}
  @override
  Future<void> revokeGrant(int index) async {}
  @override
  Future<void> sayChat(String text) async {}
  @override
  Future<void> react(String msg, String reaction, bool add) async {}
  @override
  void setRole(String user, String role) {}
  @override
  void kick(String user) {}
  @override
  void addContact(String link) {}
  @override
  void acceptRequest(String user) {}
  @override
  void blockContact(String user, bool blocked) {}
  @override
  Future<void> sendText(String user, String text) async {}
  @override
  Future<void> invite(String user, String project) async {}
  @override
  Future<void> acceptInvite(String user, String msg) async {}
  @override
  void setMicMuted(bool m) => muted = m;
  @override
  void setPushToTalk(bool enabled) {}
  @override
  void setPressed(bool pressed) {}
  @override
  void setDeaf(bool deaf) {}
  @override
  void setVolume(String user, double gain) {}
  @override
  void typeVolume(String user, String text) {}
  @override
  List<RoleChoice> assignableRoles() => const [RoleChoice(id: 'editor', name: 'Editor'), RoleChoice(id: 'viewer', name: 'Viewer')];
  @override
  Future<void> muteMic(String? user, bool m) async {}
  @override
  String versionLabel() => 'v1.1.0';
  @override
  String versionAbout() => 'SongNotes collab 1.1.0';
}
