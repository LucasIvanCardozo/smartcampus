import 'package:shared_preferences/shared_preferences.dart';

/// Persists the session token so the student stays logged in across restarts.
class SessionStore {
  SessionStore(this._prefs);

  static const tokenKey = 'session_token';

  final SharedPreferences _prefs;

  String? readToken() => _prefs.getString(tokenKey);

  Future<void> saveToken(String token) => _prefs.setString(tokenKey, token);

  Future<void> clear() => _prefs.remove(tokenKey);
}
