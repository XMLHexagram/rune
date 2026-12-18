import 'package:flutter_test/flutter_test.dart';
import 'package:rune/bindings/bindings.dart';
import 'package:rune/widgets/visualizer/lab/lab_data.dart';
import 'package:rune/widgets/visualizer/lab/lab_tooltip.dart';

LabSection _section({
  bool hasFacts = true,
  double? bpm = 138,
  String? meter = '7/8',
  bool meterChanges = false,
  double? loudnessLu = 6.2,
  bool lift = false,
  bool tempoShift = false,
  bool meterShift = false,
}) => LabSection(
  start: 61,
  end: 95.5,
  label: 'B',
  tier: VisualizerSectionTier.high,
  hasFacts: hasFacts,
  bpm: bpm,
  bpmStart: bpm == null ? null : 136,
  bpmEnd: bpm == null ? null : 141,
  meter: meter,
  meterChanges: meterChanges,
  loudnessLu: loudnessLu,
  energy: 0.71,
  drums: 0.84,
  lift: lift,
  tempoShift: tempoShift,
  meterShift: meterShift,
);

String? _text(List<LabTipLine> lines, String key) =>
    lines.where((l) => l.key == key).map((l) => l.text).firstOrNull;

void main() {
  test('the first line stays label, tier and times', () {
    final plain = labSectionTipLines(_section(hasFacts: false));
    expect(plain, hasLength(1));
    expect(plain.single.text, 'B  high  1:01.0–1:35.5');
    expect(
      labSectionTipLines(_section()).first.text,
      plain.single.text,
      reason: 'facts add lines after it',
    );
  });

  test('facts add tempo, meter, level and drums lines; lift only when it '
      'lifts', () {
    final lines = labSectionTipLines(_section());
    expect(_text(lines, 'Tempo'), '138 BPM  (136 → 141)');
    expect(_text(lines, 'Meter'), '7/8');
    expect(_text(lines, 'Level'), '+6.2 LU  energy 0.71');
    expect(_text(lines, 'Drums'), '0.84');
    expect(_text(lines, 'Lift'), isNull);
    expect(lines.where((l) => l.dim), isEmpty);

    final more = labSectionTipLines(
      _section(
        lift: true,
        tempoShift: true,
        meterShift: true,
        meterChanges: true,
        loudnessLu: null,
      ),
    );
    expect(_text(more, 'Lift'), 'lifts over the section before');
    expect(_text(more, 'Meter'), '7/8, changes');
    expect(_text(more, 'Level'), 'energy 0.71');
    expect(more.where((l) => l.dim).map((l) => l.text), [
      "off the song's tempo",
      "off the song's meter",
    ]);

    final free = labSectionTipLines(_section(bpm: null, meter: null));
    expect(_text(free, 'Tempo'), 'free');
    expect(_text(free, 'Meter'), 'free');
  });
}
