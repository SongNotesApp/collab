import 'package:material_ui/material_ui.dart';

import 'tokens.dart';

export 'tokens.dart';

/// The SongNotes look for a Flutter app, built from the shared tokens (`tokens.dart`, generated from the songnotes-theme crate):
/// near-black ink, jade-to-cobalt brand, hot magenta accent, electric yellow highlights.
ThemeData songNotesTheme() {
  const scheme = ColorScheme.dark(
    primary: kJade,
    onPrimary: kTextOnBright,
    primaryContainer: kCobalt,
    onPrimaryContainer: kText,
    secondary: kMagenta,
    onSecondary: kTextOnBright,
    // tonal buttons (the transport) sit on the plain surface, so a magenta Rec icon stands out on them
    secondaryContainer: kSurface,
    onSecondaryContainer: kText,
    tertiary: kYellow,
    onTertiary: kTextOnBright,
    tertiaryContainer: kWarnSurface,
    onTertiaryContainer: kYellow,
    surface: kPanel,
    onSurface: kText,
    onSurfaceVariant: kTextDim,
    surfaceContainerHighest: kSurface,
    outline: kRule,
    outlineVariant: kLine,
    error: kMagenta,
    onError: kTextOnBright,
  );
  return ThemeData(
    brightness: Brightness.dark,
    colorScheme: scheme,
    scaffoldBackgroundColor: kInk,
    canvasColor: kInk,
    dividerColor: kLine,
    appBarTheme: const AppBarTheme(backgroundColor: kBar, foregroundColor: kText),
    bottomSheetTheme: const BottomSheetThemeData(backgroundColor: kPanel),
    dialogTheme: const DialogThemeData(backgroundColor: kPanel),
    chipTheme: const ChipThemeData(backgroundColor: kSurface, selectedColor: kCobalt, labelStyle: TextStyle(color: kText), side: BorderSide(color: kLine)),
    inputDecorationTheme: const InputDecorationTheme(
      enabledBorder: OutlineInputBorder(borderSide: BorderSide(color: kRule)),
      focusedBorder: OutlineInputBorder(borderSide: BorderSide(color: kJade, width: kOutline)),
    ),
    snackBarTheme: const SnackBarThemeData(backgroundColor: kSurfaceHi, contentTextStyle: TextStyle(color: kText)),
  );
}
