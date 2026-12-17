import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:fluent_ui/fluent_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:provider/provider.dart';
import 'package:rinf/rinf.dart';

import '../../bindings/bindings.dart';
import '../../providers/visualizer_scenes.dart';
import '../../providers/visualizer_tier.dart';
import '../../widgets/visualizer/engine/scenes/scene_registry.dart';
import '../../widgets/visualizer/engine/shader_warmup.dart';
import '../../widgets/visualizer/engine/windows_shader_warmup_process.dart';
import '../../widgets/visualizer/visualizer_controller.dart';
import '../../widgets/visualizer/visualizer_loading_indicator.dart';
import '../../widgets/visualizer/visualizer_surface.dart';

class _MemorySceneStore implements VisualizerSceneStore {
  @override
  Future<List<String>?> loadOrder() async => null;

  @override
  Future<List<String>?> loadDisabled() async => null;

  @override
  Future<void> save(List<String> order, List<String> disabled) async {}
}

class _FakeWarmupProcess implements Process {
  final StreamController<List<int>> stdoutController =
      StreamController<List<int>>();
  final StreamController<List<int>> stderrController =
      StreamController<List<int>>();
  final Completer<int> exitCompleter = Completer<int>();
  bool killed = false;

  void completeAsset(String asset) {
    stdoutController.add(
      utf8.encode(
        '${jsonEncode({'event': 'progress', 'completed': 1, 'total': 1, 'asset': asset})}\n',
      ),
    );
    stdoutController.add(
      utf8.encode('${jsonEncode(const {'event': 'done'})}\n'),
    );
    finish(0);
  }

  void finish([int code = 0]) {
    if (!exitCompleter.isCompleted) {
      exitCompleter.complete(code);
    }
    if (!stdoutController.isClosed) {
      unawaited(stdoutController.close());
    }
    if (!stderrController.isClosed) {
      unawaited(stderrController.close());
    }
  }

  @override
  Stream<List<int>> get stdout => stdoutController.stream;

  @override
  Stream<List<int>> get stderr => stderrController.stream;

  @override
  Future<int> get exitCode => exitCompleter.future;

  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) {
    killed = true;
    finish(-1);
    return true;
  }

  @override
  int get pid => 9001;

  @override
  IOSink get stdin => throw UnimplementedError();
}

