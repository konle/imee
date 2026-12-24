use imee_core::catalog::{build_catalog, write_schema_patch};
use imee_core::config::{AppPaths, Settings};
use imee_core::workspace::{inspect_source, mirror_source};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn demo_workspace() -> tempfile::TempDir {
    let dir = tempdir().unwrap();
    let r = dir.path();
    write(
        &r.join("wanxiang_demo.schema.yaml"),
        r#"# Rime schema
schema:
  schema_id: wanxiang_demo
  name: 万象演示版
  version: "1.0"
  description: |
    第一行说明。
    第二行说明。
  dependencies:
    - wanxiang_helper
switches:
  - name: ascii_mode
    states: [中文, 英文]
  - name: full_shape
    states: [半角, 全角]
    reset: 1
  - options: [s2s, s2t, s2hk, s2tw]
    states: [简体, 通繁, 港繁, 臺繁]
  - name: abbrev
    reset: 1
    states: [简码关, 简码开]
engine:
  processors: [ascii_composer, speller]
key_binder:
  bindings:
    - {when: has_menu, accept: Control+t, toggle: abbrev}
    - {when: always, accept: Control+Shift+4, toggle: s2t}
"#,
    );
    write(
        &r.join("wanxiang_helper.schema.yaml"),
        r#"schema:
  schema_id: wanxiang_helper
  name: 万象辅助
  version: 1
  description: 辅助组件
engine:
  processors: [speller]
"#,
    );
    write(
        &r.join("default.yaml"),
        "schema_list:\n  - schema: wanxiang_demo\nmenu:\n  page_size: 6\n",
    );
    write(&r.join("default.custom.yaml"), "");
    write(
        &r.join("dicts/demo.dict.yaml"),
        "---\nname: demo\nversion: '1'\nsort: by_weight\n...\n万象\twan xiang\t100\n",
    );
    write(
        &r.join("lua/wanxiang/demo.lua"),
        "-- demo Lua extension\nreturn {}\n",
    );
    dir
}

#[test]
fn catalog_reads_switches_groups_dependencies_and_source_defaults() {
    let ws = demo_workspace();
    let catalog = build_catalog(ws.path()).unwrap();
    assert_eq!(catalog.schemas.len(), 2);
    assert_eq!(catalog.default_enabled, vec!["wanxiang_demo"]);

    let demo = catalog.find("wanxiang_demo").unwrap();
    assert_eq!(demo.name, "万象演示版");
    assert_eq!(demo.role, "primary");
    assert_eq!(demo.source, "source");
    assert_eq!(demo.summary(), "第一行说明。");
    assert_eq!(demo.switches.len(), 4);
    assert_eq!(demo.switches[0].labels(), vec!["中文", "英文"]);
    assert_eq!(demo.switches[1].labels(), vec!["半角", "全角"]);
    assert_eq!(demo.switches[1].reset, Some(1));
    assert_eq!(demo.switches[2].options, vec!["s2s", "s2t", "s2hk", "s2tw"]);
    assert_eq!(
        demo.switches[2].labels(),
        vec!["简体", "通繁", "港繁", "臺繁"]
    );
    assert_eq!(demo.switches[2].id(), "s2s|s2t|s2hk|s2tw");
    assert_eq!(
        demo.shortcuts.get("abbrev").map(String::as_str),
        Some("Ctrl+T")
    );
    assert_eq!(
        demo.shortcuts.get("s2s|s2t|s2hk|s2tw").map(String::as_str),
        Some("Ctrl+Shift+4"),
        "a shortcut toggling one group member is associated with the whole switch group"
    );

    let helper = catalog.find("wanxiang_helper").unwrap();
    assert_eq!(helper.role, "component");
    assert_eq!(helper.version, "1");
    assert!(helper.switches.is_empty());
}

#[test]
fn compiled_schema_overrides_menu_labels_and_order() {
    let ws = demo_workspace();
    // librime's compiled schema is the effective configuration after patches.
    write(
        &ws.path().join("build/wanxiang_demo.schema.yaml"),
        r#"schema:
  schema_id: wanxiang_demo
  name: 万象演示版（已编译）
  version: "1.0"
  description: 来自编译结果
switches:
  - name: ascii_mode
    states: [中文, 英文]
  - options: [s2s, s2t]
    states: [简体, 通繁]
"#,
    );
    write(
        &ws.path().join("default.custom.yaml"),
        "patch:\n  schema_list:\n    - schema: wanxiang_helper\n    - schema: wanxiang_demo\n",
    );
    let catalog = build_catalog(ws.path()).unwrap();
    let demo = catalog.find("wanxiang_demo").unwrap();
    assert_eq!(demo.name, "万象演示版（已编译）");
    assert_eq!(demo.source, "compiled");
    assert_eq!(demo.switches.len(), 2);
    assert_eq!(demo.switches[1].labels(), vec!["简体", "通繁"]);
    assert_eq!(
        demo.role, "primary",
        "role and dependencies come from source declaration"
    );
    assert_eq!(
        catalog.default_enabled,
        vec!["wanxiang_helper", "wanxiang_demo"]
    );
}

