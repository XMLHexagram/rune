import 'package:fluent_ui/fluent_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rune/widgets/visualizer/lab/lab_auto_line.dart';
import 'package:rune/widgets/visualizer/visualizer_auto_state.dart';
import 'package:rune/widgets/visualizer/visualizer_controller.dart';

void main() {
  Future<VisualizerController> pump(WidgetTester tester) async {
    final controller = VisualizerController();
    addTearDown(controller.dispose);
    await tester.pumpWidget(
      FluentApp(
        home: Align(
          alignment: Alignment.topLeft,
          child: LabAutoLine(controller: controller),
        ),
      ),
    );
    return controller;
  }

  testWidgets('off', (tester) async {
    final controller = await pump(tester);
    expect(find.text('Auto'), findsOneWidget);
    expect(find.text('Off'), findsOneWidget);
    controller.auto.value = const LabAutoState(enabled: false, held: false);
    await tester.pump();
    expect(find.text('Off'), findsOneWidget);
  });

  testWidgets('on with next scene and time', (tester) async {
    final controller = await pump(tester);
    controller.auto.value = const LabAutoState(
      enabled: true,
      held: false,
      nextScene: 'Neon Street',
      nextAtSecs: 92,
    );
    await tester.pump();
    expect(find.text('On · next Neon Street at 1:32'), findsOneWidget);
  });

  testWidgets('held', (tester) async {
    final controller = await pump(tester);
    controller.auto.value = const LabAutoState(
      enabled: true,
      held: true,
      nextScene: 'Neon Street',
      nextAtSecs: 92,
    );
    await tester.pump();
    expect(find.text('On · held for this song'), findsOneWidget);
  });

  testWidgets('nothing planned', (tester) async {
    final controller = await pump(tester);
    controller.auto.value = const LabAutoState(enabled: true, held: false);
    await tester.pump();
    expect(find.text('On · nothing planned'), findsOneWidget);
  });
}
