import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../data/models.dart';

/// Digital ID. The QR encodes the DNI, which is what the cashier scans/types.
class CredentialScreen extends StatelessWidget {
  const CredentialScreen({super.key, required this.student});

  final Student student;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: const Text('Credencial digital')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Card(
            child: Padding(
              padding: const EdgeInsets.all(24),
              child: Column(
                children: [
                  Text(
                    student.fullName,
                    textAlign: TextAlign.center,
                    style: theme.textTheme.headlineSmall,
                  ),
                  const SizedBox(height: 8),
                  Text(
                    'DNI ${student.dni}',
                    style: theme.textTheme.titleMedium,
                  ),
                  Text(
                    'Legajo ${student.legajo}',
                    style: theme.textTheme.titleMedium,
                  ),
                  const SizedBox(height: 24),
                  QrImageView(
                    key: const Key('credential-qr'),
                    data: student.dni,
                    size: 240,
                    backgroundColor: Colors.white,
                  ),
                  const SizedBox(height: 16),
                  Text(
                    'Mostrá este código en caja',
                    style: theme.textTheme.titleMedium,
                  ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}