VisualizerFrameSignal _frame(String sceneName, int frameIndex) {
  return VisualizerFrameSignal(
    sceneName: sceneName,
    time: 1.0 + frameIndex * (1 / 60),
    dt: 1 / 60,
    songTime: 1.0,
    seed: 1,
    songSeed: 1,
    frameIndex: frameIndex,
    firstFrame: frameIndex == 1,
    coversCount: 1,
    quality: 1.0,
    accentR: 0.0,
    accentG: 0.0,
    accentB: 0.0,
    hasAccent: false,
    energy: 0.5,
    bass: 0.5,
    mid: 0.5,
    treble: 0.5,
    beat: 0.0,
    phase: 0.0,
    bpm: 120.0,
    onset: 0.0,
    isCoverWall: false,
    wantsCovers: false,
    musicFloats: List.filled(64, 0.0),
    inputs: List.filled(32, 0.0),
    params: List.filled(128, 0.0),
    shot: List.filled(16, 0.0),
    look: List.filled(8, 0.0),
    post: List.filled(24, 0.0),
    spectrum: List.filled(64, 0.0),
    waveform: List.filled(64, 0.0),
    state: List.filled(512, 1.0),
    transitionKind: -1,
    transitionProgress: 0.0,
    transitionSeed: 1,
    transitionColor: const [0.0, 0.0, 0.0, 1.0],
    transitionCutin: const [0.0, 0.0, 0.0, 0.0],
    transitionExtra: const [0.0, 0.0, 0.0, 0.0],
    surfaceWidth: 0,
    surfaceHeight: 0,
  );
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  Future<
    ({
      WindowsShaderWarmupProcess warmup,
      List<String> launchOrder,
      Map<String, _FakeWarmupProcess> workers,
      List<String> loadedPrograms,
      StreamController<RustSignalPack<VisualizerFrameSignal>> frames,
    })
  >
  pump(
    WidgetTester tester, {
    required bool windows,
    required List<String> warmAssets,
    bool warmedOnDisk = true,
  }) async {
    final controller = VisualizerController();
    final frames = StreamController<RustSignalPack<VisualizerFrameSignal>>();
    final scenesStream = StreamController<VisualizerScenesChanged>();
    final inputsStream = StreamController<VisualizerInputsChanged>();
    final scenesProvider = VisualizerScenesProvider.listening(
      scenesChanged: scenesStream.stream,
      store: _MemorySceneStore(),
      sendScenes: (_) {},
      inputsChanged: inputsStream.stream,
    );
    final tierProvider = VisualizerTierProvider(autoLoad: false);
    final workers = <String, _FakeWarmupProcess>{};
    final launchOrder = <String>[];
    final loadedPrograms = <String>[];
    final warmup = WindowsShaderWarmupProcess.forTesting(
      startProcess: (exe, args) async {
        final asset = args
            .firstWhere((a) => a.startsWith('--warmup-assets='))
            .substring('--warmup-assets='.length);
        final fake = _FakeWarmupProcess();
        workers[asset] = fake;
        launchOrder.add(asset);
        return fake;
      },
      availableMemoryMbProvider: () => 2500, // one worker at a time
      processorCountProvider: () => 8,
      assetsProvider: (_, _) => warmAssets,
    );
    addTearDown(() async {
      warmup.stop();
      await tester.pumpWidget(const SizedBox.shrink());
      await tester.pump();
      scenesProvider.dispose();
      tierProvider.dispose();
      unawaited(frames.close());
      unawaited(scenesStream.close());
      unawaited(inputsStream.close());
    });
    await tester.pumpWidget(
      MultiProvider(
        providers: [
          ChangeNotifierProvider<VisualizerScenesProvider>.value(
            value: scenesProvider,
          ),
          ChangeNotifierProvider<VisualizerTierProvider>.value(
            value: tierProvider,
          ),
        ],
        child: FluentApp(
          home: SizedBox(
            width: 320,
            height: 180,
            child: VisualizerSurface(
              controller: controller,
              debugFrameStream: frames.stream,
              debugVisibilityCoordinator:
                  VisualizerVisibilityCoordinator.forTesting(
                    onVisibleChanged: (_) {},
                  ),
              debugSendSignal: (_) {},
              debugUseWindowsWarmupGate: windows,
              debugWarmupProcess: warmup,
              debugAreSceneAssetsWarmed: (_, _) async => warmedOnDisk,
              debugBuildSignature: 'prewarm-test-build',
              debugLoadProgram: (assetPath) async {
                loadedPrograms.add(assetPath);
                return ui.FragmentProgram.fromAsset(assetPath);
              },
            ),
          ),
        ),
      ),
    );
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 20));
    return (
      warmup: warmup,
      launchOrder: launchOrder,
      workers: workers,
      loadedPrograms: loadedPrograms,
      frames: frames,
    );
  }

  testWidgets(
    'on Windows prewarming the next scene only prioritizes its shaders and '
    'never raises the scene gate',
    (tester) async {
      final tier = VisualizerTierProvider(autoLoad: false).effectiveTier;
      final armillary = VisualizerShaderWarmup.requiredAssetsForScene(
        SceneRegistry.armillary,
        tier: tier,
      );
      final torii = VisualizerShaderWarmup.requiredAssetsForScene(
        SceneRegistry.toriiSea,
        tier: tier,
      );
      final toriiOnly = torii.where((a) => !armillary.contains(a)).toList();
      expect(toriiOnly, isNotEmpty);

      final h = await pump(
        tester,
        windows: true,
        warmAssets: [...armillary, ...toriiOnly],
        warmedOnDisk: false,
      );
      expect(h.launchOrder, isNotEmpty);
      final first = h.launchOrder.first;
      expect(toriiOnly, isNot(contains(first)));

      final state = tester.state(find.byType(VisualizerSurface)) as dynamic;
      final gateBefore = state.debugSceneGateWaiting as bool;
      state.prewarmNextScene('Torii Sea');
      await tester.pump(const Duration(milliseconds: 300));
      await tester.pump();

      // The gate is not raised: no spinner, and nothing went into the
      // renderer's prepare path.
      expect(state.debugSceneGateWaiting, gateBefore);
      expect(h.loadedPrograms, isEmpty);

      // The next worker that starts builds a Torii Sea shader, ahead of the
      // rest of the queue.
      h.workers[first]!.finish(0);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 20));
      expect(h.launchOrder.length, greaterThan(1));
      expect(toriiOnly, contains(h.launchOrder[1]));
    },
  );

  testWidgets('prewarming a scene that does not exist loads nothing', (
    tester,
  ) async {
    final h = await pump(tester, windows: false, warmAssets: const []);
    h.loadedPrograms.clear();

    final state = tester.state(find.byType(VisualizerSurface)) as dynamic;
    await tester.runAsync(() async {
      state.prewarmNextScene('no-such-scene');
      await Future<void>.delayed(const Duration(milliseconds: 200));
    });
    await tester.pump();

    expect(h.loadedPrograms, isEmpty);
  });

  testWidgets(
    'off Windows prewarming the next scene prewarms its shaders in the renderer',
    (tester) async {
      final h = await pump(tester, windows: false, warmAssets: const []);
      expect(h.launchOrder, isEmpty);
      h.loadedPrograms.clear();

      final state = tester.state(find.byType(VisualizerSurface)) as dynamic;
      await tester.runAsync(() async {
        state.prewarmNextScene('Torii Sea');
        await Future<void>.delayed(const Duration(milliseconds: 500));
      });
      await tester.pump();

      final tier = VisualizerTierProvider(autoLoad: false).effectiveTier;
      for (final pass in SceneRegistry.toriiSea.passes) {
        if (pass.minTier.number > tier.number) continue;
        expect(h.loadedPrograms, contains(pass.shaderAssetForTier(tier)));
      }
      expect(find.byType(VisualizerLoadingIndicator), findsNothing);
    },
  );

  testWidgets(
    'on Windows prewarming never raises the gate of a scene that is on screen',
    (tester) async {
      final h = await pump(tester, windows: true, warmAssets: const []);
      h.frames.add(RustSignalPack(_frame('Armillary', 1), Uint8List(0)));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 20));

      final state = tester.state(find.byType(VisualizerSurface)) as dynamic;
      expect(state.debugSceneGateWaiting, isFalse);
      state.prewarmNextScene('Torii Sea');
      await tester.pump(const Duration(milliseconds: 20));
      expect(state.debugSceneGateWaiting, isFalse);
    },
  );
}
