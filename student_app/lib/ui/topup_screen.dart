import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../data/api_client.dart';
import '../data/student_repository.dart';
import '../format.dart';
import 'widgets.dart';

const _bannerText = 'SIMULACIÓN — no se realiza ningún cobro real';
const _quickPesos = [1000, 2000, 5000, 10000];
const _maxPesos = 50000; // API limit: 5_000_000 cents per top-up.

/// Simulated top-up. Nothing real is charged; the banner is always visible.
class TopUpScreen extends StatefulWidget {
  const TopUpScreen({
    super.key,
    required this.repository,
    required this.balanceCents,
  });

  final StudentRepository repository;
  final int balanceCents;

  @override
  State<TopUpScreen> createState() => _TopUpScreenState();
}

class _TopUpScreenState extends State<TopUpScreen> {
  final _custom = TextEditingController();
  late int _balanceCents = widget.balanceCents;
  int? _quick;
  String? _error;
  bool _loading = false;
  int? _creditedCents; // set after a successful top-up

  @override
  void dispose() {
    _custom.dispose();
    super.dispose();
  }

  /// Whole pesos chosen by the user, or null (and [_error] set) if invalid.
  int? _validatedPesos() {
    final pesos = _quick ?? int.tryParse(_custom.text.trim());
    String? error;
    if (pesos == null) {
      error = 'Ingresá un importe';
    } else if (pesos <= 0) {
      error = 'El importe debe ser mayor a cero';
    } else if (pesos > _maxPesos) {
      error = 'El importe máximo por carga es ${formatPesos(_maxPesos)}';
    }
    setState(() => _error = error);
    return error == null ? pesos : null;
  }

  Future<void> _submit() async {
    final pesos = _validatedPesos();
    if (pesos == null) return;
    final ok = await confirm(
      context,
      title: 'Confirmar carga simulada',
      message:
          '¿Querés cargar ${formatMoney(pesos * 100)} a tu billetera? '
          'Es una simulación: no se realiza ningún cobro real.',
      confirmLabel: 'Confirmar',
    );
    if (!ok || !mounted) return;

    setState(() => _loading = true);
    try {
      final result = await widget.repository.topUp(pesos * 100);
      if (!mounted) return;
      setState(() {
        _loading = false;
        _balanceCents = result.balanceCents;
        _creditedCents = result.movement.amountCents;
        _quick = null;
        _custom.clear();
      });
      showSnack(
        context,
        'Se acreditaron ${formatMoney(result.movement.amountCents)} (simulado)',
      );
    } on UnauthorizedException {
      // The root widget is already going back to the login screen.
    } on ApiException catch (e) {
      if (!mounted) return;
      setState(() => _loading = false);
      showSnack(context, e.message, error: true);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    return Scaffold(
      appBar: AppBar(title: const Text('Carga simulada')),
      body: Column(
        children: [
          Container(
            width: double.infinity,
            color: Colors.amber.shade700,
            padding: const EdgeInsets.all(12),
            child: const Text(
              _bannerText,
              textAlign: TextAlign.center,
              style: TextStyle(
                fontWeight: FontWeight.bold,
                color: Colors.black,
              ),
            ),
          ),
          Expanded(
            child: ListView(
              padding: const EdgeInsets.all(16),
              children: [
                Text('Saldo actual', style: theme.textTheme.titleMedium),
                Text(
                  formatMoney(_balanceCents),
                  style: theme.textTheme.headlineMedium,
                ),
                if (_creditedCents != null) ...[
                  const SizedBox(height: 16),
                  Card(
                    color: Colors.green.shade50,
                    child: Padding(
                      padding: const EdgeInsets.all(16),
                      child: Row(
                        children: [
                          Icon(
                            Icons.check_circle,
                            color: Colors.green.shade700,
                            size: 36,
                          ),
                          const SizedBox(width: 12),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  'Carga simulada exitosa',
                                  style: theme.textTheme.titleMedium,
                                ),
                                Text(
                                  'Acreditado: ${formatMoney(_creditedCents!)}',
                                ),
                                Text(
                                  'Nuevo saldo: ${formatMoney(_balanceCents)}',
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ],
                const SizedBox(height: 24),
                Text('Elegí un importe', style: theme.textTheme.titleMedium),
                const SizedBox(height: 8),
                Wrap(
                  spacing: 8,
                  children: [
                    for (final pesos in _quickPesos)
                      ChoiceChip(
                        label: Text(formatPesos(pesos)),
                        selected: _quick == pesos,
                        onSelected: _loading
                            ? null
                            : (_) => setState(() {
                                _quick = pesos;
                                _custom.clear();
                                _error = null;
                              }),
                      ),
                  ],
                ),
                const SizedBox(height: 16),
                TextField(
                  key: const Key('custom-amount'),
                  controller: _custom,
                  enabled: !_loading,
                  keyboardType: TextInputType.number,
                  inputFormatters: [FilteringTextInputFormatter.digitsOnly],
                  onChanged: (_) => setState(() {
                    _quick = null;
                    _error = null;
                  }),
                  decoration: InputDecoration(
                    labelText: 'Otro importe (en pesos)',
                    prefixText: r'$ ',
                    errorText: _error,
                    border: const OutlineInputBorder(),
                  ),
                ),
                const SizedBox(height: 16),
                FilledButton.icon(
                  key: const Key('topup-button'),
                  onPressed: _loading ? null : _submit,
                  icon: _loading
                      ? SizedBox(
                          height: 18,
                          width: 18,
                          child: CircularProgressIndicator(
                            strokeWidth: 2,
                            color: scheme.onPrimary,
                          ),
                        )
                      : const Icon(Icons.add_card),
                  label: const Text('Simular carga'),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
