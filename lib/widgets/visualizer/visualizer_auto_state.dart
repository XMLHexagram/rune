import '../../bindings/bindings.dart';

/// What the visualizer's status says of Auto Mode, as the lab shows it.
class LabAutoState {
  const LabAutoState({
    required this.enabled,
    required this.held,
    this.nextScene,
    this.nextAtSecs,
  });

  /// The state [status] tells.
  factory LabAutoState.of(VisualizerStatusResponse status) => LabAutoState(
    enabled: status.autoEnabled,
    held: status.autoHeld,
    nextScene: status.autoNextScene,
    nextAtSecs: status.autoNextAtSecs,
  );

  /// Whether Auto Mode is on.
  final bool enabled;

  /// Whether it is held for the song on show: it plans nothing for it.
  final bool held;

  /// The scene it plans to show next, and the song time it does at.
  final String? nextScene;
  final double? nextAtSecs;

  @override
  bool operator ==(Object other) =>
      other is LabAutoState &&
      other.enabled == enabled &&
      other.held == held &&
      other.nextScene == nextScene &&
      other.nextAtSecs == nextAtSecs;

  @override
  int get hashCode => Object.hash(enabled, held, nextScene, nextAtSecs);
}
