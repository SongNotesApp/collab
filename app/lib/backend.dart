import 'package:collab_app/src/rust/api.dart' as api;
import 'package:collab_app/src/rust/api.dart' show Screen, Notice;

export 'package:collab_app/src/rust/api.dart'
    show
        Screen,
        Notice,
        ProjectRow,
        ProjectScreen,
        PersonRow,
        QuestionRow,
        GrantRow,
        LinkRow,
        ChatLine,
        TalkScreen,
        TalkPerson,
        ContactRow,
        ConversationScreen,
        DmLine,
        InviteCard,
        QrImage,
        RoleChoice;

/// Everything the UI asks of the collab engine. The app uses [RustBackend]; widget tests use a
/// fake. Dart holds no rules: every decision is the Rust driver's.
abstract class CollabBackend {
  Screen screen();

  /// The screen, or null when nothing changed since the last call.
  Screen? screenIfChanged();
  List<Notice> takeNotices();
  void select(String? project);
  void openConversation(String? user);
  String createProject(String title);
  String newLink(String kind);
  void showLink(String invite);
  void revokeLink(String invite);
  void decide(String user, bool approve);
  Future<String> openLink(String text);
  Future<void> answer(int index, String answer);
  Future<void> revokeGrant(int index);
  Future<void> sayChat(String text);
  Future<void> react(String msg, String reaction, bool add);
  void setRole(String user, String role);
  void kick(String user);
  void addContact(String link);
  void acceptRequest(String user);
  void blockContact(String user, bool blocked);
  Future<void> sendText(String user, String text);
  Future<void> invite(String user, String project);
  Future<void> acceptInvite(String user, String msg);
  void setMicMuted(bool muted);
  void setPushToTalk(bool enabled);
  void setPressed(bool pressed);
  void setDeaf(bool deaf);
  void setVolume(String user, double gain);
  void typeVolume(String user, String text);
  List<api.RoleChoice> assignableRoles();
  Future<void> muteMic(String? user, bool muted);

  /// The small version text (`v1.0.1 · 1a2b3c4`) and its About text, stamped when the Rust side was built.
  String versionLabel();
  String versionAbout();
}

/// The real engine, through flutter_rust_bridge.
class RustBackend implements CollabBackend {
  @override
  Screen screen() => api.screen();
  @override
  Screen? screenIfChanged() => api.screenIfChanged();
  @override
  List<Notice> takeNotices() => api.takeNotices();
  @override
  void select(String? project) => api.select(project: project);
  @override
  void openConversation(String? user) => api.openConversation(user: user);
  @override
  String createProject(String title) => api.createProject(title: title);
  @override
  String newLink(String kind) => api.newLink(kind: kind);
  @override
  void showLink(String invite) => api.showLink(invite: invite);
  @override
  void revokeLink(String invite) => api.revokeLink(invite: invite);
  @override
  void decide(String user, bool approve) => api.decide(user: user, approve: approve);
  @override
  Future<String> openLink(String text) => api.openLink(text: text);
  @override
  Future<void> answer(int index, String answer) => api.answer(index: index, answer: answer);
  @override
  Future<void> revokeGrant(int index) => api.revokeGrant(index: index);
  @override
  Future<void> sayChat(String text) => api.sayChat(text: text);
  @override
  Future<void> react(String msg, String reaction, bool add) => api.react(msg: msg, reaction: reaction, add: add);
  @override
  void setRole(String user, String role) => api.setRole(user: user, role: role);
  @override
  void kick(String user) => api.kick(user: user);
  @override
  void addContact(String link) => api.addContact(link: link);
  @override
  void acceptRequest(String user) => api.acceptRequest(user: user);
  @override
  void blockContact(String user, bool blocked) => api.blockContact(user: user, blocked: blocked);
  @override
  Future<void> sendText(String user, String text) => api.sendText(user: user, text: text);
  @override
  Future<void> invite(String user, String project) => api.invite(user: user, project: project);
  @override
  Future<void> acceptInvite(String user, String msg) => api.acceptInvite(user: user, msg: msg);
  @override
  void setMicMuted(bool muted) => api.setMicMuted(muted: muted);
  @override
  void setPushToTalk(bool enabled) => api.setPushToTalk(enabled: enabled);
  @override
  void setPressed(bool pressed) => api.setPressed(pressed: pressed);
  @override
  void setDeaf(bool deaf) => api.setDeaf(deaf: deaf);
  @override
  void setVolume(String user, double gain) => api.setVolume(user: user, gain: gain);
  @override
  void typeVolume(String user, String text) => api.typeVolume(user: user, text: text);
  @override
  List<api.RoleChoice> assignableRoles() => api.assignableRoles();
  @override
  Future<void> muteMic(String? user, bool muted) => api.muteMic(user: user, muted: muted);
  @override
  String versionLabel() => api.versionLabel();
  @override
  String versionAbout() => api.versionAbout();
}
