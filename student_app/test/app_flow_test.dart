import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:student_app/data/session_store.dart';
import 'package:student_app/format.dart';

import 'support/fake_server.dart';

void main() {
  group('login', () {
    testWidgets('shows the API error message and stays on login', (t) async {
      final server = FakeServer();
      await pumpApp(t, server);
      expect(find.byKey(const Key('login-button')), findsOneWidget);

      await login(t, password: 'wrong');

      expect(find.text('Email o contraseña incorrectos'), findsOneWidget);
      expect(find.byKey(const Key('login-button')), findsOneWidget);
    });

    testWidgets('shows a loading state while the request is in flight', (
      t,
    ) async {
      final server = FakeServer();
      await pumpApp(t, server);
      await t.enterText(find.byKey(const Key('email')), 'ana@campus.edu');
      await t.enterText(find.byKey(const Key('password')), 'campus123');
      await t.tap(find.byKey(const Key('login-button')));
      await t.pump();
      expect(find.byType(CircularProgressIndicator), findsOneWidget);
      await t.pumpAndSettle();
    });

    testWidgets('success goes to home and stores the token', (t) async {
      final server = FakeServer();
      await pumpApp(t, server);
      await login(t);
      expect(find.text('Hola, Ana'), findsOneWidget);
      final prefs = await SharedPreferences.getInstance();
      expect(prefs.getString(SessionStore.tokenKey), 'tok-1');
    });
  });

  group('session restore', () {
    testWidgets('valid stored token skips login (validated with /me)', (
      t,
    ) async {
      final server = FakeServer();
      await pumpApp(t, server, storedToken: 'tok-1');
      expect(find.text('Hola, Ana'), findsOneWidget);
      expect(server.calls.first, 'GET /me');
    });

    testWidgets('rejected stored token lands on login and is cleared', (
      t,
    ) async {
      final server = FakeServer()..tokenExpired = true;
      await pumpApp(t, server, storedToken: 'tok-1');
      expect(find.byKey(const Key('login-button')), findsOneWidget);
      final prefs = await SharedPreferences.getInstance();
      expect(prefs.getString(SessionStore.tokenKey), isNull);
    });
  });

  group('home', () {
    testWidgets('shows formatted balance, meal price and coverage', (t) async {
      final server = FakeServer()
        ..balanceCents = 2000000
        ..mealPriceCents = 450000;
      await pumpApp(t, server, storedToken: 'tok-1');
      expect(find.text(r'$ 20.000,00'), findsOneWidget);
      expect(find.text(r'$ 4.500,00'), findsOneWidget);
      expect(find.text('Tu saldo alcanza para una vianda'), findsOneWidget);
    });

    testWidgets('warns when balance does not cover a vianda', (t) async {
      final server = FakeServer()..balanceCents = 100000;
      await pumpApp(t, server, storedToken: 'tok-1');
      expect(find.text(r'$ 1.000,00'), findsOneWidget);
      expect(find.textContaining('Saldo insuficiente'), findsOneWidget);
      expect(find.textContaining(r'$ 3.500,00'), findsOneWidget);
    });

    testWidgets('pull to refresh reloads the balance', (t) async {
      final server = FakeServer();
      await pumpApp(t, server, storedToken: 'tok-1');
      server.balanceCents = 3000000;
      await t.fling(find.byType(ListView).first, const Offset(0, 400), 1000);
      await t.pumpAndSettle();
      expect(find.text(r'$ 30.000,00'), findsOneWidget);
    });

    testWidgets('401 while loading sends the user back to login', (t) async {
      final server = FakeServer();
      await pumpApp(t, server, storedToken: 'tok-1');
      server.tokenExpired = true;
      await t.fling(find.byType(ListView).first, const Offset(0, 400), 1000);
      await t.pumpAndSettle();
      expect(find.byKey(const Key('login-button')), findsOneWidget);
    });
  });

  group('credential', () {
    testWidgets('shows name, DNI, legajo, QR and instruction', (t) async {
      await pumpApp(t, FakeServer(), storedToken: 'tok-1');
      await tapText(t, 'Credencial digital');
      expect(find.text('Ana Gómez'), findsOneWidget);
      expect(find.textContaining('40111222'), findsWidgets);
      expect(find.textContaining('L-1001'), findsOneWidget);
      expect(find.byKey(const Key('credential-qr')), findsOneWidget);
      expect(find.text('Mostrá este código en caja'), findsOneWidget);
    });
  });

  group('top-up', () {
    testWidgets('is clearly a simulation and updates the balance', (t) async {
      final server = FakeServer()..balanceCents = 100000;
      await pumpApp(t, server, storedToken: 'tok-1');
      await tapText(t, 'Cargar saldo');

      expect(find.text('Carga simulada'), findsOneWidget);
      expect(
        find.text('SIMULACIÓN — no se realiza ningún cobro real'),
        findsOneWidget,
      );

      await t.tap(find.text(r'$ 5.000'));
      await t.pump();
      await t.tap(find.byKey(const Key('topup-button')));
      await t.pumpAndSettle();

      // Confirmation dialog first: nothing charged yet.
      expect(find.byType(AlertDialog), findsOneWidget);
      expect(server.calls.contains('POST /wallet/topup-simulated'), isFalse);
      await tapText(t, 'Confirmar');

      expect(server.balanceCents, 600000);
      expect(find.text('Carga simulada exitosa'), findsOneWidget);
      expect(find.text(r'$ 6.000,00'), findsWidgets);
      // Banner stays visible after success.
      expect(
        find.text('SIMULACIÓN — no se realiza ningún cobro real'),
        findsOneWidget,
      );
    });

    testWidgets('custom amount is validated and cancel does not call API', (
      t,
    ) async {
      final server = FakeServer();
      await pumpApp(t, server, storedToken: 'tok-1');
      await t.tap(find.text('Cargar saldo'));
      await t.pumpAndSettle();

      await t.tap(find.byKey(const Key('topup-button')));
      await t.pump();
      expect(find.text('Ingresá un importe'), findsOneWidget);

      await t.enterText(find.byKey(const Key('custom-amount')), '60000');
      await t.tap(find.byKey(const Key('topup-button')));
      await t.pump();
      expect(find.textContaining('máximo'), findsOneWidget);

      await t.enterText(find.byKey(const Key('custom-amount')), '1500');
      await t.tap(find.byKey(const Key('topup-button')));
      await t.pumpAndSettle();
      await tapText(t, 'Cancelar');
      expect(server.calls.contains('POST /wallet/topup-simulated'), isFalse);
      expect(server.balanceCents, 2000000);
    });
  });

  group('movements', () {
    testWidgets('lists kind, signed amount, balance after and date', (t) async {
      final server = FakeServer()
        ..movements = [
          {
            'id': 'm1',
            'kind': 'purchase',
            'amount_cents': -450000,
            'balance_after_cents': 1550000,
            'created_at': '2026-05-04T15:30:00Z',
            'operation_id': 'op',
          },
          {
            'id': 'm2',
            'kind': 'topup_simulated',
            'amount_cents': 500000,
            'balance_after_cents': 2000000,
            'created_at': '2026-05-03T10:00:00Z',
            'operation_id': null,
          },
        ];
      await pumpApp(t, server, storedToken: 'tok-1');
      await tapText(t, 'Movimientos');
      expect(find.text('Compra de vianda'), findsOneWidget);
      expect(find.text(r'-$ 4.500,00'), findsOneWidget);
      expect(find.textContaining(r'$ 15.500,00'), findsOneWidget);
      expect(find.text('Carga simulada'), findsOneWidget);
      expect(find.text(r'+$ 5.000,00'), findsOneWidget);
      expect(
        find.textContaining(formatDateTime(DateTime.utc(2026, 5, 4, 15, 30))),
        findsOneWidget,
      );
    });

    testWidgets('empty state', (t) async {
      await pumpApp(t, FakeServer(), storedToken: 'tok-1');
      await tapText(t, 'Movimientos');
      expect(find.text('Todavía no tenés movimientos'), findsOneWidget);
    });
  });

  group('purchases', () {
    testWidgets('lists date, amount, method, status and delivery', (t) async {
      final server = FakeServer()
        ..purchases = [
          {
            'id': 'p1',
            'created_at': '2026-05-04T15:31:00Z',
            'amount_cents': 450000,
            'payment_method': 'wallet',
            'status': 'completed',
            'meal_delivered_at': '2026-05-04T15:32:00Z',
          },
          {
            'id': 'p2',
            'created_at': '2026-05-03T12:00:00Z',
            'amount_cents': 450000,
            'payment_method': 'cash',
            'status': 'completed',
            'meal_delivered_at': null,
          },
        ];
      await pumpApp(t, server, storedToken: 'tok-1');
      await tapText(t, 'Mis compras');
      expect(find.text(r'$ 4.500,00'), findsNWidgets(2));
      expect(find.textContaining('Billetera'), findsOneWidget);
      expect(find.textContaining('Efectivo'), findsOneWidget);
      expect(find.textContaining('Completada'), findsNWidgets(2));
      expect(find.text('Entregada'), findsOneWidget);
      expect(find.text('Pendiente de entrega'), findsOneWidget);
      expect(
        find.textContaining(formatDateTime(DateTime.utc(2026, 5, 4, 15, 31))),
        findsOneWidget,
      );
    });
  });

  group('help', () {
    testWidgets('static FAQ covers counter, insufficient balance, simulation', (
      t,
    ) async {
      await pumpApp(t, FakeServer(), storedToken: 'tok-1');
      await tapText(t, 'Ayuda');
      expect(find.textContaining('caja'), findsWidgets);
      expect(find.textContaining('saldo insuficiente'), findsWidgets);
      expect(find.textContaining('simulad'), findsWidgets);
      expect(find.textContaining('Contacto'), findsWidgets);
    });
  });

  group('logout', () {
    testWidgets('confirm → calls /auth/logout, clears token, shows login', (
      t,
    ) async {
      final server = FakeServer();
      await pumpApp(t, server, storedToken: 'tok-1');
      await tapText(t, 'Cerrar sesión');
      expect(find.byType(AlertDialog), findsOneWidget);
      await t.tap(find.widgetWithText(FilledButton, 'Cerrar sesión'));
      await t.pumpAndSettle();

      expect(server.calls, contains('POST /auth/logout'));
      expect(find.byKey(const Key('login-button')), findsOneWidget);
      final prefs = await SharedPreferences.getInstance();
      expect(prefs.getString(SessionStore.tokenKey), isNull);
    });

    testWidgets('cancel keeps the session', (t) async {
      final server = FakeServer();
      await pumpApp(t, server, storedToken: 'tok-1');
      await t.tap(find.text('Cerrar sesión'));
      await t.pumpAndSettle();
      await tapText(t, 'Cancelar');
      expect(server.calls, isNot(contains('POST /auth/logout')));
      expect(find.text('Hola, Ana'), findsOneWidget);
    });

    testWidgets('401 on a pushed screen returns to login', (t) async {
      final server = FakeServer();
      await pumpApp(t, server, storedToken: 'tok-1');
      server.tokenExpired = true;
      await tapText(t, 'Mis compras');
      expect(find.byKey(const Key('login-button')), findsOneWidget);
      expect(find.text('Mis compras'), findsNothing);
    });
  });
}
