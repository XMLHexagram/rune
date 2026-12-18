import 'package:flutter_test/flutter_test.dart';
import 'package:rune/bindings/bindings.dart';
import 'package:rune/widgets/visualizer/visualizer_auto_state.dart';

VisualizerStatusResponse _status({
  bool enabled = false,
  bool held = false,
  String? scene,
  double? at,
}) => VisualizerStatusResponse(
  runtime: const VisualizerRuntimeStatusStopped(
    adapter: 'test',
    transport: VisualizerTransport.flutterShader,
  ),
  targetFps: 0,
  measuredFps: 0,
  presetName: '',
  presetPath: '',
  presetCount: 0,
  inputs: VisualizerInputs.none,
  autoEnabled: enabled,
  autoHeld: held,
  autoNextScene: scene,
  autoNextAtSecs: at,
);

void main() {
  test('the state maps the status fields', () {
    final state = LabAutoState.of(
      _status(enabled: true, held: true, scene: 'Neon Street', at: 92),
    );
    expect(state.enabled, isTrue);
    expect(state.held, isTrue);
    expect(state.nextScene, 'Neon Street');
    expect(state.nextAtSecs, 92);
  });

  test('equal states are equal, so that a status poll that changes nothing '
      'notifies nothing', () {
    final a = LabAutoState.of(_status(enabled: true, scene: 'A', at: 5));
    final b = LabAutoState.of(_status(enabled: true, scene: 'A', at: 5));
    expect(a, b);
    expect(a.hashCode, b.hashCode);
    expect(a, isNot(LabAutoState.of(_status(enabled: true, scene: 'A'))));
    expect(a, isNot(LabAutoState.of(_status(enabled: true, held: true))));
    expect(a, isNot(LabAutoState.of(_status())));
  });
}
