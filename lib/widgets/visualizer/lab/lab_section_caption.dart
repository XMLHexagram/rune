import 'lab_data.dart';

/// The caption of [s] that fits [room] pixels, the widest first:
/// "B · 138 BPM · 4/4", then "B · 138", then "B". Null when even the label does
/// not fit. A section without facts is its label alone, as it was before the
/// plan told more.
///
/// [widthOf] measures a text. A caption fits when it is at least 4 pixels
/// narrower than [room], and nothing is drawn in a room of 8 pixels or less.
String? labSectionCaption(
  LabSection s,
  double room,
  double Function(String) widthOf,
) {
  if (room <= 8) return null;
  for (final candidate in _candidates(s)) {
    if (widthOf(candidate) + 4 < room) return candidate;
  }
  return null;
}

List<String> _candidates(LabSection s) {
  if (!s.hasFacts) return [s.label];
  final bpm = s.bpm;
  if (bpm == null) return ['${s.label} · FREE', s.label];
  return [
    '${s.label} · ${bpm.round()} BPM · ${s.meter ?? 'FREE'}',
    '${s.label} · ${bpm.round()}',
    s.label,
  ];
}
