import 'package:material_ui/material_ui.dart';

import '../data/models.dart';
import '../data/student_repository.dart';
import '../format.dart';
import 'widgets.dart';

class MovementsScreen extends StatelessWidget {
  const MovementsScreen({super.key, required this.repository});

  final StudentRepository repository;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Movimientos')),
      body: LoadingView<List<Movement>>(
        load: repository.movements,
        builder: (context, movements) => movements.isEmpty
            ? [
                const Padding(
                  padding: EdgeInsets.only(top: 48),
                  child: Center(child: Text('Todavía no tenés movimientos')),
                ),
              ]
            : [for (final m in movements) _MovementTile(movement: m)],
      ),
    );
  }
}

class _MovementTile extends StatelessWidget {
  const _MovementTile({required this.movement});

  final Movement movement;

  @override
  Widget build(BuildContext context) {
    final credit = movement.amountCents > 0;
    return Card(
      child: ListTile(
        leading: Icon(
          credit ? Icons.arrow_downward : Icons.arrow_upward,
          color: credit ? Colors.green.shade700 : Colors.red.shade700,
        ),
        title: Text(movementKindLabel(movement.kind)),
        subtitle: Text(
          '${formatDateTime(movement.createdAt)}\n'
          'Saldo posterior: ${formatMoney(movement.balanceAfterCents)}',
        ),
        isThreeLine: true,
        trailing: Text(
          formatSignedMoney(movement.amountCents),
          style: TextStyle(
            fontWeight: FontWeight.bold,
            color: credit ? Colors.green.shade700 : Colors.red.shade700,
          ),
        ),
      ),
    );
  }
}