#[test]
fn schema_patch_preserves_unrelated_rime_patches() {
    let ws = demo_workspace();
    write(
        &ws.path().join("default.custom.yaml"),
        "# 我的自定义配置\npatch:\n  menu/page_size: 9\n  key_binder:\n    bindings:\n      - {when: composing, accept: Control+k, toggle: xxxxx}\n  'speller/algebra':\n    __patch:\n      - wanxiang_algebra:/pro/小鹤双拼\n",
    );
    let enabled = vec!["wanxiang_demo".to_string(), "wanxiang_helper".to_string()];
    let report = write_schema_patch(ws.path(), &enabled).unwrap();
    assert_eq!(report.schema_list, enabled);
    let text = fs::read_to_string(ws.path().join("default.custom.yaml")).unwrap();
    assert!(text.starts_with("# Managed by Imee"));
    let value: serde_yaml_ng::Value = serde_yaml_ng::from_str(&text).unwrap();
    let patch = value.get("patch").unwrap();
    assert_eq!(
        patch.get("menu/page_size").and_then(|v| v.as_u64()),
        Some(9)
    );
    assert!(patch.get("key_binder").unwrap().get("bindings").is_some());
    assert!(
        patch
            .get("speller/algebra")
            .unwrap()
            .get("__patch")
            .is_some(),
        "Rime __patch mappings must remain intact"
    );
    let list = patch.get("schema_list").unwrap().as_sequence().unwrap();
    let ids: Vec<_> = list
        .iter()
        .map(|v| v.get("schema").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["wanxiang_demo", "wanxiang_helper"]);

    // A second apply with a different order works and does not stack headers.
    let enabled2 = vec!["wanxiang_helper".to_string()];
    write_schema_patch(ws.path(), &enabled2).unwrap();
    let text2 = fs::read_to_string(ws.path().join("default.custom.yaml")).unwrap();
    assert_eq!(text2.matches("Managed by Imee").count(), 1);
    let catalog = build_catalog(ws.path()).unwrap();
    assert_eq!(catalog.default_enabled, vec!["wanxiang_helper"]);
}

#[test]
fn inspection_accepts_real_layout_and_explains_missing_parts() {
    let missing = inspect_source(Path::new(r"Z:\definitely\not\here\imee")).unwrap_err();
    assert!(missing.to_string().contains("找不到万象词库目录"));

    let empty = tempdir().unwrap();
    let report = inspect_source(empty.path()).unwrap();
    assert!(!report.valid);
    assert!(!report.errors.is_empty());

    let ws = demo_workspace();
    let report = inspect_source(ws.path()).unwrap();
    assert!(report.valid);
    assert_eq!(report.kind, "万象词库");
    assert_eq!(report.edition, "万象 Base");
    assert!(report.is_wanxiang);
    assert_eq!(report.counts.schema_files, 2);
    assert_eq!(report.counts.dict_files, 1);
    assert_eq!(report.counts.lua_files, 1);
    assert_eq!(report.counts.grammar_files, 0);
    assert!(report.warnings.iter().any(|w| w.contains("语法模型")));
    assert!(report.warnings.iter().any(|w| w.contains("opencc")));
    assert!(!report.warnings.iter().any(|w| w.contains("lua/")));
}

fn mirror_fixture() -> (tempfile::TempDir, tempfile::TempDir) {
    let src = demo_workspace();
    let gram = vec![b'G'; 256 * 1024];
    fs::write(src.path().join("wanxiang-demo.gram"), gram).unwrap();
    let big: Vec<u8> = (0..2_200_000u32).map(|i| (i % 251) as u8).collect();
    write(&src.path().join("dicts/demo.dict.yaml"), "placeholder");
    fs::write(src.path().join("dicts/demo.dict.yaml"), big).unwrap();
    write(&src.path().join("build/old-cache.bin"), "generated cache");
    write(&src.path().join("demo.userdb/block.lmdb"), "user data");
    write(
        &src.path().join("installation.yaml"),
        "should not be mirrored",
    );
    (src, tempdir().unwrap())
}

