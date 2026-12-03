import 'package:material_ui/material_ui.dart';

import '../data/student_repository.dart';
import 'home_screen.dart';
import 'login_screen.dart';

/// Root widget: shows login or home depending on the session, and drops any
/// pushed screens when the session ends (logout or a 401 anywhere).
class StudentApp extends StatefulWidget {
  const StudentApp({super.key, required this.repository});

  final StudentRepository repository;

  @override
  State<StudentApp> createState() => _StudentAppState();
}

class _StudentAppState extends State<StudentApp> {
  final _navigatorKey = GlobalKey<NavigatorState>();

  @override
  void initState() {
    super.initState();
    widget.repository.addListener(_onSessionChanged);
    widget.repository.restoreSession();
  }

  @override
  void dispose() {
    widget.repository.removeListener(_onSessionChanged);
    super.dispose();
  }

  void _onSessionChanged() {
    if (widget.repository.status == SessionStatus.loggedOut) {
      _navigatorKey.currentState?.popUntil((route) => route.isFirst);
    }
  }

  @override
  Widget build(BuildContext context) {
    final repo = widget.repository;
    return MaterialApp(
      title: 'SmartCampus',
      debugShowCheckedModeBanner: false,
      navigatorKey: _navigatorKey,
      theme: ThemeData(
        useMaterial3: true,
        colorScheme: ColorScheme.fromSeed(seedColor: const Color(0xFF1B5E8C)),
      ),
      home: ListenableBuilder(
        listenable: repo,
        builder: (context, _) => switch (repo.status) {
          SessionStatus.checking => const Scaffold(
            body: Center(child: CircularProgressIndicator()),
          ),
          SessionStatus.loggedOut => LoginScreen(
            key: const ValueKey('login'),
            repository: repo,
          ),
          SessionStatus.loggedIn => HomeScreen(
            key: const ValueKey('home'),
            repository: repo,
          ),
        },
      ),
    );
  }
}
