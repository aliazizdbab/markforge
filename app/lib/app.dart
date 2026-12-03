import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:provider/provider.dart';

import 'core/services/settings_service.dart';
import 'features/ai_models/ai_models_screen.dart';
import 'features/convert/convert_screen.dart';
import 'features/mcp/mcp_screen.dart';
import 'features/settings/settings_screen.dart';
import 'features/watch/watch_screen.dart';
import 'l10n/app_strings.dart';

class MarkForgeApp extends StatefulWidget {
  const MarkForgeApp({super.key});

  @override
  State<MarkForgeApp> createState() => _MarkForgeAppState();
}

class _MarkForgeAppState extends State<MarkForgeApp> {
  int _index = 0;

  static const List<Widget> _pages = [
    ConvertScreen(),
    WatchScreen(),
    McpScreen(),
    AiModelsScreen(),
    SettingsScreen(),
  ];

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsService>();
    final s = AppStrings(settings.isArabic);
    const seed = Color(0xFF0E7490);

    return MaterialApp(
      title: s.appName,
      debugShowCheckedModeBanner: false,
      locale: settings.isArabic ? const Locale('ar') : const Locale('en'),
      supportedLocales: const [Locale('ar'), Locale('en')],
      localizationsDelegates: const [
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
      ],
      themeMode: settings.themeMode,
      theme: ThemeData(
        useMaterial3: true,
        colorScheme: ColorScheme.fromSeed(
          seedColor: seed,
          brightness: Brightness.light,
        ),
      ),
      darkTheme: ThemeData(
        useMaterial3: true,
        colorScheme: ColorScheme.fromSeed(
          seedColor: seed,
          brightness: Brightness.dark,
        ),
      ),
      home: Directionality(
        textDirection: settings.isArabic ? TextDirection.rtl : TextDirection.ltr,
        child: LayoutBuilder(
          builder: (context, constraints) {
            final isDesktop = constraints.maxWidth >= 760;
            final destinations = [
              (Icons.transform_outlined, Icons.transform, s.navConvert),
              (Icons.visibility_outlined, Icons.visibility, s.navWatch),
              (Icons.hub_outlined, Icons.hub, s.navMcp),
              (Icons.memory_outlined, Icons.memory, s.navAi),
              (Icons.settings_outlined, Icons.settings, s.navSettings),
            ];

            return Scaffold(
              appBar: AppBar(
                title: Row(
                  children: [
                    const Icon(Icons.auto_fix_high_rounded),
                    const SizedBox(width: 10),
                    Text(s.appName),
                    if (constraints.maxWidth >= 900) ...[
                      const SizedBox(width: 12),
                      Flexible(
                        child: Chip(
                          avatar: const Icon(Icons.lock_outline, size: 16),
                          label: Text(
                            s.localOnlyBadge,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(fontSize: 12),
                          ),
                        ),
                      ),
                    ],
                  ],
                ),
                actions: [
                  TextButton.icon(
                    onPressed: () => settings.setLanguage(!settings.isArabic),
                    icon: const Icon(Icons.language),
                    label: Text(settings.isArabic ? 'EN' : 'عربي'),
                  ),
                  const SizedBox(width: 8),
                ],
              ),
              body: isDesktop
                  ? Row(
                      children: [
                        NavigationRail(
                          selectedIndex: _index,
                          onDestinationSelected: (i) => setState(() => _index = i),
                          labelType: NavigationRailLabelType.all,
                          destinations: destinations
                              .map(
                                (d) => NavigationRailDestination(
                                  icon: Icon(d.$1),
                                  selectedIcon: Icon(d.$2),
                                  label: Text(d.$3),
                                ),
                              )
                              .toList(),
                        ),
                        const VerticalDivider(width: 1),
                        Expanded(child: _pages[_index]),
                      ],
                    )
                  : _pages[_index],
              bottomNavigationBar: isDesktop
                  ? null
                  : NavigationBar(
                      selectedIndex: _index,
                      onDestinationSelected: (i) => setState(() => _index = i),
                      destinations: destinations
                          .map(
                            (d) => NavigationDestination(
                              icon: Icon(d.$1),
                              selectedIcon: Icon(d.$2),
                              label: d.$3,
                            ),
                          )
                          .toList(),
                    ),
            );
          },
        ),
      ),
    );
  }
}
