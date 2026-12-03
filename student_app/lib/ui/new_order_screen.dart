import 'package:material_ui/material_ui.dart';

import '../data/api_client.dart';
import '../data/student_repository.dart';
import '../format.dart';
import 'widgets.dart';

/// "Hacer pedido": one meal, paid now with the wallet or in cash at the
/// counter. On success pops with the created [Order] (see HomeScreen).
class NewOrderScreen extends StatefulWidget {
  const NewOrderScreen({
    super.key,
    required this.repository,
    required this.balanceCents,
    required this.mealPriceCents,
  });

  final StudentRepository repository;
  final int balanceCents;
  final int mealPriceCents;

  @override
  State<NewOrderScreen> createState() => _NewOrderScreenState();
}

class _NewOrderScreenState extends State<NewOrderScreen> {
  String? _method; // 'wallet' | 'cash'
  String? _error;
  bool _submitting = false;

  bool get _walletEnough => widget.balanceCents >= widget.mealPriceCents;

  Future<void> _submit() async {
    final method = _method;
    if (method == null) {
      setState(() => _error = 'Elegí cómo querés pagar');
      return;
    }
    final price = formatMoney(widget.mealPriceCents);
    final ok = await confirm(
      context,
      title: 'Confirmar pedido',
      message: method == 'wallet'
          ? 'Se descuentan $price de tu billetera ahora. Podés cancelar el '
                'pedido y te los reembolsamos.'
          : 'Pagás $price en efectivo cuando retirás la vianda.',
      confirmLabel: 'Confirmar pedido',
    );
    if (!ok || !mounted) return;
    setState(() {
      _submitting = true;
      _error = null;
    });
    try {
      final order = await widget.repository.createOrder(method);
      if (!mounted) return;
      Navigator.pop(context, order);
    } on ApiException catch (e) {
      if (!mounted) return;
      setState(() {
        _submitting = false;
        _error = e.message;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: const Text('Hacer pedido')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Card(
            child: ListTile(
              leading: const Icon(Icons.restaurant),
              title: const Text('Vianda'),
              trailing: Text(
                formatMoney(widget.mealPriceCents),
                style: theme.textTheme.titleLarge,
              ),
            ),
          ),
          const SizedBox(height: 8),
          Text('¿Cómo querés pagar?', style: theme.textTheme.titleMedium),
          _MethodTile(
            tileKey: const Key('pay-wallet'),
            title: 'Pagar ahora con billetera',
            subtitle: _walletEnough
                ? 'Tu saldo: ${formatMoney(widget.balanceCents)}'
                : 'Saldo insuficiente (${formatMoney(widget.balanceCents)}). '
                      'Cargá saldo o pagá en efectivo.',
            selected: _method == 'wallet',
            enabled: _walletEnough && !_submitting,
            onTap: () => setState(() {
              _method = 'wallet';
              _error = null;
            }),
          ),
          _MethodTile(
            tileKey: const Key('pay-cash'),
            title: 'Pagar en efectivo al retirar',
            subtitle: 'Pagás en caja cuando retirás la vianda.',
            selected: _method == 'cash',
            enabled: !_submitting,
            onTap: () => setState(() {
              _method = 'cash';
              _error = null;
            }),
          ),
          if (_error != null) ...[
            const SizedBox(height: 8),
            Text(_error!, style: TextStyle(color: theme.colorScheme.error)),
          ],
          const SizedBox(height: 16),
          FilledButton(
            key: const Key('order-button'),
            onPressed: _submitting ? null : _submit,
            child: _submitting
                ? const SizedBox(
                    height: 20,
                    width: 20,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  )
                : const Text('Hacer pedido'),
          ),
        ],
      ),
    );
  }
}

class _MethodTile extends StatelessWidget {
  const _MethodTile({
    required this.tileKey,
    required this.title,
    required this.subtitle,
    required this.selected,
    required this.enabled,
    required this.onTap,
  });

  final Key tileKey;
  final String title;
  final String subtitle;
  final bool selected;
  final bool enabled;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Card(
    child: ListTile(
      key: tileKey,
      enabled: enabled,
      selected: selected,
      leading: Icon(
        selected ? Icons.radio_button_checked : Icons.radio_button_unchecked,
      ),
      title: Text(title),
      subtitle: Text(subtitle),
      onTap: enabled ? onTap : null,
    ),
  );
}
