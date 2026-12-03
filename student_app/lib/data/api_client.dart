import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;

import 'models.dart';

/// Base URL of the REST API. Override with `--dart-define=API_URL=...`.
/// On Android use `adb reverse tcp:8080 tcp:8080` to reach the host's API.
const defaultApiUrl = String.fromEnvironment(
  'API_URL',
  defaultValue: 'http://localhost:8080',
);

/// Any failed call. [message] is Spanish text that can be shown to the user.
class ApiException implements Exception {
  ApiException(this.message, {this.statusCode, this.code});

  final String message;
  final int? statusCode;

  /// The API's `error` code (e.g. `invalid_credentials`), when present.
  final String? code;

  @override
  String toString() => 'ApiException($statusCode, $code): $message';
}

/// HTTP 401: missing, invalid or expired token (or bad login credentials).
class UnauthorizedException extends ApiException {
  UnauthorizedException(super.message, {super.code}) : super(statusCode: 401);
}

/// Stateless-ish wrapper over the REST contract. Holds only the bearer [token].
class ApiClient {
  ApiClient({String? baseUrl, http.Client? client})
    : _baseUrl = baseUrl ?? defaultApiUrl,
      _client = client ?? http.Client();

  final String _baseUrl;
  final http.Client _client;
  String? token;

  Future<LoginResult> login(String email, String password) => _call(
    'POST',
    '/auth/login',
    (json) => LoginResult.fromJson(json as Map<String, dynamic>),
    body: {'email': email, 'password': password},
  );

  /// Server-side logout (2xx = done). An already-expired session (401) also
  /// counts as done.
  Future<void> logout() async {
    try {
      await _send('POST', '/auth/logout');
    } on UnauthorizedException {
      // Nothing left to invalidate.
    }
  }

  Future<Student> me() => _call(
    'GET',
    '/me',
    (json) => Student.fromJson(json as Map<String, dynamic>),
  );

  Future<Wallet> wallet() => _call(
    'GET',
    '/wallet',
    (json) => Wallet.fromJson(json as Map<String, dynamic>),
  );

  Future<MealPrice> mealPrice() => _call(
    'GET',
    '/meal-price',
    (json) => MealPrice.fromJson(json as Map<String, dynamic>),
  );

  Future<TopUpResult> topUp(int amountCents) => _call(
    'POST',
    '/wallet/topup-simulated',
    (json) => TopUpResult.fromJson(json as Map<String, dynamic>),
    body: {'amount_cents': amountCents},
  );

  Future<List<Movement>> movements() =>
      _call('GET', '/wallet/movements', (json) {
        return [
          for (final m in json as List<dynamic>)
            Movement.fromJson(m as Map<String, dynamic>),
        ];
      });

  Future<List<Order>> orders() => _call('GET', '/orders', (json) {
    return [
      for (final o in json as List<dynamic>)
        Order.fromJson(o as Map<String, dynamic>),
    ];
  });

  /// [paymentMethod] is `wallet` or `cash`. A wallet order with too little
  /// balance fails with code `insufficient_balance` (HTTP 409).
  Future<Order> createOrder(String paymentMethod) => _call(
    'POST',
    '/orders',
    (json) => Order.fromJson(json as Map<String, dynamic>),
    body: {'payment_method': paymentMethod},
  );

  Future<Order> cancelOrder(String id) => _call(
    'POST',
    '/orders/$id/cancel',
    (json) => Order.fromJson(json as Map<String, dynamic>),
  );

  /// [_send] plus parsing; an unexpected payload shape becomes [ApiException].
  Future<T> _call<T>(
    String method,
    String path,
    T Function(Object? json) parse, {
    Map<String, Object?>? body,
  }) async {
    final json = await _send(method, path, body: body);
    try {
      return parse(json);
    } on FormatException {
      throw _unexpectedResponse();
    } on TypeError {
      throw _unexpectedResponse();
    }
  }

  ApiException _unexpectedResponse() =>
      ApiException('El servidor devolvió una respuesta inesperada.');

  /// Sends the request and returns the decoded JSON body (null if empty).
  /// Every failure is mapped to [ApiException] / [UnauthorizedException].
  Future<Object?> _send(
    String method,
    String path, {
    Map<String, Object?>? body,
  }) async {
    final request = http.Request(method, Uri.parse('$_baseUrl$path'))
      ..headers['accept'] = 'application/json';
    if (token != null) request.headers['authorization'] = 'Bearer $token';
    if (body != null) {
      request.headers['content-type'] = 'application/json; charset=UTF-8';
      request.body = jsonEncode(body);
    }

    final http.Response response;
    try {
      response = await http.Response.fromStream(
        await _client.send(request).timeout(const Duration(seconds: 15)),
      );
    } on SocketException {
      throw _connectionError();
    } on http.ClientException {
      throw _connectionError();
    } on TimeoutException {
      throw _connectionError();
    }

    // The API sends `application/json` without charset; `response.body` would
    // decode it as latin1, so decode the bytes as UTF-8 ourselves.
    final text = utf8.decode(response.bodyBytes, allowMalformed: true);
    Object? json;
    try {
      json = text.isEmpty ? null : jsonDecode(text);
    } on FormatException {
      json = null;
    }

    final status = response.statusCode;
    if (status >= 200 && status < 300) {
      return json;
    }
    final error = json is Map<String, dynamic>
        ? json
        : const <String, dynamic>{};
    final message = error['message'] as String?;
    final code = error['error'] as String?;
    if (status == 401) {
      throw UnauthorizedException(
        message ?? 'Tu sesión venció. Iniciá sesión de nuevo.',
        code: code,
      );
    }
    throw ApiException(
      message ?? 'Error del servidor (código $status).',
      statusCode: status,
      code: code,
    );
  }

  ApiException _connectionError() => ApiException(
    'No se pudo conectar con el servidor. Revisá tu conexión e intentá de nuevo.',
  );
}
