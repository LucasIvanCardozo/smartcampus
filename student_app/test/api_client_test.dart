import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:student_app/data/api_client.dart';

http.Response jsonResponse(Object body, int status) => http.Response.bytes(
  utf8.encode(jsonEncode(body)),
  status,
  // Like axum: no charset on purpose.
  headers: {'content-type': 'application/json'},
);

ApiClient clientFor(MockClientHandler handler, {String? token}) =>
    ApiClient(baseUrl: 'http://api.test', client: MockClient(handler))
      ..token = token;

void main() {
  group('requests', () {
    test('login posts JSON credentials without auth header', () async {
      late http.Request seen;
      final api = clientFor((r) async {
        seen = r;
        return jsonResponse({
          'token': 't-1',
          'student': {
            'id': 'u',
            'dni': '1',
            'legajo': 'L',
            'full_name': 'Ana Gómez',
            'email': 'a@b.c',
          },
        }, 200);
      });
      final result = await api.login('a@b.c', 'secret');
      expect(seen.method, 'POST');
      expect(seen.url.toString(), 'http://api.test/auth/login');
      expect(jsonDecode(seen.body), {'email': 'a@b.c', 'password': 'secret'});
      expect(seen.headers['content-type'], contains('application/json'));
      expect(seen.headers.containsKey('authorization'), isFalse);
      expect(result.token, 't-1');
      expect(result.student.fullName, 'Ana Gómez');
    });

    test('authenticated GETs send the bearer token', () async {
      final seen = <http.Request>[];
      final api = clientFor((r) async {
        seen.add(r);
        return switch (r.url.path) {
          '/wallet' => jsonResponse({
            'balance_cents': 1,
            'currency': 'ARS',
          }, 200),
          '/meal-price' => jsonResponse({
            'meal_price_cents': 2,
            'currency': 'ARS',
          }, 200),
          _ => jsonResponse(<Object>[], 200),
        };
      }, token: 'tok');
      expect((await api.wallet()).balanceCents, 1);
      expect((await api.mealPrice()).mealPriceCents, 2);
      expect(await api.movements(), isEmpty);
      expect(await api.orders(), isEmpty);
      expect(seen.map((r) => r.url.path), [
        '/wallet',
        '/meal-price',
        '/wallet/movements',
        '/orders',
      ]);
      expect(
        seen.every((r) => r.headers['authorization'] == 'Bearer tok'),
        isTrue,
      );
    });

    test('me, topUp and logout hit the contract endpoints', () async {
      final seen = <http.Request>[];
      final api = clientFor((r) async {
        seen.add(r);
        switch (r.url.path) {
          case '/me':
            return jsonResponse({
              'id': 'u',
              'dni': '1',
              'legajo': 'L',
              'full_name': 'Ana',
              'email': 'a@b.c',
            }, 200);
          case '/wallet/topup-simulated':
            return jsonResponse({
              'balance_cents': 700,
              'movement': {
                'id': 'm',
                'kind': 'topup_simulated',
                'amount_cents': 500,
                'balance_after_cents': 700,
                'created_at': '2026-05-04T16:00:00Z',
                'order_id': null,
              },
            }, 200);
          default:
            return jsonResponse({'message': 'Sesión cerrada.'}, 200);
        }
      }, token: 'tok');
      expect((await api.me()).fullName, 'Ana');
      final top = await api.topUp(500);
      expect(top.balanceCents, 700);
      expect(jsonDecode(seen[1].body), {'amount_cents': 500});
      expect(seen[1].method, 'POST');
      await api.logout();
      expect(seen[2].method, 'POST');
      expect(seen[2].url.path, '/auth/logout');
    });
  });

  group('orders', () {
    Map<String, Object?> orderJson(String status) => {
      'id': 'o-1',
      'code': 'SC-7K4P2Q',
      'payment_method': 'cash',
      'amount_cents': 450000,
      'currency': 'ARS',
      'status': status,
      'created_at': '2026-05-04T15:31:00Z',
      'valid_until': '2999-01-01T02:59:59Z',
      'redeemed_at': null,
      'cancelled_at': null,
    };

    test('createOrder posts the payment method and parses the 201', () async {
      late http.Request seen;
      final api = clientFor((r) async {
        seen = r;
        return jsonResponse(orderJson('pending_cash'), 201);
      }, token: 'tok');
      final o = await api.createOrder('cash');
      expect(seen.method, 'POST');
      expect(seen.url.path, '/orders');
      expect(jsonDecode(seen.body), {'payment_method': 'cash'});
      expect(o.code, 'SC-7K4P2Q');
      expect(o.status, 'pending_cash');
    });

    test(
      'createOrder maps 409 insufficient_balance with its message',
      () async {
        final api = clientFor(
          (r) async => jsonResponse({
            'error': 'insufficient_balance',
            'message': 'Saldo insuficiente.',
          }, 409),
          token: 'tok',
        );
        expect(
          () => api.createOrder('wallet'),
          throwsA(
            isA<ApiException>()
                .having((e) => e.code, 'code', 'insufficient_balance')
                .having((e) => e.message, 'message', 'Saldo insuficiente.')
                .having((e) => e.statusCode, 'status', 409),
          ),
        );
      },
    );

    test('cancelOrder posts to /orders/{id}/cancel', () async {
      late http.Request seen;
      final api = clientFor((r) async {
        seen = r;
        return jsonResponse(orderJson('cancelled'), 200);
      }, token: 'tok');
      final o = await api.cancelOrder('o-1');
      expect(seen.method, 'POST');
      expect(seen.url.path, '/orders/o-1/cancel');
      expect(o.status, 'cancelled');
    });
  });

  group('error mapping', () {
    test('401 maps to UnauthorizedException with API message', () async {
      final api = clientFor(
        (r) async => jsonResponse({
          'error': 'unauthorized',
          'message': 'Sesión inválida',
        }, 401),
      );
      await expectLater(
        api.wallet(),
        throwsA(
          isA<UnauthorizedException>().having(
            (e) => e.message,
            'message',
            'Sesión inválida',
          ),
        ),
      );
    });

    test(
      '401 without a JSON body still maps to UnauthorizedException',
      () async {
        final api = clientFor((r) async => http.Response('', 401));
        await expectLater(api.wallet(), throwsA(isA<UnauthorizedException>()));
      },
    );

    test(
      'error JSON message is surfaced (UTF-8 even without charset)',
      () async {
        final api = clientFor(
          (r) async => jsonResponse({
            'error': 'invalid_amount',
            'message': 'Importe inválido: máximo',
          }, 400),
        );
        await expectLater(
          api.topUp(1),
          throwsA(
            isA<ApiException>()
                .having((e) => e.message, 'message', 'Importe inválido: máximo')
                .having((e) => e.code, 'code', 'invalid_amount')
                .having((e) => e.statusCode, 'statusCode', 400)
                .having((e) => e is UnauthorizedException, 'not 401', isFalse),
          ),
        );
      },
    );

    test('non-JSON error falls back to a generic Spanish message', () async {
      final api = clientFor((r) async => http.Response('boom', 500));
      await expectLater(
        api.wallet(),
        throwsA(
          isA<ApiException>().having(
            (e) => e.message,
            'message',
            contains('500'),
          ),
        ),
      );
    });

    test('network failure maps to a connection message', () async {
      final api = clientFor((r) async => throw const SocketException('down'));
      await expectLater(
        api.wallet(),
        throwsA(
          isA<ApiException>().having(
            (e) => e.message,
            'message',
            contains('conectar'),
          ),
        ),
      );
    });

    test('malformed success payload maps to ApiException', () async {
      final api = clientFor((r) async => jsonResponse({'nope': 1}, 200));
      await expectLater(api.wallet(), throwsA(isA<ApiException>()));
    });

    test('logout tolerates a 401 (already expired)', () async {
      final api = clientFor((r) async => http.Response('', 401), token: 'x');
      await api.logout();
    });
  });
}
