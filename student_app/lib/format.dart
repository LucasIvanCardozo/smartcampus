import 'package:intl/intl.dart';

final _number = NumberFormat('#,##0.00', 'es_AR');
final _dateTime = DateFormat('dd/MM/yyyy HH:mm');

/// Cents → `$ 4.500,00` (negative: `-$ 4.500,00`).
String formatMoney(int cents) {
  final text = '\$ ${_number.format(cents.abs() / 100)}';
  return cents < 0 ? '-$text' : text;
}

final _pesos = NumberFormat('#,##0', 'es_AR');

/// Whole pesos without decimals: `$ 5.000`.
String formatPesos(int pesos) => '\$ ${_pesos.format(pesos)}';

/// Like [formatMoney] but credits get an explicit `+`.
String formatSignedMoney(int cents) =>
    cents > 0 ? '+${formatMoney(cents)}' : formatMoney(cents);

/// UTC instant → device local time, `dd/MM/yyyy HH:mm`.
String formatDateTime(DateTime utc) => _dateTime.format(utc.toLocal());

String movementKindLabel(String kind) => switch (kind) {
  'topup_simulated' => 'Carga simulada',
  'purchase' => 'Compra de vianda',
  'refund' => 'Reembolso de pedido',
  _ => kind,
};

String paymentMethodLabel(String method) => switch (method) {
  'wallet' => 'Billetera',
  'cash' => 'Efectivo',
  _ => method,
};

String orderStatusLabel(String status) => switch (status) {
  'paid' => 'Pagado – listo para retirar',
  'pending_cash' => 'Pendiente de pago en caja',
  'redeemed' => 'Retirado',
  'cancelled' => 'Cancelado',
  'expired' => 'Vencido',
  _ => status,
};
