import 'package:material_ui/material_ui.dart';

import '../data/models.dart';
import '../data/student_repository.dart';
import '../format.dart';
import 'order_detail_screen.dart';
import 'widgets.dart';

/// All the student's orders, newest first. Open ones open the barcode screen.
class OrdersScreen extends StatefulWidget {
  const OrdersScreen({super.key, required this.repository});

  final StudentRepository repository;

  @override
  State<OrdersScreen> createState() => _OrdersScreenState();
}

class _OrdersScreenState extends State<OrdersScreen> {
  final _viewKey = GlobalKey<LoadingViewState<List<Order>>>();

  Future<void> _open(Order order) async {
    await Navigator.push(
      context,
      MaterialPageRoute<void>(
        builder: (_) =>
            OrderDetailScreen(repository: widget.repository, order: order),
      ),
    );
    _viewKey.currentState?.reload();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Mis pedidos')),
      body: LoadingView<List<Order>>(
        key: _viewKey,
        load: widget.repository.orders,
        builder: (context, orders) => orders.isEmpty
            ? [
                const Padding(
                  padding: EdgeInsets.only(top: 48),
                  child: Center(child: Text('Todavía no hiciste pedidos')),
                ),
              ]
            : [
                for (final o in orders)
                  _OrderTile(order: o, onTap: o.isOpen ? () => _open(o) : null),
              ],
      ),
    );
  }
}

class _OrderTile extends StatelessWidget {
  const _OrderTile({required this.order, this.onTap});

  final Order order;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Card(
      child: InkWell(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      formatMoney(order.amountCents),
                      style: theme.textTheme.titleLarge,
                    ),
                    const SizedBox(height: 4),
                    Text(formatDateTime(order.createdAt)),
                    Text(paymentMethodLabel(order.paymentMethod)),
                    const SizedBox(height: 8),
                    Text(
                      orderStatusLabel(order.displayStatus),
                      style: theme.textTheme.titleSmall,
                    ),
                  ],
                ),
              ),
              if (onTap != null) const Icon(Icons.qr_code_2),
            ],
          ),
        ),
      ),
    );
  }
}
