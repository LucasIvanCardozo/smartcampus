import 'package:flutter_test/flutter_test.dart';
import 'package:student_app/format.dart';

void main() {
  group('formatMoney', () {
    test('formats cents as ARS with thousands dots and decimal comma', () {
      expect(formatMoney(450000), r'$ 4.500,00');
      expect(formatMoney(0), r'$ 0,00');
      expect(formatMoney(5), r'$ 0,05');
      expect(formatMoney(123456789), r'$ 1.234.567,89');
    });

    test('negative amounts get a leading minus', () {
      expect(formatMoney(-450000), r'-$ 4.500,00');
    });
  });

  group('formatSignedMoney', () {
    test('credits get +, debits get -', () {
      expect(formatSignedMoney(500000), r'+$ 5.000,00');
      expect(formatSignedMoney(-450000), r'-$ 4.500,00');
    });
  });

  test('formatDateTime converts UTC to local time', () {
    final utc = DateTime.utc(2026, 5, 4, 15, 30);
    final l = utc.toLocal();
    String two(int n) => n.toString().padLeft(2, '0');
    expect(
      formatDateTime(utc),
      '${two(l.day)}/${two(l.month)}/${l.year} ${two(l.hour)}:${two(l.minute)}',
    );
  });

  test('labels are Spanish and fall back to the raw value', () {
    expect(movementKindLabel('topup_simulated'), 'Carga simulada');
    expect(movementKindLabel('purchase'), 'Compra de vianda');
    expect(movementKindLabel('other'), 'other');
    expect(paymentMethodLabel('wallet'), 'Billetera');
    expect(paymentMethodLabel('cash'), 'Efectivo');
    expect(movementKindLabel('refund'), 'Reembolso de pedido');
    expect(orderStatusLabel('paid'), 'Pagado – listo para retirar');
    expect(orderStatusLabel('pending_cash'), 'Pendiente de pago en caja');
    expect(orderStatusLabel('redeemed'), 'Retirado');
    expect(orderStatusLabel('cancelled'), 'Cancelado');
    expect(orderStatusLabel('expired'), 'Vencido');
    expect(orderStatusLabel('weird'), 'weird');
  });
}
