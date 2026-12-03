import 'package:material_ui/material_ui.dart';

const _faq = [
  (
    '¿Cómo pago en caja?',
    'Abrí tu credencial digital y mostrá el código QR (o decí tu DNI). '
        'El cajero te identifica, ve tu saldo y cobra la vianda.',
  ),
  (
    '¿Qué hago si tengo saldo insuficiente?',
    'Podés cargar saldo desde la app (es una simulación) o pagar en '
        'efectivo en caja.',
  ),
  (
    '¿Las cargas de saldo son reales?',
    'No. Las cargas son simuladas: no se realiza ningún cobro real y '
        'sirven solo para probar el sistema.',
  ),
  (
    'Contacto',
    'Consultas: comedor@smartcampus.edu o en la oficina del comedor, '
        'de lunes a viernes de 9 a 15 h.',
  ),
];

class HelpScreen extends StatelessWidget {
  const HelpScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Scaffold(
      appBar: AppBar(title: const Text('Ayuda')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          for (final (question, answer) in _faq)
            Card(
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(question, style: theme.textTheme.titleMedium),
                    const SizedBox(height: 8),
                    Text(answer),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}
