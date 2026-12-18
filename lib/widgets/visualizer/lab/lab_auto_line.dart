import 'package:fluent_ui/fluent_ui.dart';

import '../visualizer_auto_state.dart';
import '../visualizer_controller.dart';
import 'lab_cards.dart';
import 'lab_timeline_math.dart';

/// The line of the Song page that says what Auto Mode does: off, or on and
/// what it plans next.
class LabAutoLine extends StatelessWidget {
  const LabAutoLine({super.key, required this.controller});

  final VisualizerController controller;

  /// What [state] says, in a line.
  static String describe(LabAutoState? state) {
    if (state == null || !state.enabled) return 'Off';
    if (state.held) return 'On · held for this song';
    final scene = state.nextScene;
    if (scene == null) return 'On · nothing planned';
    final at = state.nextAtSecs;
    return at == null
        ? 'On · next $scene'
        : 'On · next $scene at ${labFormatTime(at)}';
  }

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<LabAutoState?>(
      valueListenable: controller.auto,
      builder: (context, state, _) =>
          labLine(context, 'Auto', Text(describe(state))),
    );
  }
}
