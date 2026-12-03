import 'package:flutter_test/flutter_test.dart';
import 'package:student_app/data/models.dart';

void main() {
  test('Student.fromJson', () {
    final s = Student.fromJson({
      'id': 'u-1',
      'dni': '40111222',
      'legajo': 'L-1001',
      'full_name': 'Ana Gómez',
      'email': 'ana@campus.edu',
    });
    expect(s.id, 'u-1');
    expect(s.dni, '40111222');
    expect(s.legajo, 'L-1001');
    expect(s.fullName, 'Ana Gómez');
    expect(s.email, 'ana@campus.edu');
  });

  test('LoginResult.fromJson parses token and nested student', () {
    final r = LoginResult.fromJson({
      'token': 'abc',
      'student': {
        'id': 'u-1',
        'dni': '40111222',
        'legajo': 'L-1001',
        'full_name': 'Ana Gómez',
        'email': 'ana@campus.edu',
      },
    });
    expect(r.token, 'abc');
    expect(r.student.fullName, 'Ana Gómez');
  });

  test('Wallet.fromJson', () {
    final w = Wallet.fromJson({'balance_cents': 2000000, 'currency': 'ARS'});
    expect(w.balanceCents, 2000000);
    expect(w.currency, 'ARS');
  });

  test('MealPrice.fromJson', () {
    final m = MealPrice.fromJson({
      'meal_price_cents': 450000,
      'currency': 'ARS',
    });
    expect(m.mealPriceCents, 450000);
    expect(m.currency, 'ARS');
  });

  group('Movement.fromJson', () {
    test('parses UTC date and null operation_id', () {
      final m = Movement.fromJson({
        'id': 'm-1',
        'kind': 'topup_simulated',
        'amount_cents': 100000,
        'balance_after_cents': 2100000,
        'created_at': '2026-05-04T15:30:00Z',
        'operation_id': null,
      });
      expect(m.kind, 'topup_simulated');
      expect(m.amountCents, 100000);
      expect(m.balanceAfterCents, 2100000);
      expect(m.createdAt, DateTime.utc(2026, 5, 4, 15, 30));
      expect(m.createdAt.isUtc, isTrue);
      expect(m.operationId, isNull);
    });

    test('keeps negative amounts and operation id', () {
      final m = Movement.fromJson({
        'id': 'm-2',
        'kind': 'purchase',
        'amount_cents': -450000,
        'balance_after_cents': 1650000,
        'created_at': '2026-05-04T15:31:00.123456Z',
        'operation_id': 'op-1',
      });
      expect(m.amountCents, -450000);
      expect(m.operationId, 'op-1');
    });
  });

  group('Purchase.fromJson', () {
    test('pending delivery', () {
      final p = Purchase.fromJson({
        'id': 'p-1',
        'created_at': '2026-05-04T15:31:00Z',
        'amount_cents': 450000,
        'payment_method': 'wallet',
        'status': 'completed',
        'meal_delivered_at': null,
      });
      expect(p.amountCents, 450000);
      expect(p.paymentMethod, 'wallet');
      expect(p.status, 'completed');
      expect(p.mealDeliveredAt, isNull);
      expect(p.delivered, isFalse);
    });

    test('delivered', () {
      final p = Purchase.fromJson({
        'id': 'p-2',
        'created_at': '2026-05-04T15:31:00Z',
        'amount_cents': 450000,
        'payment_method': 'cash',
        'status': 'completed',
        'meal_delivered_at': '2026-05-04T15:32:00Z',
      });
      expect(p.mealDeliveredAt, DateTime.utc(2026, 5, 4, 15, 32));
      expect(p.delivered, isTrue);
    });
  });

  test('TopUpResult.fromJson', () {
    final t = TopUpResult.fromJson({
      'balance_cents': 2500000,
      'movement': {
        'id': 'm-3',
        'kind': 'topup_simulated',
        'amount_cents': 500000,
        'balance_after_cents': 2500000,
        'created_at': '2026-05-04T16:00:00Z',
        'operation_id': null,
      },
    });
    expect(t.balanceCents, 2500000);
    expect(t.movement.amountCents, 500000);
  });

  test('missing field throws FormatException', () {
    expect(() => Wallet.fromJson({'currency': 'ARS'}), throwsFormatException);
  });
}
