import 'package:flutter_test/flutter_test.dart';
import 'package:rune/constants/configurations.dart';
import 'package:rune/constants/settings_manager.dart';
import 'package:rune/providers/visualizer_auto_mode.dart';
import 'package:rune/utils/settings_manager.dart';

void main() {
  setUpAll(SettingsManager.useInMemoryForTesting);

  final sent = <bool>[];

  setUp(() async {
    sent.clear();
    sendVisualizerAutoModeForTesting = sent.add;
    await $settingsManager.removeValue<bool>(kVisualizerAutoModeKey);
  });

  tearDown(() {
    sendVisualizerAutoModeForTesting = null;
  });

  test('Auto mode is off by default', () async {
    expect(kVisualizerAutoModeKey, 'visualizer_auto_mode');
    expect(await loadVisualizerAutoMode(), isFalse);
  });

  test('the setting is saved, sent, and read back', () async {
    await saveVisualizerAutoMode(true);
    expect(await $settingsManager.getValue<bool>(kVisualizerAutoModeKey), true);
    expect(await loadVisualizerAutoMode(), isTrue);

    await saveVisualizerAutoMode(false);
    expect(await loadVisualizerAutoMode(), isFalse);
    expect(sent, [true, false]);
  });
}
