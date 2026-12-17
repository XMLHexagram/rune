import 'package:flutter_test/flutter_test.dart';
import 'package:rune/constants/configurations.dart';
import 'package:rune/constants/settings_manager.dart';
import 'package:rune/providers/visualizer_auto_mode.dart';
import 'package:rune/utils/settings_manager.dart';

void main() {
  setUpAll(SettingsManager.useInMemoryForTesting);

  setUp(() async {
    await $settingsManager.removeValue<bool>(kVisualizerAutoModeKey);
  });

  test('Auto mode is off by default', () async {
    expect(kVisualizerAutoModeKey, 'visualizer_auto_mode');
    expect(await loadVisualizerAutoMode(), isFalse);
  });

  test('the setting is saved and read back', () async {
    await saveVisualizerAutoMode(true);
    expect(await $settingsManager.getValue<bool>(kVisualizerAutoModeKey), true);
    expect(await loadVisualizerAutoMode(), isTrue);

    await saveVisualizerAutoMode(false);
    expect(await loadVisualizerAutoMode(), isFalse);
  });
}
