import 'package:flutter/widgets.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'data/api_client.dart';
import 'data/session_store.dart';
import 'data/student_repository.dart';
import 'ui/app.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final repository = StudentRepository(
    api: ApiClient(),
    store: SessionStore(await SharedPreferences.getInstance()),
  );
  runApp(StudentApp(repository: repository));
}
