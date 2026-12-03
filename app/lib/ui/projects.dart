import 'package:material_ui/material_ui.dart';
import 'package:collab_app/app.dart';
import 'package:collab_app/backend.dart';

/// Your projects (hosted and joined), making one and joining with a link.
class ProjectsTab extends StatefulWidget {
  const ProjectsTab({super.key, required this.screen, required this.home});
  final Screen screen;
  final HomeState home;

  @override
  State<ProjectsTab> createState() => _ProjectsTabState();
}

class _ProjectsTabState extends State<ProjectsTab> {
  final title = TextEditingController();
  final link = TextEditingController();

  HomeState get h => widget.home;

  @override
  Widget build(BuildContext context) {
    final s = widget.screen;
    return ListView(padding: const EdgeInsets.fromLTRB(12, 12, 12, 96), children: [
      Row(children: [
        Expanded(child: TextField(key: const Key('new-title'), controller: title, decoration: const InputDecoration(hintText: 'New project name'))),
        TextButton(
          key: const Key('create'),
          onPressed: () => h.act(() {
            h.be.createProject(title.text);
            title.clear();
            h.go(AppTab.project);
          }),
          child: const Text('Create'),
        ),
      ]),
      Row(children: [
        Expanded(child: TextField(key: const Key('join-field'), controller: link, decoration: const InputDecoration(hintText: 'Paste a join link'))),
        TextButton(
          key: const Key('join'),
          onPressed: () {
            final l = link.text;
            link.clear();
            h.openLink(l);
          },
          child: const Text('Join'),
        ),
      ]),
      for (final w in s.waitingFor) ListTile(title: Text(w), subtitle: const Text('Waiting for the host to let you in')),
      const SizedBox(height: 8),
      if (s.projects.isEmpty) const Text('No projects yet: make one, or join with a link.', style: TextStyle(color: dim)),
      for (final p in s.projects)
        ListTile(
          key: Key('project-${p.id}'),
          selected: p.selected,
          title: Text(p.title),
          subtitle: Text([
            p.hosted ? 'You host' : p.role,
            if (p.waiting > 0) '${p.waiting} waiting',
            if (p.questions > 0) '${p.questions} question${p.questions == 1 ? '' : 's'} for you',
          ].join(' · ')),
          onTap: () => h.act(() {
            h.be.select(p.id);
            h.go(AppTab.project);
          }),
        ),
    ]);
  }
}