#[test]
fn mirror_is_non_destructive_incremental_and_skips_generated_state() {
    let (src, dst) = mirror_fixture();
    let target = dst.path().join("rime");
    let manifest = dst.path().join("state/mirror.json");
    let source_before: Vec<(String, Vec<u8>)> = [
        "wanxiang_demo.schema.yaml",
        "lua/wanxiang/demo.lua",
        "wanxiang-demo.gram",
        "dicts/demo.dict.yaml",
    ]
    .iter()
    .map(|rel| (rel.to_string(), fs::read(src.path().join(rel)).unwrap()))
    .collect();

    let report = mirror_source(src.path(), &target, &manifest).unwrap();
    assert_eq!(report.total_files, 7);
    assert_eq!(
        report.copied_files,
        report.total_files - report.linked_files
    );
    assert!(
        report.linked_files >= 2,
        "grammar and dict assets should be hard-linked on the same volume: {report:?}"
    );
    assert!(!target.join("build").exists());
    assert!(!target.join("demo.userdb").exists());
    assert!(!target.join("installation.yaml").exists());
    assert!(target.join("wanxiang_demo.schema.yaml").is_file());
    assert!(target.join("lua/wanxiang/demo.lua").is_file());
    // Hard links keep the dictionary bytes and metadata without duplicating 2+ MB.
    assert_eq!(
        fs::read(target.join("dicts/demo.dict.yaml")).unwrap(),
        fs::read(src.path().join("dicts/demo.dict.yaml")).unwrap()
    );
    assert!(target.join("wanxiang-demo.gram").is_file());

    // Config files are independent copies: editing the mirror must not touch the source.
    fs::write(
        target.join("wanxiang_demo.schema.yaml"),
        "# edited only in mirror",
    )
    .unwrap();
    assert_eq!(
        fs::read(src.path().join("wanxiang_demo.schema.yaml")).unwrap(),
        source_before[0].1
    );

    // Rime-generated state in the mirror is never tracked or cleaned by future syncs.
    write(&target.join("build/generated.bin"), "generated");
    write(&target.join("stats.userdb/data"), "learning data");
    let second = mirror_source(src.path(), &target, &manifest).unwrap();
    assert_eq!(
        second.copied_files, 1,
        "only the independently copied schema is repaired; linked assets and copies with matching metadata are reused"
    );
    assert_eq!(second.linked_files, 0);
    assert_eq!(second.reused_files, 6);
    assert!(target.join("build/generated.bin").is_file());
    assert!(target.join("stats.userdb/data").is_file());

    // Updating a source script propagates to the mirror.
    write(
        &src.path().join("lua/wanxiang/demo.lua"),
        "-- updated extension\nreturn {ok=true}\n",
    );
    let third = mirror_source(src.path(), &target, &manifest).unwrap();
    assert_eq!(third.copied_files, 1);
    assert!(
        fs::read_to_string(target.join("lua/wanxiang/demo.lua"))
            .unwrap()
            .contains("updated extension")
    );

    // Removing a source file removes only Imee's mirrored copy.
    fs::remove_file(src.path().join("lua/wanxiang/demo.lua")).unwrap();
    let fourth = mirror_source(src.path(), &target, &manifest).unwrap();
    assert_eq!(fourth.removed_files, 1);
    assert!(!target.join("lua/wanxiang/demo.lua").exists());
    assert!(target.join("build/generated.bin").is_file());
    assert!(target.join("stats.userdb/data").is_file());

    for (rel, bytes) in source_before {
        if rel == "lua/wanxiang/demo.lua" {
            continue;
        }
        assert_eq!(
            fs::read(src.path().join(&rel)).unwrap(),
            bytes,
            "source {rel} changed"
        );
    }
}

#[test]
fn mirror_refuses_target_inside_source() {
    let src = demo_workspace();
    let err = mirror_source(
        src.path(),
        &src.path().join("imee-work"),
        &src.path().join("manifest.json"),
    )
    .unwrap_err();
    assert!(err.to_string().contains("不能位于万象源目录"));
    assert!(!src.path().join("imee-work/rime").exists());
}

