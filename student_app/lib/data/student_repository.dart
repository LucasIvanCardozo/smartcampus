import 'package:flutter/foundation.dart';

import 'api_client.dart';
import 'models.dart';
import 'session_store.dart';

enum SessionStatus { checking, loggedOut, loggedIn }

/// Single source of truth for the session and the wallet data.
/// A 401 on any call ends the session; the UI listens and shows the login.
class StudentRepository extends ChangeNotifier {
  StudentRepository({required ApiClient api, required SessionStore store})
    // ignore: prefer_initializing_formals
    : _api = api,
      // ignore: prefer_initializing_formals
      _store = store;

  final ApiClient _api;
  final SessionStore _store;

  SessionStatus _status = SessionStatus.checking;
  Student? _student;
  String? _notice;

  SessionStatus get status => _status;

  /// Only set while [status] is [SessionStatus.loggedIn].
  Student? get student => _student;

  /// One-off message for the login screen (e.g. "session expired").
  String? get notice => _notice;

  /// On startup: validate a stored token with `/me`.
  Future<void> restoreSession() async {
    final token = _store.readToken();
    if (token == null) return _setLoggedOut();
    _api.token = token;
    try {
      _student = await _api.me();
      _status = SessionStatus.loggedIn;
      notifyListeners();
    } on UnauthorizedException {
      await _expire(notice: null);
    } on ApiException {
      // Server unreachable: ask to log in; keep the token for the next start.
      _api.token = null;
      _setLoggedOut();
    }
  }

  /// Throws [ApiException] (e.g. wrong credentials) with a Spanish message.
  Future<void> login(String email, String password) async {
    final result = await _api.login(email, password);
    await _store.saveToken(result.token);
    _api.token = result.token;
    _student = result.student;
    _notice = null;
    _status = SessionStatus.loggedIn;
    notifyListeners();
  }

  /// Best-effort server logout; the local session is always cleared.
  Future<void> logout() async {
    try {
      await _api.logout();
    } on ApiException {
      // Offline or server error: still log out locally.
    }
    await _expire(notice: 'Cerraste sesión correctamente.');
  }

  Future<Wallet> wallet() => _guard(_api.wallet);
  Future<MealPrice> mealPrice() => _guard(_api.mealPrice);
  Future<List<Movement>> movements() => _guard(_api.movements);
  Future<List<Order>> orders() => _guard(_api.orders);
  Future<Order> createOrder(String paymentMethod) =>
      _guard(() => _api.createOrder(paymentMethod));
  Future<Order> cancelOrder(String id) => _guard(() => _api.cancelOrder(id));
  Future<TopUpResult> topUp(int amountCents) =>
      _guard(() => _api.topUp(amountCents));

  Future<T> _guard<T>(Future<T> Function() call) async {
    try {
      return await call();
    } on UnauthorizedException {
      await _expire(notice: 'Tu sesión venció. Iniciá sesión de nuevo.');
      rethrow;
    }
  }

  Future<void> _expire({required String? notice}) async {
    await _store.clear();
    _api.token = null;
    _student = null;
    _notice = notice;
    _setLoggedOut();
  }

  void _setLoggedOut() {
    _status = SessionStatus.loggedOut;
    notifyListeners();
  }
}
