import 'package:flutter/foundation.dart';

import '../bindings/bindings.dart';
import '../constants/configurations.dart';
import '../constants/settings_manager.dart';

void Function(bool enabled)? _sendAutoOverride;

/// Replaces the Rust signal sender in tests.
@visibleForTesting
set sendVisualizerAutoModeForTesting(void Function(bool enabled)? sender) {
  _sendAutoOverride = sender;
}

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
  final sender = _sendAutoOverride;
  if (sender != null) {
    sender(enabled);
    return;
  }
  SetVisualizerAutoRequest(enabled: enabled).sendSignalToRust();
}
