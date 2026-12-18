import 'package:fluent_ui/fluent_ui.dart';

import '../../../bindings/bindings.dart';
import '../../../providers/visualizer_lab.dart';
import 'lab_cards.dart';
import 'lab_plan_data.dart';
import 'lab_section_flow.dart';
import 'lab_segmented.dart';

/// The pages of the Play card.
enum LabCardPage { play, song }

// The switch between the pages, in the card's header: a fixed width, since the
// header's row has none to give it.
const _switchWidth = 110.0;
const _switchHeight = 26.0;

// The width of a line's bars, and of a tone axis's label and bar.
const _barWidth = 96.0;
const _axisLabelWidth = 64.0;
const _axisBarWidth = 56.0;
const _chipGap = 6.0;

// The warm color of the timeline's marks of a shift, in a low alpha.
const _warnColor = Color(0xFFE3A34B);

// The most chips each group of the Tone section shows.
const _moodChips = 4;
const _moodChipsWhenNoneIsOn = 2;
const _soundChips = 5;
const _genreChips = 2;

// The tone axes in the order the page shows them.
const _toneAxes = [
  'energy',
  'valence',
  'arousal',
  'danceability',
  'acousticness',
  'instrumentalness',
];

/// The Play card's body with its two pages, Play and Song. The header (the
/// scene's name, and the switch between the pages) stays where it is as the
/// pages change, so the card does not change height with the page. The pages
/// replace each other, rather than stack, so the card is as tall as the one on
/// show needs.
class LabPlayCardBody extends StatelessWidget {
  const LabPlayCardBody({
    super.key,
    required this.lab,
    required this.page,
    required this.picker,
    this.analysisExtras = const [],
  });

  final VisualizerLabProvider lab;

  /// The page on show; the card's owner keeps it, so that the page does not
  /// change with the layout.
  final ValueNotifier<LabCardPage> page;

  /// The scene's name, as a title that picks another scene.
  final Widget picker;

  /// More lines for the Analysis section of the Song page.
  final List<Widget> analysisExtras;

  @override
  Widget build(BuildContext context) {
    return ValueListenableBuilder<LabCardPage>(
      valueListenable: page,
      builder: (context, current, _) {
        final header = Row(
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            Expanded(
              child: Align(alignment: Alignment.centerLeft, child: picker),
            ),
            const SizedBox(width: 8),
            SizedBox(
              width: _switchWidth,
              child: LabSegmented<LabCardPage>(
                height: _switchHeight,
                value: current,
                items: const [
                  (LabCardPage.play, 'Play'),
                  (LabCardPage.song, 'Song'),
                ],
                onChanged: (value) => page.value = value,
              ),
            ),
          ],
        );
        return switch (current) {
          LabCardPage.play => LabPlayBody(lab: lab, header: header),
          LabCardPage.song => LabSongBody(
            lab: lab,
            header: header,
            analysisExtras: analysisExtras,
          ),
        };
      },
    );
  }
}

/// The body of the Song page: what the chart and the song's Semantic Tone say
/// of the song, in sections that flow into columns as the Play page's do. It
/// listens to [VisualizerLabProvider.song] alone, which changes with a song or
/// a plan, never with a frame.
class LabSongBody extends StatelessWidget {
  const LabSongBody({
    super.key,
    required this.lab,
    this.header,
    this.analysisExtras = const [],
  });

  final VisualizerLabProvider lab;
  final Widget? header;

  /// More lines for the Analysis section.
  final List<Widget> analysisExtras;

  @override
  Widget build(BuildContext context) {
    final lines = LayoutBuilder(
      builder: (context, constraints) => SingleChildScrollView(
        primary: false,
        child: ValueListenableBuilder<LabSongInfo?>(
          valueListenable: lab.song,
          builder: (context, info, _) {
            // Read as the page is built, not listened to: it changes with a
            // click on the Play page, and then the song changes too.
            final paused = lab.now.value?.forcedLevel != null;
            return _SongSections(
              info: info,
              paused: paused,
              flowHeight: constraints.maxHeight,
              analysisExtras: analysisExtras,
            );
          },
        ),
      ),
    );
    final header = this.header;
    if (header == null) return lines;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        header,
        const SizedBox(height: 8),
        Flexible(
          child: Padding(
            padding: const EdgeInsets.only(left: labTitleInset),
            child: lines,
          ),
        ),
      ],
    );
  }
}

