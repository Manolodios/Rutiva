import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../core/theme.dart';
import '../services/update_checker.dart';

/// Prompts the user to download a newer APK release when available.
Future<void> showUpdateDialog(BuildContext context, UpdateInfo update) async {
  final notes = update.notes;
  final previewNotes = notes == null
      ? null
      : (notes.length > 360 ? '${notes.substring(0, 360).trimRight()}…' : notes);

  await showDialog<void>(
    context: context,
    builder: (dialogContext) => AlertDialog(
      icon: const Icon(
        Icons.system_update_rounded,
        size: 38,
        color: AppColors.brand,
      ),
      title: const Text('Nueva versión disponible'),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              'Ya está disponible Rutiva v${update.latestVersion} '
              '(tienes v${update.currentVersion}).',
              style: const TextStyle(fontSize: 14, fontWeight: FontWeight.w600),
            ),
            if (previewNotes != null) ...[
              const SizedBox(height: 12),
              Text(
                previewNotes,
                style: TextStyle(
                  fontSize: 12.5,
                  color: AppColors.muted(dialogContext),
                ),
              ),
            ],
            const SizedBox(height: 12),
            Text(
              'Al pulsar "Descargar" se abrirá el navegador para bajar e '
              'instalar la actualización.',
              style: TextStyle(
                fontSize: 12,
                color: AppColors.muted(dialogContext),
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(dialogContext).pop(),
          child: const Text('Más tarde'),
        ),
        FilledButton.icon(
          onPressed: () async {
            Navigator.of(dialogContext).pop();
            final opened =
                await UpdateChecker.openDownloadUrl(update.downloadUrl);
            if (!opened && context.mounted) {
              await Clipboard.setData(ClipboardData(text: update.downloadUrl));
              if (!context.mounted) return;
              ScaffoldMessenger.of(context).showSnackBar(
                const SnackBar(
                  content: Text(
                    'No se pudo abrir el navegador. Enlace copiado al portapapeles.',
                  ),
                ),
              );
            }
          },
          icon: const Icon(Icons.download_rounded, size: 18),
          label: const Text('Descargar'),
        ),
      ],
    ),
  );
}
