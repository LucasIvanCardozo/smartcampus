import 'package:material_ui/material_ui.dart';

import '../data/api_client.dart';

/// Loads data once and shows it in a pull-to-refresh list.
/// Handles the loading and error (with retry) states in one place.
class LoadingView<T> extends StatefulWidget {
  const LoadingView({super.key, required this.load, required this.builder});

  final Future<T> Function() load;
  final List<Widget> Function(BuildContext context, T data) builder;

  @override
  State<LoadingView<T>> createState() => LoadingViewState<T>();
}

class LoadingViewState<T> extends State<LoadingView<T>> {
  late Future<T> _future = widget.load();

  /// Reloads the data; the returned future never throws.
  Future<void> reload() {
    final next = widget.load();
    setState(() {
      _future = next;
    });
    return next.then((_) {}, onError: (_) {});
  }

  @override
  Widget build(BuildContext context) {
    return RefreshIndicator(
      onRefresh: reload,
      child: FutureBuilder<T>(
        future: _future,
        builder: (context, snapshot) {
          final List<Widget> children;
          if (snapshot.hasData) {
            children = widget.builder(context, snapshot.data as T);
          } else if (snapshot.hasError) {
            final error = snapshot.error;
            // A 401 sends the user to the login screen; nothing to show.
            children = error is UnauthorizedException
                ? const []
                : [
                    ErrorMessage(
                      message: error is ApiException
                          ? error.message
                          : 'Ocurrió un error inesperado.',
                      onRetry: reload,
                    ),
                  ];
          } else {
            children = const [
              Padding(
                padding: EdgeInsets.only(top: 80),
                child: Center(child: CircularProgressIndicator()),
              ),
            ];
          }
          return ListView(
            physics: const AlwaysScrollableScrollPhysics(),
            padding: const EdgeInsets.all(16),
            children: children,
          );
        },
      ),
    );
  }
}

class ErrorMessage extends StatelessWidget {
  const ErrorMessage({super.key, required this.message, this.onRetry});

  final String message;
  final VoidCallback? onRetry;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Column(
      children: [
        const SizedBox(height: 48),
        Icon(Icons.error_outline, size: 48, color: scheme.error),
        const SizedBox(height: 12),
        Text(message, textAlign: TextAlign.center),
        if (onRetry != null) ...[
          const SizedBox(height: 16),
          OutlinedButton(onPressed: onRetry, child: const Text('Reintentar')),
        ],
      ],
    );
  }
}

void showSnack(BuildContext context, String message, {bool error = false}) {
  final scheme = Theme.of(context).colorScheme;
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(
      SnackBar(
        content: Text(message),
        backgroundColor: error ? scheme.error : null,
      ),
    );
}

/// Yes/no dialog. Returns true only when the user confirms.
Future<bool> confirm(
  BuildContext context, {
  required String title,
  required String message,
  required String confirmLabel,
  String cancelLabel = 'Cancelar',
}) async {
  final result = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(title),
      content: Text(message),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context, false),
          child: Text(cancelLabel),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, true),
          child: Text(confirmLabel),
        ),
      ],
    ),
  );
  return result ?? false;
}
