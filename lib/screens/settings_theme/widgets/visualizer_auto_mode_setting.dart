import 'package:fluent_ui/fluent_ui.dart';
import 'package:provider/provider.dart';

import '../../../providers/visualizer_auto_mode.dart';
import '../../../providers/visualizer_scenes.dart';
import '../../../utils/l10n.dart';
import '../../../utils/rune_log.dart';
import '../../../utils/visualizer_supported.dart';
import '../../../widgets/settings/settings_box_toggle.dart';

/// Turns the visualizer's Auto mode on or off. Without a GPU for the scenes
/// (or until it is known) the setting is left out, as the visualizer is.
class VisualizerAutoModeSetting extends StatefulWidget {
  const VisualizerAutoModeSetting({super.key});

  @override
  State<VisualizerAutoModeSetting> createState() =>
      _VisualizerAutoModeSettingState();
}

class _VisualizerAutoModeSettingState extends State<VisualizerAutoModeSetting> {
  bool _enabled = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final stored = await loadVisualizerAutoMode();
    if (!mounted) return;
    setState(() => _enabled = stored);
  }

  Future<void> _toggle(bool value) async {
    setState(() => _enabled = value);
    try {
      await saveVisualizerAutoMode(value);
    } catch (e) {
      error$('Could not save the visualizer auto mode: $e');
    }
  }

  @override
  Widget build(BuildContext context) {
    final gpu = context.select<VisualizerScenesProvider, bool?>((p) => p.gpu);
    if (!isVisualizerSupported || gpu != true) {
      return const SizedBox.shrink();
    }

    final s = S.of(context);
    return SettingsBoxToggle(
      title: s.visualizerAutoMode,
      subtitle: s.visualizerAutoModeSubtitle,
      value: _enabled,
      onChanged: _toggle,
    );
  }
}
