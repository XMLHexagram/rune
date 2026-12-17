//! The scenes compiled into the program (`scenes/`, see `build.rs`), which every platform has
//! without any scene folder.

use crate::scene::Source;

/// The files of a scene: (path inside its folder, contents).
type Files = &'static [(&'static str, &'static [u8])];

include!(concat!(env!("OUT_DIR"), "/builtin_scenes.rs"));

/// A scene of the program.
#[derive(Debug, Clone)]
pub struct Builtin {
    /// The scene's `name`.
    pub name: String,
    pub source: Source,
}

/// Every built-in scene, by folder name. A scene whose manifest does not parse is left out (the
/// tests catch that).
pub fn scenes() -> Vec<Builtin> {
    SCENES
        .iter()
        .filter_map(|(_, files)| {
            let source = Source::Embedded(files);
            Some(Builtin {
                name: source.scene_name().ok()?,
                source,
            })
        })
        .collect()
}

/// What a built-in scene's assets owe their makers: the scene's name and the `source` of each
/// asset that has one, as written (they carry the licence and any change made).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credit {
    pub scene: String,
    pub assets: Vec<String>,
}

/// The credits of every built-in scene that has any, by folder name.
pub fn credits() -> Vec<Credit> {
    scenes()
        .into_iter()
        .filter_map(|scene| {
            let assets = scene.source.asset_sources().ok()?;
            (!assets.is_empty()).then_some(Credit {
                scene: scene.name,
                assets,
            })
        })
        .collect()
}

