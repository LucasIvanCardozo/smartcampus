import 'package:material_ui/material_ui.dart';

import '../data/models.dart';
import '../data/student_repository.dart';
import '../format.dart';
import 'credential_screen.dart';
import 'help_screen.dart';
import 'movements_screen.dart';
import 'new_order_screen.dart';
import 'order_detail_screen.dart';
import 'orders_screen.dart';
import 'topup_screen.dart';
import 'widgets.dart';

class _HomeData {
  const _HomeData(this.balanceCents, this.mealPriceCents, this.openOrders);
  final int balanceCents;
  final int mealPriceCents;
  final List<Order> openOrders;
}

class HomeScreen extends StatefulWidget {
  const HomeScreen({super.key, required this.repository});

  final StudentRepository repository;

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  final _viewKey = GlobalKey<LoadingViewState<_HomeData>>();

  StudentRepository get _repo => widget.repository;

  Future<_HomeData> _load() async {
    final (Wallet wallet, MealPrice price, List<Order> orders) = await (
      _repo.wallet(),
      _repo.mealPrice(),
      _repo.orders(),
    ).wait;
    return _HomeData(
      wallet.balanceCents,
      price.mealPriceCents,
      orders.where((o) => o.isOpen).toList(),
    );
  }

  /// Pushes [screen]; the home data is reloaded when it comes back.
  Future<T?> _open<T>(Widget screen) async {
    final result = await Navigator.push<T>(
      context,
      MaterialPageRoute<T>(builder: (_) => screen),
    );
    _viewKey.currentState?.reload();
    return result;
  }

  Future<void> _makeOrder(_HomeData data) async {
    final order = await _open<Order>(
      NewOrderScreen(
        repository: _repo,
        balanceCents: data.balanceCents,
        mealPriceCents: data.mealPriceCents,
      ),
    );
    if (order != null && mounted) {
      await _open<void>(OrderDetailScreen(repository: _repo, order: order));
    }
  }

  Future<void> _openTopUp(int balanceCents) async {
    await Navigator.push(
      context,
      MaterialPageRoute<void>(
        builder: (_) =>
            TopUpScreen(repository: _repo, balanceCents: balanceCents),
      ),
    );
    _viewKey.currentState?.reload();
  }

  Future<void> _logout() async {
    final ok = await confirm(
      context,
      title: '¿Cerrar sesión?',
      message: 'Vas a tener que ingresar de nuevo con tu email y contraseña.',
      confirmLabel: 'Cerrar sesión',
    );
    if (ok) await _repo.logout();
  }

  @override
  Widget build(BuildContext context) {
    final firstName = _repo.student?.fullName.split(' ').first ?? '';
    return Scaffold(
      appBar: AppBar(title: const Text('SmartCampus')),
      body: LoadingView<_HomeData>(
        key: _viewKey,
        load: _load,
        builder: (context, data) => [
          Text(
            'Hola, $firstName',
            style: Theme.of(context).textTheme.titleLarge,
          ),
          const SizedBox(height: 12),
          _BalanceCard(data: data),
          const SizedBox(height: 16),
          if (data.openOrders.isNotEmpty)
            _OpenOrdersCard(
              orders: data.openOrders,
              onTap: () => _open<void>(
                data.openOrders.length == 1
                    ? OrderDetailScreen(
                        repository: _repo,
                        order: data.openOrders.first,
                      )
                    : OrdersScreen(repository: _repo),
              ),
            ),
          _NavTile(
            icon: Icons.restaurant,
            label: 'Hacer pedido',
            onTap: () => _makeOrder(data),
          ),
          _NavTile(
            icon: Icons.badge_outlined,
            label: 'Credencial digital',
            onTap: () => _open<void>(CredentialScreen(student: _repo.student!)),
          ),
          _NavTile(
            icon: Icons.add_card,
            label: 'Cargar saldo',
            onTap: () => _openTopUp(data.balanceCents),
          ),
          _NavTile(
            icon: Icons.swap_vert,
            label: 'Movimientos',
            onTap: () => _open<void>(MovementsScreen(repository: _repo)),
          ),
          _NavTile(
            icon: Icons.receipt_long,
            label: 'Mis pedidos',
            onTap: () => _open<void>(OrdersScreen(repository: _repo)),
          ),
          _NavTile(
            icon: Icons.help_outline,
            label: 'Ayuda',
            onTap: () => _open<void>(const HelpScreen()),
          ),
          _NavTile(icon: Icons.logout, label: 'Cerrar sesión', onTap: _logout),
        ],
      ),
    );
  }
}

class _BalanceCard extends StatelessWidget {
  const _BalanceCard({required this.data});

  final _HomeData data;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final enough = data.balanceCents >= data.mealPriceCents;
    return Card(
      color: scheme.primaryContainer,
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Saldo disponible', style: theme.textTheme.titleMedium),
            const SizedBox(height: 4),
            Text(
              formatMoney(data.balanceCents),
              style: theme.textTheme.displaySmall?.copyWith(
                fontWeight: FontWeight.bold,
              ),
            ),
            const Divider(height: 28),
            Row(
              children: [
                const Expanded(
                  child: Text('Precio de referencia de la vianda'),
                ),
                Text(
                  formatMoney(data.mealPriceCents),
                  style: theme.textTheme.titleMedium,
                ),
              ],
            ),
            const SizedBox(height: 12),
            Row(
              children: [
                Icon(
                  enough ? Icons.check_circle : Icons.warning_amber_rounded,
                  color: enough ? Colors.green.shade700 : scheme.error,
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    enough
                        ? 'Tu saldo alcanza para una vianda'
                        : 'Saldo insuficiente para una vianda. Te faltan '
                              '${formatMoney(data.mealPriceCents - data.balanceCents)}.',
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _OpenOrdersCard extends StatelessWidget {
  const _OpenOrdersCard({required this.orders, required this.onTap});

  final List<Order> orders;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final n = orders.length;
    return Card(
      color: Theme.of(context).colorScheme.tertiaryContainer,
      child: ListTile(
        leading: const Icon(Icons.qr_code_2),
        title: Text(
          n == 1
              ? 'Tenés 1 pedido listo para retirar'
              : 'Tenés $n pedidos listos para retirar',
        ),
        subtitle: const Text('Tocá para ver el código de barras'),
        trailing: const Icon(Icons.chevron_right),
        onTap: onTap,
      ),
    );
  }
}

class _NavTile extends StatelessWidget {
  const _NavTile({
    required this.icon,
    required this.label,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Card(
    child: ListTile(
      leading: Icon(icon),
      title: Text(label),
      trailing: const Icon(Icons.chevron_right),
      onTap: onTap,
    ),
  );
}
