import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:rune/providers/visualizer_tier.dart';
import 'package:rune/widgets/visualizer/engine/scene_spec.dart';
import 'package:rune/widgets/visualizer/engine/scenes/scene_registry.dart';
import 'package:rune/widgets/visualizer/engine/shader_graph_renderer.dart';
import 'package:rune/widgets/visualizer/engine/tier_frame_pace.dart';

const _tier = VisualizerTier.t0;

const _permanent = {
  kCompositeShaderAsset,
  kBloomShaderAsset,
  kBloomUpShaderAsset,
  kNoiseTextureAsset,
};

/// The scene's own pass programs at [_tier].
Set<String> _programsOf(SceneSpec spec) => {
  for (final pass in spec.passes)
    if (pass.minTier.number <= _tier.number) pass.shaderAssetForTier(_tier),
};

/// The programs only [spec] uses among [others], leaving out the shared ones.
Set<String> _onlyIn(SceneSpec spec, List<SceneSpec> others) {
  final result = _programsOf(spec).difference(_permanent);
  for (final other in others) {
    result.removeAll(_programsOf(other));
  }
  return result;
}

ShaderGraphRenderer _renderer() => ShaderGraphRenderer(
  onFrameReady: (_) {},
  onPerfStats: (_) {},
  pace: TierFramePace(),
);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  final a = SceneRegistry.armillary;
  final b = SceneRegistry.toriiSea;
  final c = SceneRegistry.aquarium;

  test('the scenes the tests use have programs of their own', () {
    expect(_onlyIn(b, [a, c]), isNotEmpty);
    expect(_onlyIn(c, [a, b]), isNotEmpty);
  });

  test('prewarmScene leaves the foreground prepare generation alone', () async {
    final renderer = _renderer();
    addTearDown(renderer.dispose);

    await renderer.prepareScene(a, tier: _tier);
    final prepared = renderer.debugPrepareGeneration;
    final prewarmed = renderer.debugPrewarmGeneration;

    await renderer.prewarmScene(b, tier: _tier);

    expect(renderer.debugPrepareGeneration, prepared);
    expect(renderer.debugPrewarmGeneration, prewarmed + 1);
    // The prewarm compiled the scene on the GPU.
    expect(renderer.debugGpuReadyPrograms, containsAll(_programsOf(b)));
  });

  test('a prewarm in flight does not cancel the foreground warmup', () async {
    final renderer = _renderer();
    addTearDown(renderer.dispose);

    final foreground = renderer.prepareScene(a, tier: _tier);
    final background = renderer.prewarmScene(b, tier: _tier);
    await Future.wait([foreground, background]);

    expect(renderer.debugGpuReadyPrograms, containsAll(_programsOf(a)));
    expect(renderer.debugGpuReadyPrograms, containsAll(_programsOf(b)));
  });

  test('at T0 only the active scene and the newest other scene stay', () async {
    final renderer = _renderer();
    addTearDown(renderer.dispose);

    await renderer.prepareScene(a, tier: _tier);
    renderer.debugActiveSceneId = a.id;
    await renderer.prewarmScene(b, tier: _tier);
    expect(renderer.debugResidentSceneIds, [a.id, b.id]);

    await renderer.prewarmScene(c, tier: _tier);

    // The active scene stays, the older prewarm goes.
    expect(renderer.debugResidentSceneIds, [a.id, c.id]);
    final loaded = renderer.debugLoadedPrograms;
    expect(loaded, containsAll(_programsOf(a)));
    expect(loaded, containsAll(_programsOf(c)));
    for (final asset in _onlyIn(b, [a, c])) {
      expect(loaded, isNot(contains(asset)));
      expect(renderer.debugGpuReadyPrograms, isNot(contains(asset)));
    }
    // The shared composite program stays whatever scene leaves.
    expect(loaded, contains(kCompositeShaderAsset));
    expect(renderer.debugGpuReadyPrograms, contains(kCompositeShaderAsset));
  });

  test('evicting a scene keeps what a resident scene still uses', () async {
    final renderer = _renderer();
    addTearDown(renderer.dispose);

    await renderer.prepareScene(a, tier: _tier);
    renderer.debugActiveSceneId = a.id;
    await renderer.prewarmScene(b, tier: _tier);

    renderer.debugEvictScene(b.id);

    expect(renderer.debugLoadedPrograms, containsAll(_programsOf(a)));
    expect(renderer.debugResidentSceneIds, [a.id]);
  });

  test('evicting a scene disposes its offscreen shaders and retires its '
      'textures', () async {
    final renderer = _renderer();
    addTearDown(renderer.dispose);

    await renderer.prepareScene(a, tier: _tier);
    renderer.debugActiveSceneId = a.id;
    await renderer.prewarmScene(b, tier: _tier);

    final bOnly = _onlyIn(b, [a, c]).first;
    final program = await ui.FragmentProgram.fromAsset(bOnly);
    final bShader = program.fragmentShader();
    // The renderer keys offscreen shaders '${pass.id}:$passAsset'.
    const bKey = 'some-pass';
    renderer.debugPutOffscreenShader('$bKey:$bOnly', bShader);
    final keptShader = (await ui.FragmentProgram.fromAsset(
      kCompositeShaderAsset,
    )).fragmentShader();
    renderer.debugPutOffscreenShader('x:$kCompositeShaderAsset', keptShader);

    final recorder = ui.PictureRecorder();
    ui.Canvas(
      recorder,
    ).drawRect(const ui.Rect.fromLTWH(0, 0, 1, 1), ui.Paint());
    final image = await recorder.endRecording().toImage(1, 1);
    final textureOnlyInB = b.assets.firstWhere(
      (asset) => !a.assets.contains(asset) && !c.assets.contains(asset),
      orElse: () => '',
    );
    final hasTexture = textureOnlyInB.isNotEmpty;
    if (hasTexture) renderer.debugPutAsset(textureOnlyInB, image);
    final retiredBefore = renderer.debugRetiredImageCount;

    await renderer.prewarmScene(c, tier: _tier);

    expect(
      renderer.debugOffscreenShaders.keys,
      isNot(contains('$bKey:$bOnly')),
    );
    expect(bShader.debugDisposed, isTrue);
    expect(keptShader.debugDisposed, isFalse);
    expect(
      renderer.debugOffscreenShaders.keys,
      contains('x:$kCompositeShaderAsset'),
    );
    if (hasTexture) {
      expect(renderer.debugLoadedAssets, isNot(contains(textureOnlyInB)));
      // Retired, not disposed on the spot: a frame may still read it.
      expect(renderer.debugRetiredImageCount, greaterThan(retiredBefore));
      expect(image.debugDisposed, isFalse);
    } else {
      image.dispose();
    }
  });

  test('a warm draw that finishes after its scene was evicted does not mark '
      'the program ready', () async {
    final renderer = _renderer();
    addTearDown(renderer.dispose);

    final bOnly = _onlyIn(b, [a, c]).first;
    final armed = Completer<void>();
    final gate = Completer<void>();
    renderer.debugGpuCompileDelay = (asset) async {
      if (asset != bOnly) return;
      if (!armed.isCompleted) armed.complete();
      await gate.future;
    };

    final prewarm = renderer.prewarmScene(b, tier: _tier);
    await armed.future;
    renderer.debugEvictScene(b.id);
    gate.complete();
    await prewarm;

    expect(renderer.debugGpuReadyPrograms, isNot(contains(bOnly)));
    expect(renderer.debugLoadedPrograms, isNot(contains(bOnly)));
  });

  test('a prewarm that lands while a scene is being prepared keeps it', () async {
    final renderer = _renderer();
    addTearDown(renderer.dispose);

    await renderer.prepareScene(a, tier: _tier);
    renderer.debugActiveSceneId = a.id;
    await renderer.prewarmScene(b, tier: _tier);
    // B is prepared but `renderFrame` has not made it the active scene yet.
    await renderer.prepareScene(b, tier: _tier);

    await renderer.prewarmScene(c, tier: _tier);

    expect(renderer.debugResidentSceneIds, contains(b.id));
    expect(renderer.debugLoadedPrograms, containsAll(_programsOf(b)));
  });

  test('tiers above T0 keep every loaded scene', () async {
    final renderer = _renderer();
    addTearDown(renderer.dispose);

    await renderer.prepareScene(a, tier: VisualizerTier.t2);
    renderer.debugActiveSceneId = a.id;
    await renderer.prewarmScene(b, tier: VisualizerTier.t2);
    await renderer.prewarmScene(c, tier: VisualizerTier.t2);

    expect(renderer.debugResidentSceneIds, [a.id, b.id, c.id]);
  });
}
