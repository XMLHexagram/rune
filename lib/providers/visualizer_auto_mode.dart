import '../constants/configurations.dart';
import '../constants/settings_manager.dart';

/// Reads the saved Auto mode setting; off until it is turned on.
Future<bool> loadVisualizerAutoMode() async =>
    await $settingsManager.getValue<bool>(kVisualizerAutoModeKey) ?? false;

/// Saves the Auto mode setting and tells the visualizer about it.
Future<void> saveVisualizerAutoMode(bool enabled) async {
  await $settingsManager.setValue(kVisualizerAutoModeKey, enabled);
  sendVisualizerAutoMode(enabled);
}

/// Tells the visualizer engine to turn Auto mode on or off.
void sendVisualizerAutoMode(bool enabled) {
  // Wired to SetVisualizerAutoRequest on Wave D integration
}
