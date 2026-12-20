#![allow(clippy::unwrap_used, reason = "test fails loudly on bad fixtures")]

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_store() -> (PathBuf, SpeechStore) {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cooee-speech-store-{}-{n}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    let store = SpeechStore::new(dir.clone());
    (dir, store)
}

fn variant(name: &str, repo: Option<&str>) -> SpeechVariant {
    SpeechVariant {
        name: name.into(),
        repo: repo.map(str::to_owned),
        label: name.into(),
        megabytes: 626,
        note: None,
    }
}

#[test]
fn persists_pick_markers_and_prunes_replaced_variants() {
    let (dir, store) = temp_store();
    let fast = variant("fast", None);
    let best = variant("best", Some("org/repo"));

    assert!(store.ready_dir(&fast).is_none());
    let fast_dir = store.mark_fetched(&fast).unwrap();
    assert_eq!(store.ready_dir(&fast), Some(fast_dir.clone()));

    let best_dir = store.mark_fetched(&best).unwrap();
    assert_eq!(store.ready_dir(&best), Some(best_dir.clone()));

    store.prune_others(&best).unwrap();
    assert!(store.ready_dir(&fast).is_none());
    assert!(!fast_dir.exists());
    assert_eq!(store.ready_dir(&best), Some(best_dir));

    let catalog = SpeechCatalog {
        default: "best".into(),
        pause: Some(900),
        models: vec![best.clone()],
        voices: vec![],
        default_voice: None,
        broken: None,
    };
    store
        .save_pick(&SpeechPick {
            name: Some("retired".into()),
            kept: Some(fast),
        })
        .unwrap();
    let (reconciled, notice) = store.reconcile(&catalog).unwrap();
    assert!(notice.unwrap().contains("no longer offered"));
    assert_eq!(reconciled.name, None);
    assert_eq!(reconciled.kept.unwrap().name, "best");
    let reloaded = SpeechStore::new(dir.clone()).load_pick();
    assert_eq!(reloaded.kept.unwrap().name, "best");

    store.remove(&best).unwrap();
    assert!(store.ready_dir(&best).is_none());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn rejects_unsafe_variant_names_repos_and_file_paths() {
    let (dir, store) = temp_store();
    let bad_name = variant("../escape", None);
    assert!(store.model_dir(&bad_name).is_err());

    let dot_name = variant(".", None);
    assert!(store.model_dir(&dot_name).is_err());
    assert!(store.model_dir(&variant("fast", Some("./repo"))).is_err());
    assert!(store.model_dir(&variant("fast", Some("org/."))).is_err());
    assert!(store.tokenizer_repo_dir("./repo").is_err());
    assert!(store.tokenizer_repo_dir("org/.").is_err());

    let sibling = variant("fast", None);
    let sibling_dir = store.mark_fetched(&sibling).unwrap();
    assert!(store.remove(&dot_name).is_err());
    assert_eq!(store.ready_dir(&sibling), Some(sibling_dir));

    let bad_repo = variant("fast", Some("bad/repo/extra"));
    assert!(store.model_dir(&bad_repo).is_err());
    assert!(store.tokenizer_repo_dir("../bad/repo").is_err());

    let ok = variant("fast", None);
    assert!(store.resolve_model_file(&ok, "config.json").is_ok());
    assert!(
        store
            .resolve_model_file(&ok, "AudioEncoder.mlmodelc/model.mil")
            .is_ok()
    );
    assert!(store.resolve_model_file(&ok, ".").is_err());
    assert!(store.resolve_model_file(&ok, "../outside").is_err());
    assert!(store.resolve_model_file(&ok, "/abs/path").is_err());
    assert!(store.resolve_model_file(&ok, "fetched").is_err());
    assert!(
        store
            .resolve_tokenizer_file("openai/whisper-large-v3", "tokenizer.json")
            .is_ok()
    );
    assert!(
        store
            .resolve_tokenizer_file("openai/whisper-large-v3", "../escape")
            .is_err()
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn ready_dir_requires_provisioned_tokenizer_when_recorded_in_marker() {
    let (dir, store) = temp_store();
    let v3 = variant("openai_whisper-large-v3-v20240930_626MB", None);
    let repo = "openai/whisper-large-v3";

    let model_dir = store.mark_fetched_with_tokenizer(&v3, Some(repo)).unwrap();
    assert!(store.ready_dir(&v3).is_none());

    let tok_dir = store.tokenizer_repo_dir(repo).unwrap();
    fs::create_dir_all(&tok_dir).unwrap();
    fs::write(tok_dir.join("tokenizer.json"), b"{}").unwrap();
    assert!(store.ready_dir(&v3).is_none());

    fs::write(tok_dir.join("tokenizer_config.json"), b"{}").unwrap();
    assert_eq!(store.ready_dir(&v3), Some(model_dir.clone()));

    assert_eq!(
        SpeechStore::infer_tokenizer_repo(&v3.name, &model_dir),
        "openai/whisper-large-v3"
    );
    fs::write(
        model_dir.join("config.json"),
        br#"{"vocab_size":51864,"d_model":384}"#,
    )
    .unwrap();
    assert_eq!(
        SpeechStore::infer_tokenizer_repo("opaque_custom_name", &model_dir),
        "openai/whisper-tiny.en"
    );
    fs::remove_dir_all(&dir).ok();
}
