import 'package:fluent_ui/fluent_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:provider/provider.dart';

import 'package:rune/bindings/bindings.dart';
import 'package:rune/providers/responsive_providers.dart';
import 'package:rune/providers/visualizer_lab.dart';
import 'package:rune/providers/visualizer_scenes.dart';
import 'package:rune/widgets/visualizer/lab/lab_cards.dart';
import 'package:rune/widgets/visualizer/lab/lab_data.dart';
import 'package:rune/widgets/visualizer/lab/lab_overlay.dart';
import 'package:rune/widgets/visualizer/lab/lab_pip_layout.dart';
import 'package:rune/widgets/visualizer/lab/lab_plan_data.dart';
import 'package:rune/widgets/visualizer/lab/lab_segmented.dart';
import 'package:rune/widgets/visualizer/lab/lab_song_card.dart';
import 'package:rune/widgets/visualizer/lab/lab_splitter.dart';
import 'package:rune/widgets/visualizer/lab/lab_views.dart';
import 'package:rune/widgets/visualizer/visualizer_controller.dart';

class _FakeLab extends ChangeNotifier implements VisualizerLabProvider {
  @override
  final now = ValueNotifier<VisualizerLabNow?>(null);

  @override
  final song = ValueNotifier<LabSongInfo?>(null);

  @override
  final timeline = ValueNotifier<LabTimelineData>(LabTimelineData(length: 180));

  @override
  final rowsModel = LabRowsModel();

  @override
  bool get peeking => false;

  @override
  double? cardsHeight;

  @override
  double? sceneWidth;

  @override
  LabPipLayout pipLayout = const LabPipLayout();

  @override
  void setPipLayout(LabPipLayout layout, {bool save = true}) {
    pipLayout = layout;
    notifyListeners();
  }

  @override
  double? get labelWidth => null;

  @override
  void setSceneWidth(double? width, {bool save = true}) {
    sceneWidth = width;
    notifyListeners();
  }

  @override
  void setBodyShown(bool value) {}

  @override
  void setPeeking(bool peeking) {}

