import 'package:material_ui/material_ui.dart';

import '../data/models.dart';
import '../data/student_repository.dart';
import '../format.dart';
import 'credential_screen.dart';
import 'help_screen.dart';
import 'movements_screen.dart';
import 'purchases_screen.dart';
import 'topup_screen.dart';
import 'widgets.dart';

class _HomeData {
  const _HomeData(this.balanceCents, this.mealPriceCents);
  final int balanceCents;
  final int mealPriceCents;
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
    final (Wallet wallet, MealPrice price) = await (
      _repo.wallet(),
      _repo.mealPrice(),
    ).wait;
    return _HomeData(wallet.balanceCents, price.mealPriceCents);
  }

  void _open(Widget screen) =>
      Navigator.push(context, MaterialPageRoute<void>(builder: (_) => screen));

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
          _NavTile(
            icon: Icons.badge_outlined,
            label: 'Credencial digital',
            onTap: () => _open(CredentialScreen(student: _repo.student!)),
          ),
          _NavTile(
            icon: Icons.add_card,
            label: 'Cargar saldo',
            onTap: () => _openTopUp(data.balanceCents),
          ),
          _NavTile(
            icon: Icons.swap_vert,
            label: 'Movimientos',
            onTap: () => _open(MovementsScreen(repository: _repo)),
          ),
          _NavTile(
            icon: Icons.receipt_long,
            label: 'Mis compras',
            onTap: () => _open(PurchasesScreen(repository: _repo)),
          ),
          _NavTile(
            icon: Icons.help_outline,
            label: 'Ayuda',
            onTap: () => _open(const HelpScreen()),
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