class _SongSections extends StatelessWidget {
  const _SongSections({
    required this.info,
    required this.paused,
    required this.flowHeight,
    required this.analysisExtras,
  });

  final LabSongInfo? info;
  final bool paused;
  final double flowHeight;
  final List<Widget> analysisExtras;

  @override
  Widget build(BuildContext context) {
    final info = this.info;
    if (info == null) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            'No analysis for this song yet.',
            style: FluentTheme.of(context).typography.caption,
          ),
          const SizedBox(height: 4),
          _Secondary(
            'A chart is made while the song plays; Semantic Tone comes from a '
            'library scan.',
          ),
        ],
      );
    }
    final profile = info.profile;
    final song = info.song;
    final tone = song?.tone;
    return LabSectionFlow(
      columnWidth: labLineWidth,
      fitContent: true,
      minColumnWidth: labLineMinWidth,
      flowHeight: flowHeight,
      sectionGap: 8,
      children: [
        _Group(
          'Rhythm',
          profile == null
              ? [
                  _Secondary(
                    paused
                        ? 'Plan paused while the level is forced'
                        : 'Chart not ready',
                  ),
                ]
              : _rhythmLines(context, profile),
        ),
        _Group(
          'Tone',
          tone == null
              ? [_Secondary('No Semantic Tone V2 for this song')]
              : _toneLines(context, tone),
        ),
        _Group('Analysis', [
          labLine(context, 'Prior', _priorLine(context, song)),
          ...analysisExtras,
        ]),
      ],
    );
  }

  List<Widget> _rhythmLines(BuildContext context, VisualizerSongProfile p) {
    final bpm = p.bpm;
    final confidence = p.tempoConfidence;
    final meter = p.meter;
    final feel = p.feelHz;
    final dynamics = p.dynamics;
    final lra = p.lraLu;
    final percussive = p.percussive;
    return [
      labLine(
        context,
        'Tempo',
        _Chips([
          Text(bpm == null ? '—' : '${bpm.round()} BPM'),
          _Badge(switch (p.tempoState) {
            VisualizerTempoState.free => 'Free',
            VisualizerTempoState.steady => 'Steady',
            VisualizerTempoState.shifting => 'Shifting',
          }, warn: p.tempoState == VisualizerTempoState.shifting),
          if (confidence != null)
            _Secondary('conf ${confidence.toStringAsFixed(2)}'),
        ]),
      ),
      labLine(
        context,
        'Meter',
        _Chips([
          Text(meter ?? 'Free'),
          if (p.meterVariable) const _Badge('Variable', warn: true),
        ]),
      ),
      labLine(
        context,
        'Feel',
        Text(feel == null ? '—' : '${feel.toStringAsFixed(1)} Hz'),
      ),
      labLine(
        context,
        'Dynamics',
        dynamics == null
            ? const Text('Unknown')
            : _Chips([
                _MiniBar(dynamics),
                Text(
                  '${dynamics.toStringAsFixed(2)}'
                  '${lra == null ? '' : ' · LRA ${lra.toStringAsFixed(1)} LU'}',
                ),
              ]),
      ),
      labLine(
        context,
        'Drums',
        p.drumless
            ? const _Chips([_Badge('Drumless')])
            : _Chips([
                _MiniBar(p.drumWeight),
                Text(p.drumWeight.toStringAsFixed(2)),
              ]),
      ),
      labLine(
        context,
        'Mix',
        percussive == null
            ? const Text('—')
            : _Chips([
                _MiniBar(percussive, split: true),
                Text(
                  'H ${((1 - percussive) * 100).round()}% · '
                  'P ${(percussive * 100).round()}%',
                ),
              ]),
      ),
    ];
  }

  List<Widget> _toneLines(BuildContext context, VisualizerSongTone tone) {
    final channels = [
      for (final c in tone.channels)
        if (c.mood) c,
    ]..sort(_byScore);
    final active = channels.where((c) => c.score >= c.threshold).isNotEmpty;
    final moods = channels.take(active ? _moodChips : _moodChipsWhenNoneIsOn);
    final sound = _tagsOf(tone, 'instrument:', _soundChips);
    final genre = _tagsOf(tone, 'genre:', _genreChips);
    final axes = [
      for (final name in _toneAxes)
        for (final t in tone.tones)
          if (t.name == name) t,
    ];
    return [
      if (moods.isNotEmpty)
        labLine(
          context,
          'Mood',
          _Chips([
            for (final c in moods)
              _Chip(
                '${c.name} ${c.score.toStringAsFixed(2)}',
                on: c.score >= c.threshold,
              ),
          ]),
        ),
      if (axes.isNotEmpty) labLine(context, 'Tone', _Axes(axes)),
      if (sound.isNotEmpty)
        labLine(
          context,
          'Sound',
          _Chips([
            for (final t in sound) _Chip(_percent(t), on: t.value >= 0.5),
          ]),
        ),
      if (genre.isNotEmpty)
        labLine(
          context,
          'Genre',
          _Chips([
            for (final t in genre) _Chip(_percent(t), on: t.value >= 0.5),
          ]),
        ),
    ];
  }

  Widget _priorLine(BuildContext context, VisualizerSongInfo? song) {
    final prior = song?.prior;
    if (prior is VisualizerPriorStateGiven) {
      return _Chips([
        Text(
          'Semantic Tone V2 · acoustic_solo '
          '${prior.acousticSolo.toStringAsFixed(2)}',
        ),
        _Badge(prior.used ? 'used' : 'weak', warn: !prior.used),
        if (song?.tone?.calibratedModel == false) _Secondary('other model'),
      ]);
    }
    return const Text('DSP only');
  }
}

