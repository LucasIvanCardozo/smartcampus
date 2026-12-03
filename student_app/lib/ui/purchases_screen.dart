import 'package:material_ui/material_ui.dart';

import '../data/models.dart';
import '../data/student_repository.dart';
import '../format.dart';
import 'widgets.dart';

class PurchasesScreen extends StatelessWidget {
  const PurchasesScreen({super.key, required this.repository});

  final StudentRepository repository;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Mis compras')),
      body: LoadingView<List<Purchase>>(
        load: repository.purchases,
        builder: (context, purchases) => purchases.isEmpty
            ? [
                const Padding(
                  padding: EdgeInsets.only(top: 48),
                  child: Center(child: Text('Todavía no hiciste compras')),
                ),
              ]
            : [for (final p in purchases) _PurchaseTile(purchase: p)],
      ),
    );
  }
}

class _PurchaseTile extends StatelessWidget {
  const _PurchaseTile({required this.purchase});

  final Purchase purchase;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    formatMoney(purchase.amountCents),
                    style: theme.textTheme.titleLarge,
                  ),
                  const SizedBox(height: 4),
                  Text(formatDateTime(purchase.createdAt)),
                  Text(
                    '${paymentMethodLabel(purchase.paymentMethod)} · '
                    '${purchaseStatusLabel(purchase.status)}',
                  ),
                ],
              ),
            ),
            Chip(
              avatar: Icon(
                purchase.delivered ? Icons.check_circle : Icons.schedule,
                size: 18,
              ),
              label: Text(
                purchase.delivered ? 'Entregada' : 'Pendiente de entrega',
              ),
            ),
          ],
        ),
      ),
    );
  }
}
