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
    test('parses UTC date and null order_id', () {
      final m = Movement.fromJson({
        'id': 'm-1',
        'kind': 'topup_simulated',
        'amount_cents': 100000,
        'balance_after_cents': 2100000,
        'created_at': '2026-05-04T15:30:00Z',
        'order_id': null,
      });
      expect(m.kind, 'topup_simulated');
      expect(m.amountCents, 100000);
      expect(m.balanceAfterCents, 2100000);
      expect(m.createdAt, DateTime.utc(2026, 5, 4, 15, 30));
      expect(m.createdAt.isUtc, isTrue);
      expect(m.orderId, isNull);
    });

    test('keeps negative amounts and operation id', () {
      final m = Movement.fromJson({
        'id': 'm-2',
        'kind': 'purchase',
        'amount_cents': -450000,
        'balance_after_cents': 1650000,
        'created_at': '2026-05-04T15:31:00.123456Z',
        'order_id': 'op-1',
      });
      expect(m.amountCents, -450000);
      expect(m.orderId, 'op-1');
    });
  });

  group('Order.fromJson', () {
    Map<String, dynamic> json({
      String status = 'paid',
      String validUntil = '2999-01-01T02:59:59Z',
      String? redeemedAt,
      String? cancelledAt,
    }) => {
      'id': 'o-1',
      'code': 'SC-7K4P2Q',
      'payment_method': 'wallet',
      'amount_cents': 450000,
      'currency': 'ARS',
      'status': status,
      'created_at': '2026-05-04T15:31:00Z',
      'valid_until': validUntil,
      'redeemed_at': redeemedAt,
      'cancelled_at': cancelledAt,
    };

    test('open wallet order', () {
      final o = Order.fromJson(json());
      expect(o.id, 'o-1');
      expect(o.code, 'SC-7K4P2Q');
      expect(o.paymentMethod, 'wallet');
      expect(o.amountCents, 450000);
      expect(o.currency, 'ARS');
      expect(o.status, 'paid');
      expect(o.createdAt, DateTime.utc(2026, 5, 4, 15, 31));
      expect(o.validUntil, DateTime.utc(2999, 1, 1, 2, 59, 59));
      expect(o.redeemedAt, isNull);
      expect(o.cancelledAt, isNull);
      expect(o.isOpen, isTrue);
      expect(o.displayStatus, 'paid');
    });

    test('redeemed and cancelled are not open', () {
      final r = Order.fromJson(
        json(status: 'redeemed', redeemedAt: '2026-05-04T15:40:00Z'),
      );
      expect(r.redeemedAt, DateTime.utc(2026, 5, 4, 15, 40));
      expect(r.isOpen, isFalse);
      final c = Order.fromJson(
        json(status: 'cancelled', cancelledAt: '2026-05-04T15:45:00Z'),
      );
      expect(c.cancelledAt, DateTime.utc(2026, 5, 4, 15, 45));
      expect(c.isOpen, isFalse);
    });

    test('server-reported or elapsed validity is expired, not open', () {
      expect(Order.fromJson(json(status: 'expired')).isOpen, isFalse);
      final late = Order.fromJson(
        json(status: 'pending_cash', validUntil: '2020-01-01T00:00:00Z'),
      );
      expect(late.isOpen, isFalse);
      expect(late.displayStatus, 'expired');
    });

    test('missing field throws FormatException', () {
      expect(() => Order.fromJson({'id': 'o'}), throwsFormatException);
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
        'order_id': null,
      },
    });
    expect(t.balanceCents, 2500000);
    expect(t.movement.amountCents, 500000);
  });

  test('missing field throws FormatException', () {
    expect(() => Wallet.fromJson({'currency': 'ARS'}), throwsFormatException);
  });
}