#[test]
fn settings_round_trip_and_isolated_pipe_names() {
    let a = AppPaths::new(std::env::temp_dir().join("imee-test-a"));
    let b = AppPaths::new(std::env::temp_dir().join("imee-test-b"));
    assert_ne!(a.pipe_name(), b.pipe_name());
    assert_eq!(
        a.pipe_name(),
        AppPaths::new(std::env::temp_dir().join("imee-test-a")).pipe_name()
    );
    assert!(a.pipe_name().starts_with(r"\\.\pipe\imee-engine-"));

    let dir = tempdir().unwrap();
    let paths = AppPaths::new(dir.path());
    let settings = Settings {
        wanxiang_path: Some(dir.path().join("我的词库").join("Rime")),
        engine_path: Some("C:/Rime/rime.dll".into()),
        shared_data_dir: Some("C:/Rime/data".into()),
        enabled_schemas: Some(vec!["wanxiang_pro".into(), "wanxiang_english".into()]),
        palette: "jade".into(),
        appearance: "dark".into(),
        show_comments: false,
        menu_hotkey: "Control+grave".into(),
        candidate_scale: 1.15,
        candidate_font: Some("KaiTi".into()),
        candidate_font_path: Some("D:/Imee/fonts/kai.ttf".into()),
        voice: imee_core::config::VoiceSettings {
            model_dir: Some("D:/Imee/models/sense-voice-int8".into()),
            language: "zh".into(),
            num_threads: 6,
            use_itn: false,
            ..Default::default()
        },
        ..Default::default()
    };
    paths.save_settings(&settings).unwrap();
    let bytes = fs::read(&paths.settings).unwrap();
    assert!(
        !bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "settings must be UTF-8 without BOM"
    );
    let loaded = paths.load_settings().unwrap();
    assert_eq!(loaded, settings);
    assert!(loaded.wanxiang_path.unwrap().ends_with("我的词库\\Rime") || cfg!(not(windows)));
}

#[cfg(windows)]
#[test]
fn machine_tsf_registration_is_guarded_by_elevation() {
    use imee_core::tsf_install;
    assert_eq!(
        tsf_install::input_method_tip(),
        "0804:{8E4B1F3A-2D76-4C9B-A7E1-5F0C3D8B6A21}{D1C6B52E-9C4A-4D77-8F0D-9C4E7A2B1F63}"
    );
    let exe = std::env::current_exe().unwrap();
    if !tsf_install::is_elevated() {
        // A developer machine may already have Imee installed by its elevated
        // installer. The unprivileged call must never change that state.
        let registered_before = tsf_install::is_registered_machine();
        let error = tsf_install::register_system(&exe).unwrap_err().to_string();
        assert!(error.contains("管理员权限"), "unexpected error: {error}");
        assert_eq!(tsf_install::is_registered_machine(), registered_before);
        let error = tsf_install::unregister_system().unwrap_err().to_string();
        assert!(error.contains("管理员权限"), "unexpected error: {error}");
        assert_eq!(tsf_install::is_registered_machine(), registered_before);
    }
}

#[test]
fn option_store_round_trips_groups_and_can_be_reset() {
    use imee_core::options::OptionStore;
    let dir = tempdir().unwrap();
    let path = dir.path().join("state").join("options.json");
    let mut store = OptionStore::default();
    assert!(store.set("wanxiang_pro", "super_tips", 1));
    assert!(store.set("wanxiang_pro", "s2s|s2t|s2hk|s2tw", 2));
    assert!(!store.set("wanxiang_pro", "super_tips", 1));
    store.save(&path).unwrap();
    let loaded = OptionStore::load(&path).unwrap();
    assert_eq!(loaded, store);
    assert_eq!(loaded.state("wanxiang_pro", "super_tips"), Some(1));
    assert_eq!(loaded.schema_count("wanxiang_pro"), 2);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("s2s|s2t|s2hk|s2tw"));
    assert!(!text.starts_with('\u{feff}'));
    let mut cleared = loaded.clone();
    assert_eq!(cleared.clear(Some("wanxiang_pro")), 2);
    assert!(cleared.schemas.is_empty());
    fs::write(&path, "not json").unwrap();
    assert!(OptionStore::load(&path).is_err());
}

#[test]
fn private_font_import_copies_font_into_install_fonts_directory() {
    let source = std::path::Path::new(r"C:\Windows\Fonts\simkai.ttf");
    if !source.is_file() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let (dest, family) = imee_core::fonts::import_private_font(source, dir.path()).unwrap();
    assert_eq!(dest.parent().unwrap(), dir.path().join("fonts"));
    assert_eq!(fs::read(&dest).unwrap(), fs::read(source).unwrap());
    assert_eq!(family, "KaiTi", "persist the English GDI-resolvable family");
    assert!(
        fs::metadata(source).unwrap().len() > 0,
        "original font stays intact"
    );
}
