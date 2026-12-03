import 'package:barcode_widget/barcode_widget.dart';
import 'package:material_ui/material_ui.dart';

import '../data/api_client.dart';
import '../data/models.dart';
import '../data/student_repository.dart';
import '../format.dart';
import 'widgets.dart';

/// Barcode (Code128) of an open order, to show at the counter, plus the
/// human-readable code to type if the scanner can't read it.
class OrderDetailScreen extends StatefulWidget {
  const OrderDetailScreen({
    super.key,
    required this.repository,
    required this.order,
  });

  final StudentRepository repository;
  final Order order;

  @override
  State<OrderDetailScreen> createState() => _OrderDetailScreenState();
}

class _OrderDetailScreenState extends State<OrderDetailScreen> {
  Order get _order => widget.order;
  bool _cancelling = false;

  Future<void> _cancel() async {
    final wallet = _order.paymentMethod == 'wallet';
    final ok = await confirm(
      context,
      title: '¿Cancelar el pedido?',
      message: wallet
          ? 'Se te reembolsan ${formatMoney(_order.amountCents)} a tu '
                'billetera y el código deja de servir.'
          : 'El código deja de servir. No pagaste nada, así que no hay '
                'reembolso.',
      confirmLabel: 'Cancelar pedido',
      cancelLabel: 'Volver',
    );
    if (!ok || !mounted) return;
    setState(() => _cancelling = true);
    try {
      await widget.repository.cancelOrder(_order.id);
      if (!mounted) return;
      showSnack(
        context,
        wallet
            ? 'Pedido cancelado. Te reembolsamos el importe.'
            : 'Pedido cancelado.',
      );
      Navigator.pop(context);
    } on ApiException catch (e) {
      if (!mounted) return;
      setState(() => _cancelling = false);
      showSnack(context, e.message, error: true);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final cash = _order.paymentMethod == 'cash';
    return Scaffold(
      appBar: AppBar(title: const Text('Tu pedido')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Card(
            child: Padding(
              padding: const EdgeInsets.all(24),
              child: Column(
                children: [
                  Text(
                    orderStatusLabel(_order.displayStatus),
                    style: theme.textTheme.titleLarge,
                  ),
                  const SizedBox(height: 16),
                  Container(
                    color: Colors.white,
                    padding: const EdgeInsets.all(12),
                    child: BarcodeWidget(
                      key: const Key('order-barcode'),
                      barcode: Barcode.code128(),
                      data: _order.code,
                      drawText: false,
                      width: double.infinity,
                      height: 120,
                    ),
                  ),
                  const SizedBox(height: 12),
                  SelectableText(
                    _order.code,
                    style: theme.textTheme.headlineMedium?.copyWith(
                      fontWeight: FontWeight.bold,
                      letterSpacing: 3,
                    ),
                  ),
                  const SizedBox(height: 16),
                  Text(
                    'Mostrá este código en caja',
                    style: theme.textTheme.titleMedium,
                  ),
                  if (cash) ...[
                    const SizedBox(height: 8),
                    Text(
                      'Pagás en efectivo al retirar: '
                      '${formatMoney(_order.amountCents)}',
                      style: theme.textTheme.titleMedium,
                    ),
                  ],
                  const SizedBox(height: 8),
                  Text(
                    'Válido hasta ${formatDateTime(_order.validUntil)}',
                    style: theme.textTheme.bodySmall,
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 8),
          OutlinedButton.icon(
            key: const Key('cancel-order-button'),
            onPressed: _cancelling || !_order.isOpen ? null : _cancel,
            icon: const Icon(Icons.cancel_outlined),
            label: const Text('Cancelar pedido'),
          ),
        ],
      ),
    );
  }
}
