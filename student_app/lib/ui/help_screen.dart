import 'package:material_ui/material_ui.dart';

const _faq = [
  (
    '¿Cómo hago un pedido?',
    'Desde Inicio tocá "Hacer pedido", elegí pagar ahora con tu billetera o '
        'en efectivo al retirar y confirmá. La app te muestra el código de '
        'barras de tu pedido.',
  ),
  (
    '¿Cómo retiro la vianda en caja?',
    'Mostrá el código de barras de tu pedido (en "Mis pedidos") para que lo '
        'escaneen. Si no se puede leer, el cajero escribe el código que '
        'aparece debajo (SC-XXXXXX). Si pagaste con billetera ya está pago; '
        'si elegiste efectivo, pagás en caja al retirar.',
  ),
  (
    '¿Hasta cuándo sirve un pedido?',
    'Hasta las 23:59 (hora de Argentina) del día en que lo hiciste. Después '
        'figura como vencido.',
  ),
  (
    '¿Puedo cancelar un pedido?',
    'Sí, mientras no lo hayas retirado: abrilo en "Mis pedidos" y tocá '
        '"Cancelar pedido". Si pagaste con billetera, te reembolsamos el '
        'importe a tu saldo.',
  ),
  (
    '¿Qué hago si tengo saldo insuficiente?',
    'Podés cargar saldo desde la app (es una simulación) o hacer el pedido '
        'con pago en efectivo al retirar.',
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
