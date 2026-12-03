// Plain API models (see the shared contract in odd/tasks/smartcampus.md).
// Money is always integer cents; dates are RFC3339 UTC.
// Models are read-only on the client, so there is no toJson.

/// Returns [json][key] as [T], or throws [FormatException] naming the field.
T _field<T>(Map<String, dynamic> json, String key) {
  final value = json[key];
  if (value is T) return value;
  throw FormatException('Campo "$key" inválido o ausente en la respuesta');
}

DateTime _date(Map<String, dynamic> json, String key) =>
    DateTime.parse(_field<String>(json, key)).toUtc();

DateTime? _optionalDate(Map<String, dynamic> json, String key) {
  final value = json[key];
  return value == null ? null : DateTime.parse(value as String).toUtc();
}

class Student {
  const Student({
    required this.id,
    required this.dni,
    required this.legajo,
    required this.fullName,
    required this.email,
  });

  factory Student.fromJson(Map<String, dynamic> json) => Student(
    id: _field(json, 'id'),
    dni: _field(json, 'dni'),
    legajo: _field(json, 'legajo'),
    fullName: _field(json, 'full_name'),
    email: _field(json, 'email'),
  );

  final String id;
  final String dni;
  final String legajo;
  final String fullName;
  final String email;
}

class LoginResult {
  const LoginResult({required this.token, required this.student});

  factory LoginResult.fromJson(Map<String, dynamic> json) => LoginResult(
    token: _field(json, 'token'),
    student: Student.fromJson(_field(json, 'student')),
  );

  final String token;
  final Student student;
}

class Wallet {
  const Wallet({required this.balanceCents, required this.currency});

  factory Wallet.fromJson(Map<String, dynamic> json) => Wallet(
    balanceCents: _field(json, 'balance_cents'),
    currency: _field(json, 'currency'),
  );

  final int balanceCents;
  final String currency;
}

class MealPrice {
  const MealPrice({required this.mealPriceCents, required this.currency});

  factory MealPrice.fromJson(Map<String, dynamic> json) => MealPrice(
    mealPriceCents: _field(json, 'meal_price_cents'),
    currency: _field(json, 'currency'),
  );

  final int mealPriceCents;
  final String currency;
}

class Movement {
  const Movement({
    required this.id,
    required this.kind,
    required this.amountCents,
    required this.balanceAfterCents,
    required this.createdAt,
    this.operationId,
  });

  factory Movement.fromJson(Map<String, dynamic> json) => Movement(
    id: _field(json, 'id'),
    kind: _field(json, 'kind'),
    amountCents: _field(json, 'amount_cents'),
    balanceAfterCents: _field(json, 'balance_after_cents'),
    createdAt: _date(json, 'created_at'),
    operationId: json['operation_id'] as String?,
  );

  final String id;

  /// `topup_simulated` or `purchase`.
  final String kind;

  /// Positive = credit, negative = debit.
  final int amountCents;
  final int balanceAfterCents;
  final DateTime createdAt;
  final String? operationId;
}

class Purchase {
  const Purchase({
    required this.id,
    required this.createdAt,
    required this.amountCents,
    required this.paymentMethod,
    required this.status,
    this.mealDeliveredAt,
  });

  factory Purchase.fromJson(Map<String, dynamic> json) => Purchase(
    id: _field(json, 'id'),
    createdAt: _date(json, 'created_at'),
    amountCents: _field(json, 'amount_cents'),
    paymentMethod: _field(json, 'payment_method'),
    status: _field(json, 'status'),
    mealDeliveredAt: _optionalDate(json, 'meal_delivered_at'),
  );

  final String id;
  final DateTime createdAt;
  final int amountCents;

  /// `cash` or `wallet`.
  final String paymentMethod;
  final String status;
  final DateTime? mealDeliveredAt;

  bool get delivered => mealDeliveredAt != null;
}

class TopUpResult {
  const TopUpResult({required this.balanceCents, required this.movement});

  factory TopUpResult.fromJson(Map<String, dynamic> json) => TopUpResult(
    balanceCents: _field(json, 'balance_cents'),
    movement: Movement.fromJson(_field(json, 'movement')),
  );

  final int balanceCents;
  final Movement movement;
}
