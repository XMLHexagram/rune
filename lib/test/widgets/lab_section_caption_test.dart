import 'package:flutter_test/flutter_test.dart';
import 'package:rune/bindings/bindings.dart';
import 'package:rune/widgets/visualizer/lab/lab_data.dart';
import 'package:rune/widgets/visualizer/lab/lab_section_caption.dart';

// Every character is 6 pixels wide.
double _width(String text) => text.length * 6.0;

LabSection _section({
  String label = 'B',
  bool hasFacts = true,
  double? bpm = 138,
  String? meter = '4/4',
}) => LabSection(
  start: 0,
  end: 10,
  label: label,
  tier: VisualizerSectionTier.high,
  hasFacts: hasFacts,
  bpm: bpm,
  meter: meter,
);

void main() {
  test('a section without facts is its label, as before', () {
    final s = _section(hasFacts: false, label: 'Chorus');
    final width = _width('Chorus');
    // The label is drawn where the room is over 8 and over its width + 4.
    expect(labSectionCaption(s, width + 4, _width), isNull);
    expect(labSectionCaption(s, width + 4.5, _width), 'Chorus');
    expect(labSectionCaption(s, 8, (_) => 1), isNull);
    expect(labSectionCaption(s, 8.5, (_) => 1), 'Chorus');
    expect(labSectionCaption(s, 1000, _width), 'Chorus');
  });

  test('wide, medium and narrow rooms give the full, the short and the '
      'label', () {
    final s = _section();
    expect(labSectionCaption(s, 1000, _width), 'B · 138 BPM · 4/4');
    expect(
      labSectionCaption(s, _width('B · 138 BPM · 4/4') + 4, _width),
      'B · 138',
    );
    expect(labSectionCaption(s, _width('B · 138') + 4.5, _width), 'B · 138');
    expect(labSectionCaption(s, _width('B · 138') + 4, _width), 'B');
    expect(labSectionCaption(s, _width('B') + 4, _width), isNull);
  });

  test('a free section reads FREE', () {
    final free = _section(bpm: null, meter: null);
    expect(labSectionCaption(free, 1000, _width), 'B · FREE');
    expect(labSectionCaption(free, _width('B · FREE') + 4, _width), 'B');
    // A beat with no meter reads FREE in the meter's place.
    expect(
      labSectionCaption(_section(meter: null), 1000, _width),
      'B · 138 BPM · FREE',
    );
  });
}
