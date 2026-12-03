import 'dart:async';
import 'dart:convert';

import 'package:http/http.dart' as http;
import 'package:material_ui/material_ui.dart';
import 'package:http/testing.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:student_app/data/api_client.dart';
import 'package:student_app/data/session_store.dart';
import 'package:student_app/data/student_repository.dart';
import 'package:student_app/ui/app.dart';

/// In-memory stand-in for the REST API, following the contract in the spec.
class FakeServer {
  int balanceCents = 2000000;
  int mealPriceCents = 450000;
  String validToken = 'tok-1';
  bool tokenExpired = false;
  List<Map<String, Object?>> movements = [];
  List<Map<String, Object?>> orders = [];

  /// When set, `POST /orders` waits for it (to test the in-flight state).
  Completer<void>? orderGate;
  final calls = <String>[];

  static const student = {
    'id': 'u-1',
    'dni': '40111222',
    'legajo': 'L-1001',
    'full_name': 'Ana Gómez',
    'email': 'ana@campus.edu',
  };

  http.Client get client => MockClient(_handle);

  http.Response _json(Object body, [int status = 200]) => http.Response.bytes(
    utf8.encode(jsonEncode(body)),
    status,
    headers: {'content-type': 'application/json'},
  );

  Future<http.Response> _handle(http.Request r) async {
    final route = '${r.method} ${r.url.path}';
    calls.add(route);
    if (route == 'POST /auth/login') {
      final body = jsonDecode(r.body) as Map<String, dynamic>;
      if (body['password'] != 'campus123') {
        return _json({
          'error': 'invalid_credentials',
          'message': 'Email o contraseña incorrectos',
        }, 401);
      }
      return _json({'token': validToken, 'student': student});
    }
    if (tokenExpired || r.headers['authorization'] != 'Bearer $validToken') {
      return _json({'error': 'unauthorized', 'message': 'Sesión vencida'}, 401);
    }
    switch (route) {
      case 'POST /auth/logout':
        return _json({'message': 'Sesión cerrada.'});
      case 'GET /me':
        return _json(student);
      case 'GET /wallet':
        return _json({'balance_cents': balanceCents, 'currency': 'ARS'});
      case 'GET /meal-price':
        return _json({'meal_price_cents': mealPriceCents, 'currency': 'ARS'});
      case 'GET /wallet/movements':
        return _json(movements);
      case 'GET /orders':
        return _json(orders);
      case 'POST /orders':
        return _createOrder(r);
      case 'POST /wallet/topup-simulated':
        final cents =
            (jsonDecode(r.body) as Map<String, dynamic>)['amount_cents'] as int;
        balanceCents += cents;
        return _json({
          'balance_cents': balanceCents,
          'movement': {
            'id': 'm-new',
            'kind': 'topup_simulated',
            'amount_cents': cents,
            'balance_after_cents': balanceCents,
            'created_at': '2026-05-04T16:00:00Z',
            'order_id': null,
          },
        });
    }
    final cancel = RegExp(r'^POST /orders/([^/]+)/cancel$').firstMatch(route);
    if (cancel != null) return _cancelOrder(cancel.group(1)!);
    return _json({'error': 'not_found', 'message': 'No existe'}, 404);
  }

  Future<http.Response> _createOrder(http.Request r) async {
    await orderGate?.future;
    final method =
        (jsonDecode(r.body) as Map<String, dynamic>)['payment_method']
            as String;
    if (method == 'wallet') {
      if (balanceCents < mealPriceCents) {
        return _json({
          'error': 'insufficient_balance',
          'message': 'Saldo insuficiente para pagar el pedido.',
        }, 409);
      }
      balanceCents -= mealPriceCents;
    }
    final order = {
      'id': 'o-${orders.length + 1}',
      'code': 'SC-7K4P2Q',
      'payment_method': method,
      'amount_cents': mealPriceCents,
      'currency': 'ARS',
      'status': method == 'wallet' ? 'paid' : 'pending_cash',
      'created_at': '2026-05-04T15:31:00Z',
      'valid_until': '2999-01-01T02:59:59Z',
      'redeemed_at': null,
      'cancelled_at': null,
    };
    orders = [order, ...orders];
    return _json(order, 201);
  }

  Future<http.Response> _cancelOrder(String id) async {
    final i = orders.indexWhere((o) => o['id'] == id);
    if (i < 0) {
      return _json({'error': 'order_not_found', 'message': 'No existe'}, 404);
    }
    final order = orders[i];
    if (order['status'] == 'redeemed' || order['status'] == 'cancelled') {
      return _json({
        'error': 'order_not_cancellable',
        'message': 'Este pedido ya fue retirado o cancelado.',
      }, 409);
    }
    if (order['payment_method'] == 'wallet') {
      balanceCents += order['amount_cents'] as int;
    }
    orders[i] = {
      ...order,
      'status': 'cancelled',
      'cancelled_at': '2026-05-04T16:00:00Z',
    };
    return _json(orders[i]);
  }
}

/// Builds the real app on top of [server]; returns the repository for asserts.
Future<StudentRepository> pumpApp(
  WidgetTester tester,
  FakeServer server, {
  String? storedToken,
}) async {
  tester.view.physicalSize = const Size(600, 1400);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  SharedPreferences.setMockInitialValues({SessionStore.tokenKey: ?storedToken});
  final repo = StudentRepository(
    api: ApiClient(baseUrl: 'http://test', client: server.client),
    store: SessionStore(await SharedPreferences.getInstance()),
  );
  await tester.pumpWidget(StudentApp(repository: repo));
  await tester.pumpAndSettle();
  return repo;
}

Future<void> login(WidgetTester tester, {String password = 'campus123'}) async {
  await tester.enterText(find.byKey(const Key('email')), 'ana@campus.edu');
  await tester.enterText(find.byKey(const Key('password')), password);
  await tester.tap(find.byKey(const Key('login-button')));
  await tester.pumpAndSettle();
}

/// Scrolls to [text] if needed, taps it and settles.
Future<void> tapText(WidgetTester tester, String text) async {
  final finder = find.text(text);
  await tester.scrollUntilVisible(
    finder,
    200,
    scrollable: find.byType(Scrollable).first,
  );
  await tester.tap(finder);
  await tester.pumpAndSettle();
}