int _byScore(VisualizerToneChannel a, VisualizerToneChannel b) {
  final byScore = b.score.compareTo(a.score);
  return byScore != 0 ? byScore : a.slug.compareTo(b.slug);
}

// The likeliest [count] tags that start with [prefix], by name without it.
List<VisualizerToneValue> _tagsOf(
  VisualizerSongTone tone,
  String prefix,
  int count,
) {
  final tags =
      [
        for (final t in tone.tags)
          if (t.name.startsWith(prefix) && t.name.length > prefix.length)
            VisualizerToneValue(
              name: _capital(t.name.substring(prefix.length)),
              value: t.value,
            ),
      ]..sort((a, b) {
        final byValue = b.value.compareTo(a.value);
        return byValue != 0 ? byValue : a.name.compareTo(b.name);
      });
  return tags.take(count).toList();
}

String _capital(String s) =>
    s.isEmpty ? s : s[0].toUpperCase() + s.substring(1);

String _percent(VisualizerToneValue t) =>
    '${t.name} ${(t.value * 100).round()}%';

/// A group of lines under a title, one section of the flow.
class _Group extends StatelessWidget {
  const _Group(this.title, this.lines);

  final String title;
  final List<Widget> lines;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          title,
          style: theme.typography.caption?.copyWith(
            color: theme.resources.textFillColorSecondary,
          ),
        ),
        for (final line in lines)
          Padding(padding: const EdgeInsets.only(top: 6), child: line),
      ],
    );
  }
}

class _Secondary extends StatelessWidget {
  const _Secondary(this.text);

  final String text;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return Text(
      text,
      style: theme.typography.caption?.copyWith(
        color: theme.resources.textFillColorSecondary,
      ),
    );
  }
}

/// Small things in a line that wraps, with the room its spacing takes counted
/// in its width.
class _Chips extends StatelessWidget {
  const _Chips(this.children);

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => LabWrapSpacing(
    extra: _chipGap * (children.length - 1),
    child: Wrap(
      spacing: _chipGap,
      runSpacing: _chipGap,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: children,
    ),
  );
}