  @override
  void play(VisualizerLabCommand command, {String? markLabel}) {}

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _FakeScenes extends ChangeNotifier implements VisualizerScenesProvider {
  @override
  List<VisualizerScene> get scenes => const [];

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

VisualizerSongProfile _profile({
  double? bpm = 128,
  VisualizerTempoState state = VisualizerTempoState.steady,
  bool variable = false,
  bool drumless = false,
}) => VisualizerSongProfile(
  bpm: bpm,
  tempoState: state,
  tempoConfidence: 0.82,
  meter: '4/4',
  meterVariable: variable,
  feelHz: 5.3,
  dynamics: 0.56,
  lraLu: 7.2,
  drumWeight: drumless ? 0.1 : 0.92,
  drumless: drumless,
  percussive: 0.38,
);

VisualizerToneChannel _channel(
  String name,
  double score, {
  double threshold = 0.5,
  bool mood = true,
}) => VisualizerToneChannel(
  slug: name.toLowerCase(),
  name: name,
  mood: mood,
  score: score,
  threshold: threshold,
);

VisualizerSongInfo _song({
  List<VisualizerToneChannel>? channels,
  List<VisualizerToneValue>? tags,
  bool tone = true,
}) => VisualizerSongInfo(
  tone: tone
      ? VisualizerSongTone(
          tones: [
            for (final n in [
              'valence',
              'arousal',
              'energy',
              'danceability',
              'acousticness',
              'instrumentalness',
            ])
              VisualizerToneValue(name: n, value: 0.5),
          ],
          channels:
              channels ??
              [
                _channel('Relax', 0.71),
                _channel('Mellow', 0.6),
                _channel('Lounge', 0.55),
                _channel('Upbeat', 0.54),
                _channel('Emotional', 0.53),
                _channel('Night', 0.9, mood: false),
              ],
          tags: tags ?? const [],
          calibratedModel: true,
        )
      : null,
  prior: const VisualizerPriorStateGiven(
    acousticSolo: 0.82,
    confidence: 0.9,
    used: true,
  ),
);

const _desktop = Size(1600, 900);

void main() {
  late _FakeLab lab;

  Future<void> pump(WidgetTester tester, Size size) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    lab = _FakeLab();
    await tester.pumpWidget(
      MultiProvider(
        providers: [
          ChangeNotifierProvider<VisualizerLabProvider>.value(value: lab),
          ChangeNotifierProvider<VisualizerScenesProvider>.value(
            value: _FakeScenes(),
          ),
          ChangeNotifierProvider(
            create: (_) => ScreenSizeProvider.withWriter(null, (_) async {}),
          ),
        ],
        child: FluentApp(home: LabBody(controller: VisualizerController())),
      ),
    );
    await tester.pump();
  }

  Finder card(String label) =>
      find.byWidgetPredicate((w) => w is LabCard && w.label == label);

  Future<void> openSong(WidgetTester tester) async {
    tester
        .widget<LabSegmented<LabCardPage>>(
          find.byType(LabSegmented<LabCardPage>),
        )
        .onChanged(LabCardPage.song);
    await tester.pump();
  }

  Future<void> show(WidgetTester tester, LabSongInfo? info) async {
    lab.song.value = info;
    await tester.pump();
  }

  testWidgets('the Play card opens on Play; Song swaps the body and keeps the '
      'header height', (tester) async {
    await pump(tester, _desktop);
    expect(find.byType(LabPlayBody), findsOneWidget);
    expect(find.byType(LabSongBody), findsNothing);
    final switcher = tester.getRect(find.byType(LabSegmented<LabCardPage>));
    expect(switcher.width, 110);

    await tester.tap(find.text('Song'));
    await tester.pump(const Duration(milliseconds: 150));
    expect(find.byType(LabPlayBody), findsNothing);
    expect(find.byType(LabSongBody), findsOneWidget);
    expect(
      tester.getRect(find.byType(LabSegmented<LabCardPage>)),
      switcher,
      reason: 'the switch does not move with the page',
    );

    await tester.tap(find.text('Play').last);
    await tester.pump(const Duration(milliseconds: 150));
    expect(find.byType(LabPlayBody), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  for (final width in [1600.0, 1000.0, 700.0]) {
    testWidgets('the cards row keeps Scene, one splitter and Play at width '
        '$width', (tester) async {
      await pump(tester, Size(width, 900));
      await openSong(tester);
      await show(tester, LabSongInfo(profile: _profile(), song: _song()));
      expect(tester.takeException(), isNull);
      final scene = tester.getRect(card('Scene'));
      final play = tester.getRect(card('Play'));
      final splitter = find.byWidgetPredicate(
        (w) => w is LabSplitter && w.axis == Axis.horizontal,
      );
      expect(splitter, findsOneWidget);
      final gap = tester.getRect(splitter);
      expect(gap.left, closeTo(scene.right, 0.5));
      expect(play.left, closeTo(gap.right, 0.5));
      expect(play.right, closeTo(width - (width < 720 ? 8 : 14), 0.5));
      expect(play.width, greaterThanOrEqualTo(240 - 0.5));
      expect(find.byType(LabSplitter), findsNWidgets(2));
    });
  }

  for (final (name, size) in [
    ('upright', const Size(390, 844)),
    ('on its side', const Size(844, 390)),
  ]) {
    testWidgets('a phone $name shows the Song page in the cards page without '
        'overflow', (tester) async {
      await pump(tester, size);
      await openSong(tester);
      await show(tester, LabSongInfo(profile: _profile(), song: _song()));
      expect(tester.takeException(), isNull);
      expect(find.byType(LabSongBody), findsOneWidget);
      expect(card('Scene'), findsNothing);
      expect(find.byType(LabSplitter), findsNothing);
    });
  }

  testWidgets('no analysis: one line saying so', (tester) async {
    await pump(tester, _desktop);
    await openSong(tester);
    expect(find.text('No analysis for this song yet.'), findsOneWidget);
    expect(find.text('Rhythm'), findsNothing);
    expect(find.textContaining('null'), findsNothing);
  });

  testWidgets('chart not ready, or the plan paused by a forced level', (
    tester,
  ) async {
    await pump(tester, _desktop);
    await openSong(tester);
    await show(tester, LabSongInfo(song: _song()));
    expect(find.text('Chart not ready'), findsOneWidget);
    expect(find.text('Tempo'), findsNothing);
    // The tone still shows.
    expect(find.text('Mood'), findsOneWidget);

    lab.now.value = const VisualizerLabNow(
      effects: VisualizerLabEffects(cut: [], lens: []),
      forcedLevel: VisualizerLabLevel.b,
    );
    // The page reads the level as it builds: a new song shows it.
    await show(tester, LabSongInfo(song: _song(tone: false)));
    expect(find.text('Plan paused while the level is forced'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('no Semantic Tone: one line in the Tone group, prior says DSP '
      'only', (tester) async {
    await pump(tester, _desktop);
    await openSong(tester);
    await show(
      tester,
      LabSongInfo(
        profile: _profile(),
        song: const VisualizerSongInfo(
          tone: null,
          prior: VisualizerPriorStateDspOnly(),
        ),
      ),
    );
    expect(find.text('No Semantic Tone V2 for this song'), findsOneWidget);
    expect(find.text('DSP only'), findsOneWidget);
    expect(find.text('Mood'), findsNothing);
    expect(find.text('128 BPM'), findsOneWidget);
    expect(find.text('Steady'), findsOneWidget);
  });

  testWidgets('at most four mood chips and five sound chips; an active '
      'channel is filled', (tester) async {
    await pump(tester, _desktop);
    await openSong(tester);
    final sounds = [
      for (final (i, v) in [0.9, 0.8, 0.7, 0.6, 0.45, 0.3, 0.2].indexed)
        VisualizerToneValue(name: 'instrument:inst$i', value: v),
    ];
    await show(
      tester,
      LabSongInfo(
        profile: _profile(),
        song: _song(tags: sounds),
      ),
    );
    // Five channels are on; the first four by score are shown (Night is not a
    // mood).
    for (final name in ['Relax 0.71', 'Mellow 0.60', 'Lounge 0.55']) {
      expect(find.text(name), findsOneWidget);
    }
    expect(find.text('Upbeat 0.54'), findsOneWidget);
    expect(find.text('Emotional 0.53'), findsNothing);
    expect(find.textContaining('Night'), findsNothing);
    expect(find.textContaining(RegExp(r'^Inst\d \d+%$')), findsNWidgets(5));
    expect(find.text('Inst0 90%'), findsOneWidget);
    expect(find.text('Inst5 30%'), findsNothing);

    BoxDecoration pill(String text) =>
        tester
                .widget<Container>(
                  find
                      .ancestor(
                        of: find.text(text),
                        matching: find.byType(Container),
                      )
                      .first,
                )
                .decoration
            as BoxDecoration;
    // An active channel and a sound of one half or more are filled.
    expect(pill('Relax 0.71').color, isNotNull);
    expect(pill('Inst0 90%').color, isNotNull);
    // A sound under one half is an outline.
    expect(pill('Inst4 45%').color, isNull);
    expect(pill('Inst4 45%').border, isNotNull);
  });

  testWidgets('with no channel on, two outlined mood chips still show', (
    tester,
  ) async {
    await pump(tester, _desktop);
    await openSong(tester);
    await show(
      tester,
      LabSongInfo(
        profile: _profile(),
        song: _song(
          channels: [
            _channel('Relax', 0.3),
            _channel('Mellow', 0.2),
            _channel('Lounge', 0.1),
          ],
        ),
      ),
    );
    expect(find.text('Relax 0.30'), findsOneWidget);
    expect(find.text('Mellow 0.20'), findsOneWidget);
    expect(find.text('Lounge 0.10'), findsNothing);
    final decoration =
        tester
                .widget<Container>(
                  find
                      .ancestor(
                        of: find.text('Relax 0.30'),
                        matching: find.byType(Container),
                      )
                      .first,
                )
                .decoration
            as BoxDecoration;
    expect(decoration.color, isNull);
    expect(decoration.border, isNotNull);
  });

  testWidgets('drumless shows the badge, not a bar', (tester) async {
    await pump(tester, _desktop);
    await openSong(tester);
    await show(tester, LabSongInfo(profile: _profile(drumless: true)));
    expect(find.text('Drumless'), findsOneWidget);
    expect(find.text('0.10'), findsNothing);
    await show(tester, LabSongInfo(profile: _profile()));
    expect(find.text('Drumless'), findsNothing);
    expect(find.text('0.92'), findsOneWidget);
  });

  testWidgets('Shifting and Variable badges show when the profile says', (
    tester,
  ) async {
    await pump(tester, _desktop);
    await openSong(tester);
    await show(
      tester,
      LabSongInfo(
        profile: _profile(state: VisualizerTempoState.shifting, variable: true),
      ),
    );
    expect(find.text('Shifting'), findsOneWidget);
    expect(find.text('Variable'), findsOneWidget);
    await show(
      tester,
      LabSongInfo(
        profile: _profile(bpm: null, state: VisualizerTempoState.free),
      ),
    );
    expect(find.text('Free'), findsWidgets);
    expect(find.text('Shifting'), findsNothing);
    expect(find.text('Variable'), findsNothing);
  });

  testWidgets('a 240 x 96 card scrolls the Song page rather than spill', (
    tester,
  ) async {
    await pump(tester, _desktop);
    lab.cardsHeight = 96;
    lab.setSceneWidth(5000);
    await tester.pump();
    await openSong(tester);
    await show(tester, LabSongInfo(profile: _profile(), song: _song()));
    expect(tester.takeException(), isNull);
    final play = tester.getRect(card('Play'));
    expect(play.width, closeTo(240, 0.5));
    expect(play.height, closeTo(96, 0.5));
    final lines = tester.state<ScrollableState>(
      find
          .descendant(of: card('Play'), matching: find.byType(Scrollable))
          .first,
    );
    expect(lines.position.maxScrollExtent, greaterThan(0));
  });

  testWidgets('the Song page does not listen to the frame readout', (
    tester,
  ) async {
    await pump(tester, _desktop);
    await openSong(tester);
    await show(tester, LabSongInfo(profile: _profile(), song: _song()));
    final probe = tester.widget<ValueListenableBuilder<LabSongInfo?>>(
      find.byType(ValueListenableBuilder<LabSongInfo?>),
    );
    expect(probe.valueListenable, same(lab.song));
    lab.now.value = const VisualizerLabNow(
      effects: VisualizerLabEffects(cut: [], lens: []),
    );
    await tester.pump();
    expect(
      find.byWidgetPredicate(
        (w) =>
            w is ValueListenableBuilder<VisualizerLabNow?> &&
            w.valueListenable == lab.now,
      ),
      findsNothing,
    );
  });
}
