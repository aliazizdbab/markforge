import 'package:flutter_test/flutter_test.dart';
import 'package:provider/provider.dart';
import 'package:shared_preferences/shared_preferences.dart';

import 'package:markforge/app.dart';
import 'package:markforge/core/services/folder_watcher_service.dart';
import 'package:markforge/core/services/settings_service.dart';
import 'package:markforge/core/services/updater_service.dart';

void main() {
  testWidgets('MarkForge renders in Arabic RTL and switches to English',
      (WidgetTester tester) async {
    SharedPreferences.setMockInitialValues({});
    final settings = SettingsService();
    await settings.load();
    final updater = UpdaterService();
    final watcher = FolderWatcherService(settings);

    await tester.pumpWidget(
      MultiProvider(
        providers: [
          ChangeNotifierProvider.value(value: settings),
          ChangeNotifierProvider.value(value: updater),
          ChangeNotifierProvider.value(value: watcher),
        ],
        child: const MarkForgeApp(),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('MarkForge'), findsOneWidget);
    expect(find.text('التحويل'), findsOneWidget);

    await tester.tap(find.text('EN'));
    await tester.pumpAndSettle();

    expect(find.text('Convert'), findsOneWidget);
  });
}