/// The built-in scene called `name`.
pub fn find(name: &str) -> Option<Builtin> {
    scenes().into_iter().find(|scene| scene.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::DEFAULT_PRESET_NAME;
    use std::path::Path;
    use std::{fs, str};

    #[test]
    fn every_scene_folder_is_a_scene_with_its_files() {
        let scenes = scenes();
        assert_eq!(scenes.len(), SCENES.len());
        let mut names: Vec<_> = scenes.iter().map(|s| s.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "Aquarium",
                "Armillary",
                "Bellamy",
                "CRT Wall",
                "City Craft",
                "Emoji Tunnel",
                "Endless Subway",
                "Growth",
                "Neon Street",
                "Paperclip",
                "Torii Sea"
            ]
        );
        assert!(find(DEFAULT_PRESET_NAME).is_some());
        assert_eq!(find("Emoji Tunnel").unwrap().name, "Emoji Tunnel");
        // Hidden files stay out.
        assert!(
            SCENES
                .iter()
                .flat_map(|(_, files)| files.iter())
                .all(|(path, _)| !path.split('/').any(|part| part.starts_with('.')))
        );
    }

    #[test]
    fn credits_come_back_under_their_scene_and_name_twemoji() {
        let credits = credits();
        assert!(!credits.is_empty());
        let names: Vec<_> = scenes().into_iter().map(|s| s.name).collect();
        for credit in &credits {
            assert!(names.contains(&credit.scene), "{}", credit.scene);
            assert!(!credit.assets.is_empty());
            assert!(credit.assets.iter().all(|line| !line.trim().is_empty()));
        }
        // Twemoji's licence asks for credit where its graphics are shown.
        let twemoji = credits
            .iter()
            .find(|credit| credit.assets.iter().any(|line| line.contains("Twemoji")))
            .expect("a scene credits Twemoji");
        let line = twemoji
            .assets
            .iter()
            .find(|l| l.contains("Twemoji"))
            .unwrap();
        assert!(line.contains("CC-BY 4.0"));
        // A scene with no outside assets has no entry.
        assert!(credits.len() < scenes().len());
    }

    /// The raw fields of `struct Music` that a built-in scene must not read, each with what it
    /// reads instead (docs/music.md, "Raw fields"): the runtime works out their fallbacks once,
    /// so that every scene hears the music the same way.
    const REPLACED: &[(&str, &str)] = &[
        ("bpm", "tempo, locked"),
        ("beat", "clock"),
        ("beat_confidence", "locked"),
        ("beats_per_bar", "meter"),
        ("meter_confidence", "locked"),
        ("sections", "cues"),
        ("section_repeat", "section_label"),
        ("section_energy", "drive, cue"),
        ("next_label", "section_label, cue_in"),
        ("section_time", "bar_clock, cue_in"),
        ("section_left", "cue_in"),
        ("section_confidence", "cues"),
        ("harmonic", "notes"),
        ("phrase", "hits, cues"),
        ("lead", "notes"),
        ("lead_onset", "notes"),
        ("loudness", "drive, intensity"),
        ("brightness", "band_high"),
        ("percussive", "low, mid, high"),
        ("pulse", "locked"),
        ("bass", "band_low"),
        ("mids", "band_mid"),
        ("treble", "band_high"),
        ("energy", "drive, intensity"),
        (
            "has_chart",
            "nothing: a scene does not ask whether there is a chart",
        ),
        ("feel", "tempo"),
        ("song_feel", "tempo"),
    ];

    /// The fields read as `music.<name>` in WGSL source.
    fn music_fields(source: &str) -> Vec<(usize, &str)> {
        let mut found = Vec::new();
        for (line, text) in source.lines().enumerate() {
            let code = text.split("//").next().unwrap_or_default();
            for (at, _) in code.match_indices("music.") {
                let before = code[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = &code[at + "music.".len()..];
                let end = rest
                    .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                found.push((line + 1, &rest[..end]));
            }
        }
        found
    }

    #[test]
    fn music_fields_are_found_by_whole_name_outside_comments() {
        let source = "let a = music.beats + music.beat;\n// music.bpm in a comment\nlet b = remusic.feel + music.tempo;";
        assert_eq!(
            music_fields(source),
            [(1, "beats"), (1, "beat"), (3, "tempo")]
        );
    }

    #[test]
    fn built_in_scenes_read_the_signals_rather_than_the_raw_fields_they_replace() {
        let mut misses = Vec::new();
        for (dir, files) in SCENES {
            for (path, bytes) in files.iter().filter(|(path, _)| path.ends_with(".wgsl")) {
                let source = str::from_utf8(bytes).unwrap();
                for (line, field) in music_fields(source) {
                    if let Some((_, instead)) = REPLACED.iter().find(|(name, _)| *name == field) {
                        misses.push(format!(
                            "{dir}/{path}:{line}: music.{field} (read {instead})"
                        ));
                    }
                }
            }
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
    }

    /// A built-in scene takes what it wants of the music through `[[input]]` and `[[bind]]`
    /// (see "Bindings" in `docs/music.md`), which fall back where the music cannot be measured
    /// and which a lab can edit; a read of `music.` in its WGSL does neither.
    #[test]
    fn no_built_in_scene_reads_music_directly() {
        let mut reads = Vec::new();
        for (dir, files) in SCENES {
            for (path, bytes) in files.iter().filter(|(path, _)| path.ends_with(".wgsl")) {
                let source = str::from_utf8(bytes).unwrap();
                for (line, field) in music_fields(source) {
                    reads.push(format!("{dir}/{path}:{line}: music.{field}"));
                }
            }
        }
        assert!(
            reads.is_empty(),
            "bind these to inputs instead:\n{}",
            reads.join("\n")
        );
    }
    /// The inputs the Flutter shaders read by index (`rvReadInput(N)` in `lib/shaders/visualizer`):
    /// the scene folder, the shader file, the index and the id of the input at that index. A scene
    /// whose inputs are reordered, or an input put in before one a shader reads, moves what the
    /// shader reads without a word, so each index is pinned here. A new input goes at the end of a
    /// scene's list (the manifest only refuses an `input:` source declared after its target, so
    /// a bind that reads another input needs that one first: bind the source directly instead).
    const SHADER_INPUTS: &[(&str, &str, usize, &str)] = &[
        ("armillary", "armillary_body.glsl", 1, "energy"),
        ("armillary", "armillary_body.glsl", 15, "planet_turn"),
        ("crt-wall", "crt_wall_view_body.glsl", 6, "energy"),
        ("emoji-tunnel", "emoji_tunnel_body.glsl", 4, "energy"),
        ("neon-street", "neon_street_street_body.glsl", 4, "rewrites"),
        ("neon-street", "neon_street_street_body.glsl", 6, "section"),
        ("neon-street", "neon_street_street_body.glsl", 14, "audible"),
        ("neon-street", "neon_street_street_body.glsl", 16, "bright"),
        (
            "neon-street",
            "neon_street_street_body.glsl",
            17,
            "bass_swell",
        ),
        ("torii-sea", "torii_sea_body.glsl", 21, "band_low"),
        ("torii-sea", "torii_sea_body.glsl", 22, "band_mid"),
        ("torii-sea", "torii_sea_body.glsl", 23, "band_high"),
        ("torii-sea", "torii_sea_body.glsl", 25, "energy"),
    ];

    /// The ids of the `[[input]]`s of a scene's manifest, in order.
    fn input_ids(manifest: &str) -> Vec<String> {
        let mut ids = Vec::new();
        let mut lines = manifest.lines();
        while let Some(line) = lines.next() {
            if line.trim() == "[[input]]" {
                for next in lines.by_ref() {
                    if let Some(id) = next.trim().strip_prefix("id = ") {
                        ids.push(id.trim_matches('"').to_string());
                        break;
                    }
                }
            }
        }
        ids
    }

    /// The numbers read as `rvReadInput(<number>)` in `source`.
    fn shader_input_reads(source: &str) -> Vec<usize> {
        let mut found = Vec::new();
        for (at, _) in source.match_indices("rvReadInput(") {
            let rest = &source[at + "rvReadInput(".len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            let after = &rest[digits.len()..];
            if !digits.is_empty() && (after.starts_with(".0)") || after.starts_with(')')) {
                found.push(digits.parse().unwrap());
            }
        }
        found
    }

    #[test]
    fn the_shaders_read_the_inputs_they_mean_by_index() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        for (scene, file, index, id) in SHADER_INPUTS {
            let manifest =
                fs::read_to_string(root.join("scenes").join(scene).join("scene.toml")).unwrap();
            assert_eq!(
                input_ids(&manifest).get(*index).map(String::as_str),
                Some(*id),
                "{file} reads input {index} of {scene}, which is no longer {id:?}: move the \
                 index in the shader (and here) or put the new input at the end"
            );
        }
        // Every literal index a shader reads is pinned above, so a new read has to be listed.
        let shaders = root.join("../lib/shaders/visualizer");
        let mut files: Vec<_> = fs::read_dir(&shaders)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "glsl" || e == "frag"))
            .collect();
        files.sort();
        for path in files {
            let name = path.file_name().unwrap().to_str().unwrap();
            for index in shader_input_reads(&fs::read_to_string(&path).unwrap()) {
                assert!(
                    SHADER_INPUTS
                        .iter()
                        .any(|(_, file, i, _)| *file == name && *i == index),
                    "{name} reads input {index}, which `SHADER_INPUTS` does not pin"
                );
            }
        }
    }

    #[test]
    fn the_scan_of_shader_input_reads_takes_the_literal_indices() {
        let source = "a(rvReadInput(15.0)); b = rvReadInput(IN_ENERGY) + rvReadInput(4.0) + rvReadInput(x + 1);\n#define rvReadInput(idx) 0";
        assert_eq!(shader_input_reads(source), [15, 4]);
        assert_eq!(
            input_ids(
                "[[input]]\nid = \"a\"\nrange = [0, 1]\n\n[[input]]\nlabel = \"x\"\nid = \"b\"\n"
            ),
            ["a", "b"]
        );
    }

    /// Every word of a manifest that names a source: the `source` and the words of the `fallback`,
    /// `mul`, `reset`, `phase`, `on`, `from` and `to` of a `when` (the director's burst reads
    /// `from`/`to`; elsewhere those are numbers). `input:<id>` is a scene input, `rest`, `hold`
    /// and `{ value }` are not sources.
    fn source_words(manifest: &str) -> Vec<String> {
        let table: toml::Table = manifest.parse().expect("a manifest parses");
        let mut words = Vec::new();
        let binds = table
            .get("bind")
            .and_then(toml::Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        for bind in binds {
            let mut take = |value: Option<&toml::Value>| {
                if let Some(word) = value.and_then(toml::Value::as_str)
                    && !word.starts_with("input:")
                    && !matches!(word, "rest" | "hold")
                {
                    words.push(word.to_string());
                }
            };
            take(bind.get("source"));
            take(bind.get("fallback"));
            if let Some(when) = bind.get("when") {
                for key in ["mul", "reset", "phase", "on", "from", "to", "contrast"] {
                    take(when.get(key));
                }
            }
        }
        words
    }

    /// A built-in scene and the runtime bind the core and context sources only: a legacy source
    /// stays registered for the scenes people wrote, but nothing of ours reads it.
    #[test]
    fn built_in_scenes_and_runtime_bind_only_core_or_context_sources() {
        let mut manifests: Vec<(String, String)> = SCENES
            .iter()
            .map(|(dir, files)| {
                let (_, bytes) = files
                    .iter()
                    .find(|(path, _)| *path == "scene.toml")
                    .expect("a scene has a manifest");
                (dir.to_string(), String::from_utf8(bytes.to_vec()).unwrap())
            })
            .collect();
        manifests.push((
            "runtime.toml".to_string(),
            crate::bind::RUNTIME_TOML.to_string(),
        ));
        let mut bad = Vec::new();
        let mut seen = 0;
        for (name, manifest) in &manifests {
            for word in source_words(manifest) {
                seen += 1;
                match crate::bind::find(&word) {
                    None => bad.push(format!("{name}: {word:?} is no source")),
                    Some(source) if source.tier == crate::bind::Tier::Legacy => {
                        bad.push(format!("{name}: {word:?} is a legacy source"));
                    }
                    Some(_) => {}
                }
            }
        }
        assert!(seen > 100, "the scan found only {seen} source words");
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn the_scan_of_source_words_takes_sources_fallbacks_and_the_words_of_when() {
        let manifest = r#"
            [[bind]]
            target = "a"
            source = "input:x"
            when = { mul = "input:y" }
            [[bind]]
            target = "b"
            source = "bars"
            fallback = "hits"
            when = { mul = "locked", on = "beats", from = "section_energy", to = "next_energy", reset = "cut" }
            [[bind]]
            target = "c"
            source = "tempo"
            fallback = { value = 2.0 }
            when = { from = [0.0, 1.0], to = [0.0, 1.0] }
        "#;
        assert_eq!(
            source_words(manifest),
            [
                "bars",
                "hits",
                "locked",
                "cut",
                "beats",
                "section_energy",
                "next_energy",
                "tempo"
            ]
        );
    }

    /// Armillary's two turns count radians a bind wraps at one turn, and the inputs that carry
    /// them range over one turn: the shaders read them by index and turn by that range.
    #[test]
    fn armillary_keeps_its_turn_wraps() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = fs::read_to_string(root.join("scenes/armillary/scene.toml")).unwrap();
        let table: toml::Table = text.parse().unwrap();
        let turn: f64 = "6.2831853".parse().unwrap();
        let inputs = table["input"].as_array().unwrap();
        let binds = table["bind"].as_array().unwrap();
        for id in ["spin", "planet_turn"] {
            let input = inputs
                .iter()
                .find(|i| i["id"].as_str() == Some(id))
                .unwrap_or_else(|| panic!("armillary has no input {id}"));
            let range: Vec<f64> = input["range"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    v.as_float()
                        .or_else(|| v.as_integer().map(|i| i as f64))
                        .unwrap()
                })
                .collect();
            assert_eq!(range, [0.0, turn], "the range of {id}");
            let bind = binds
                .iter()
                .find(|b| b["target"].as_str() == Some(id))
                .unwrap_or_else(|| panic!("armillary has no bind for {id}"));
            assert_eq!(
                bind["when"]["wrap"].as_float(),
                Some(turn),
                "the wrap of {id}"
            );
        }
    }

    use crate::test_songs::drum_chart;

    fn fnv(hash: &mut u64, bytes: &[u8]) {
        for byte in bytes {
            *hash ^= u64::from(*byte);
            *hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }

    /// Three hashes of a plan: of what it decides (its sections, cuts, looks, moments and hits),
    /// of every column of the lab's series but those of the signals added after `a86fe6351`
    /// (`build`, `dynamics`), and of the two together (decided first, then the series, as one
    /// hash: the one `DRUM_PLANS` pinned before it was split in two).
    fn plan_hashes(chart: &crate::Chart, scene: &str) -> PlanHashes {
        let (plan, columns) =
            crate::plan_builtin(chart, scene, 1, crate::Chances::default()).unwrap();
        let basis = 0xcbf2_9ce4_8422_2325_u64;
        let mut hashes = PlanHashes {
            decided: basis,
            series: basis,
            both: basis,
        };
        let decided = format!(
            "{:?}",
            (
                &plan.sections,
                &plan.cuts,
                &plan.looks,
                &plan.moments,
                &plan.hits
            )
        );
        fnv(&mut hashes.decided, decided.as_bytes());
        fnv(&mut hashes.both, decided.as_bytes());
        let series = plan.series.as_ref().expect("the plan has its series");
        for (c, column) in columns.columns.iter().enumerate() {
            if matches!(column.id.as_str(), "build" | "dynamics") {
                continue;
            }
            for hash in [&mut hashes.series, &mut hashes.both] {
                fnv(hash, column.id.as_bytes());
                for v in series.column(c) {
                    fnv(hash, &v.to_bits().to_le_bytes());
                }
            }
        }
        hashes
    }

    struct PlanHashes {
        decided: u64,
        series: u64,
        both: u64,
    }

    /// The hash of each built-in scene's plan over [`drum_chart`], made at `a86fe6351` before the
    /// signal layer of phase 4 changed anything. A song with drums plans the same in every scene
    /// from then on: no later change may move a drum song's plan (the signals added since are not
    /// in the hash). The hash covers the shared plan and series; the native scene states (Aquarium,
    /// Endless Subway, City Craft) read the chart's events directly and are pinned by their own
    /// tests (`aquarium_and_subway_play_no_grid_kick_on_a_drumless_v4_chart`,
    /// `city_craft_reads_the_same_events_from_a_v3_and_a_v4_chart`).
    const DRUM_PLANS: &[(&str, u64)] = &[
        ("Aquarium", 0x61e973e711d41c0a),
        ("Armillary", 0xbedd580f35f8fca3),
        ("Bellamy", 0x5b5ecf669f0bce36),
        ("CRT Wall", 0xc9dd6fc1da445deb),
        ("Emoji Tunnel", 0x34ebfa496ca054a9),
        ("Endless Subway", 0xf9e104c665317899),
        ("Growth", 0x2e8de7ff83f37f29),
        ("Neon Street", 0xddb5f840c101ea68),
        ("Paperclip", 0xadce1832bf1de896),
        ("City Craft", 0x61e973e711d41c0a),
        ("Torii Sea", 0x28896ae576256e81),
    ];

    /// What each plan decides over [`drum_chart`] (`PlanHashes::decided`): its sections, cuts,
    /// looks, moments and hits. Frozen: a change to what a scene decides moves these.
    const DRUM_DECIDED: &[(&str, u64)] = &[
        ("Aquarium", 0x6331aa9d615df52b),
        ("Armillary", 0x5b451cc1e5782ff8),
        ("Bellamy", 0x6331aa9d615df52b),
        ("CRT Wall", 0x97cbe3e2b87d3815),
        ("Emoji Tunnel", 0xea5e88e869a479f9),
        ("Endless Subway", 0x6331aa9d615df52b),
        ("Growth", 0x41f536faaed62e52),
        ("Neon Street", 0x296c435fc3fc3e1c),
        ("Paperclip", 0x5c25fc05b6401fd1),
        ("City Craft", 0x6331aa9d615df52b),
        ("Torii Sea", 0x0dbadb08e8ffb354),
    ];

    /// The columns of each plan's lab series over [`drum_chart`] (`PlanHashes::series`), without
    /// the `build` and `dynamics` columns. A column a later change adds or moves re-pins these,
    /// never `DRUM_DECIDED`. The two together are `DRUM_PLANS`, which this commit keeps: since
    /// that merged hash still holds, neither half's input moved when the hash was split.
    const DRUM_SERIES: &[(&str, u64)] = &[
        ("Aquarium", 0x14d964787528ed74),
        ("Armillary", 0x4bde8c9f3e27df16),
        ("Bellamy", 0xf67dd8bd51078144),
        ("CRT Wall", 0x75b3b587232c45bb),
        ("Emoji Tunnel", 0x193ea152f04b4aed),
        ("Endless Subway", 0x522a0c5677b03faf),
        ("Growth", 0xd4ba87d8053a10dc),
        ("Neon Street", 0xa810b6d4e45f5def),
        ("Paperclip", 0x21abe0ef76a2f07a),
        ("City Craft", 0x14d964787528ed74),
        ("Torii Sea", 0x27a603ea531d058c),
    ];

    #[test]
    fn every_builtin_scene_plans_the_same_as_before_on_a_drum_chart() {
        let chart = drum_chart();
        let mut now = Vec::new();
        for scene in scenes() {
            now.push((scene.name.clone(), plan_hashes(&chart, &scene.name)));
        }
        if std::env::var_os("PRINT_PLAN_HASHES").is_some() {
            for (name, h) in &now {
                println!("DECIDED        ({name:?}, 0x{:016x}),", h.decided);
            }
            for (name, h) in &now {
                println!("SERIES        ({name:?}, 0x{:016x}),", h.series);
            }
        }
        for (name, hashes) in &now {
            let find = |table: &'static [(&'static str, u64)]| {
                table.iter().find(|(n, _)| n == name).map(|(_, h)| h)
            };
            assert_eq!(
                Some(&hashes.both),
                find(DRUM_PLANS),
                "the plan of {name} over a drum chart changed"
            );
            assert_eq!(
                Some(&hashes.decided),
                find(DRUM_DECIDED),
                "what {name} decides over a drum chart changed"
            );
            assert_eq!(
                Some(&hashes.series),
                find(DRUM_SERIES),
                "the series of {name} over a drum chart changed"
            );
        }
        assert_eq!(DRUM_PLANS.len(), now.len());
        assert_eq!(DRUM_DECIDED.len(), now.len());
        assert_eq!(DRUM_SERIES.len(), now.len());
    }

    /// What a plan over `chart` decides and every column of its series, by column id.
    fn plan_parts(chart: &crate::Chart, scene: &str) -> (String, Vec<(String, Vec<u32>)>, usize) {
        let (plan, columns) =
            crate::plan_builtin(chart, scene, 1, crate::Chances::default()).unwrap();
        let decided = format!(
            "{:?}",
            (&plan.sections, &plan.cuts, &plan.looks, &plan.moments)
        );
        let series = plan.series.as_ref().expect("the plan has its series");
        let cols = columns
            .columns
            .iter()
            .enumerate()
            .map(|(c, column)| {
                (
                    column.id.clone(),
                    series.column(c).iter().map(|v| v.to_bits()).collect(),
                )
            })
            .collect();
        (decided, cols, plan.hits.len())
    }

    #[test]
    fn every_builtin_scene_changes_only_hits_on_a_drumless_chart_with_a_beat() {
        let drummed = crate::test_songs::drummed_twin_chart();
        let drumless = crate::test_songs::drumless_chart();
        for scene in scenes() {
            let (d_plan, d_cols, d_hits) = plan_parts(&drummed, &scene.name);
            let (l_plan, l_cols, l_hits) = plan_parts(&drumless, &scene.name);
            assert_eq!(
                d_plan, l_plan,
                "{}: sections, cuts, looks and moments",
                scene.name
            );
            let differing: Vec<&str> = d_cols
                .iter()
                .zip(&l_cols)
                .filter(|(a, b)| a != b)
                .map(|(a, _)| a.0.as_str())
                .collect();
            assert!(l_hits < d_hits, "{}: {d_hits} -> {l_hits}", scene.name);
            // What the hits move: the hit columns and the inputs a scene binds to them. The
            // director, the cues, the bands and the clock stay.
            let moved: Vec<&str> = differing
                .iter()
                .copied()
                .filter(|id| !matches!(*id, "hits" | "hit") && !id.starts_with("input:"))
                .collect();
            assert!(moved.is_empty(), "{}: {moved:?}", scene.name);
        }
    }
}