const _chipRadius = BorderRadius.all(Radius.circular(4));
const _chipHeight = 20.0;

class _Chip extends StatelessWidget {
  const _Chip(this.text, {required this.on});

  final String text;

  /// Filled, as against an outline.
  final bool on;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return _Pill(
      text,
      fill: on ? theme.accentColor.withValues(alpha: 0.25) : null,
      outline: on ? null : theme.resources.controlStrokeColorDefault,
      color: on ? null : theme.resources.textFillColorSecondary,
    );
  }
}

class _Badge extends StatelessWidget {
  const _Badge(this.text, {this.warn = false});

  final String text;
  final bool warn;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    return _Pill(
      text,
      fill: warn
          ? _warnColor.withValues(alpha: 0.28)
          : theme.resources.controlFillColorSecondary,
    );
  }
}

class _Pill extends StatelessWidget {
  const _Pill(this.text, {this.fill, this.outline, this.color});

  final String text;
  final Color? fill;
  final Color? outline;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final style = FluentTheme.of(context).typography.caption;
    return Container(
      height: _chipHeight,
      padding: const EdgeInsets.symmetric(horizontal: 6),
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: fill,
        borderRadius: _chipRadius,
        border: outline == null ? null : Border.all(color: outline!),
      ),
      child: Text(
        text,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: color == null ? style : style?.copyWith(color: color),
      ),
    );
  }
}

/// A bar of 0 to 1, or with [split] one split in two where [value] is: the
/// harmonic share on the left, the percussive on the right.
class _MiniBar extends StatelessWidget {
  const _MiniBar(this.value, {this.split = false, this.width = _barWidth});

  final double value;
  final bool split;
  final double width;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final share = value.isFinite ? value.clamp(0.0, 1.0) : 0.0;
    final bar = split
        ? _Fill(
            theme.accentColor.withValues(alpha: 0.9),
            1 - share,
            theme.accentColor.withValues(alpha: 0.35),
          )
        : _Fill(
            theme.accentColor.withValues(alpha: 0.9),
            share,
            theme.resources.controlStrokeColorDefault,
          );
    return SizedBox(width: width, height: 4, child: bar);
  }
}

class _Fill extends StatelessWidget {
  const _Fill(this.fill, this.share, this.rest);

  final Color fill;
  final double share;
  final Color rest;

  @override
  Widget build(BuildContext context) {
    return ClipRRect(
      borderRadius: BorderRadius.circular(2),
      child: ColoredBox(
        color: rest,
        child: Align(
          alignment: Alignment.centerLeft,
          child: FractionallySizedBox(
            widthFactor: share,
            heightFactor: 1,
            child: ColoredBox(color: fill),
          ),
        ),
      ),
    );
  }
}

/// The tone axes as cells that wrap: two to a row where the line is wide
/// enough for two, one where it is not. A cell is as wide as its label and bar
/// ask for and no wider than the line, its label giving way. A [LayoutBuilder]
/// would do the same, but it cannot tell the section flow its width, and the
/// flow asks every section.
class _Axes extends StatelessWidget {
  const _Axes(this.axes);

  final List<VisualizerToneValue> axes;

  @override
  Widget build(BuildContext context) {
    final theme = FluentTheme.of(context);
    final name = theme.typography.caption?.copyWith(
      color: theme.resources.textFillColorSecondary,
    );
    return LabWrapSpacing(
      extra: axes.length > 1 ? _chipGap * 2 : 0,
      child: Wrap(
        spacing: _chipGap * 2,
        runSpacing: _chipGap,
        children: [
          for (final axis in axes)
            ConstrainedBox(
              constraints: const BoxConstraints(
                maxWidth: _axisLabelWidth + _axisBarWidth + _chipGap,
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Flexible(
                    child: SizedBox(
                      width: _axisLabelWidth,
                      child: Text(
                        _capital(axis.name),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: name,
                      ),
                    ),
                  ),
                  const SizedBox(width: _chipGap),
                  Flexible(child: _MiniBar(axis.value, width: _axisBarWidth)),
                ],
              ),
            ),
        ],
      ),
    );
  }
}
