//! Speech model download integrity and offline tokenizer provisioning tests.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use std::path::{Path, PathBuf};

use axum::Router;
use axum::http::header;
use axum::routing::get;
use cooee_ffi::voice::{SpeechStoreHandle, SpeechVariant};

use crate::common::serve;

fn variant(name: &str) -> SpeechVariant {
    SpeechVariant {
        name: name.into(),
        repo: "argmaxinc/whisperkit-coreml".into(),
        label: name.into(),
        megabytes: 626,
        note: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn truncated_model_response_is_rejected_without_marking_ready_or_pruning_old_model() {
    let tree_json = r#"[
        {"type":"file","path":"fast/config.json","size":15},
        {"type":"file","path":"fast/AudioEncoder.mlmodelc/model.mil","size":20}
    ]"#;
    let app = Router::new()
        .route(
            "/api/models/argmaxinc/whisperkit-coreml/tree/main/fast",
            get(move || async move { ([(header::CONTENT_TYPE, "application/json")], tree_json) }),
        )
        .route(
            "/argmaxinc/whisperkit-coreml/resolve/main/fast/config.json",
            get(|| async { b"{\"ok\":true}1234".as_slice() }),
        )
        // HTTP 200 but only 5 bytes instead of advertised 20 bytes.
        .route(
            "/argmaxinc/whisperkit-coreml/resolve/main/fast/AudioEncoder.mlmodelc/model.mil",
            get(|| async { b"SHORT".as_slice() }),
        );
    let base = serve(app).await;

    let root = std::env::temp_dir().join(format!("cooee-ffi-trunc-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let handle = SpeechStoreHandle::new(root.to_string_lossy().into_owned()).unwrap();

    let old = variant("old_model");
    let old_dir = handle.mark_fetched(old.clone()).unwrap();
    assert_eq!(handle.ready_folder(old.clone()), Some(old_dir.clone()));

    let fast = variant("fast");
    let err = handle
        .download_variant(fast.clone(), Some(base), None)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("incomplete speech file"),
        "unexpected error: {err}"
    );
    assert!(handle.ready_folder(fast.clone()).is_none());
    assert_eq!(handle.ready_folder(old), Some(old_dir.clone()));
    assert!(Path::new(&old_dir).exists());

    let fast_dir = PathBuf::from(handle.folder(fast).unwrap());
    assert!(!fast_dir.join("fetched").exists());
    assert!(!fast_dir.join("AudioEncoder.mlmodelc/model.mil").exists());
    assert!(
        !fast_dir
            .join("AudioEncoder.mlmodelc/model.mil.part")
            .exists()
    );

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_or_truncated_tokenizer_blocks_promotion_and_preserves_previous_model() {
    let tree_json = r#"[
        {"type":"file","path":"openai_whisper-base/config.json","size":34}
    ]"#;
    let tok_tree_json = r#"[
        {"type":"file","path":"tokenizer.json","size":12},
        {"type":"file","path":"tokenizer_config.json","size":16}
    ]"#;
    let app = Router::new()
        .route(
            "/api/models/argmaxinc/whisperkit-coreml/tree/main/openai_whisper-base",
            get(move || async move { ([(header::CONTENT_TYPE, "application/json")], tree_json) }),
        )
        .route(
            "/argmaxinc/whisperkit-coreml/resolve/main/openai_whisper-base/config.json",
            get(|| async { br#"{"vocab_size":51865,"d_model":512}"#.as_slice() }),
        )
        .route(
            "/api/models/openai/whisper-base/tree/main",
            get(move || async move {
                ([(header::CONTENT_TYPE, "application/json")], tok_tree_json)
            }),
        )
        .route(
            "/openai/whisper-base/resolve/main/tokenizer.json",
            get(|| async { b"{\"tok\":true}".as_slice() }),
        )
        // Truncated tokenizer_config.json: 4 bytes instead of advertised 16 bytes.
        .route(
            "/openai/whisper-base/resolve/main/tokenizer_config.json",
            get(|| async { b"{}\n\n".as_slice() }),
        );
    let base = serve(app).await;

    let root = std::env::temp_dir().join(format!("cooee-ffi-tok-trunc-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let handle = SpeechStoreHandle::new(root.to_string_lossy().into_owned()).unwrap();

    let old = variant("old_model");
    let old_dir = handle.mark_fetched(old.clone()).unwrap();

    let base_variant = variant("openai_whisper-base");
    let err = handle
        .download_variant(base_variant.clone(), Some(base), None)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("incomplete speech file"),
        "unexpected error: {err}"
    );
    assert!(handle.ready_folder(base_variant).is_none());
    assert_eq!(handle.ready_folder(old), Some(old_dir));

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn ready_folder_becomes_none_if_provisioned_tokenizer_is_deleted() {
    let tree_json = r#"[
        {"type":"file","path":"openai_whisper-tiny/config.json","size":34}
    ]"#;
    let tok_tree_json = r#"[
        {"type":"file","path":"tokenizer.json","size":12},
        {"type":"file","path":"tokenizer_config.json","size":17}
    ]"#;
    let app = Router::new()
        .route(
            "/api/models/argmaxinc/whisperkit-coreml/tree/main/openai_whisper-tiny",
            get(move || async move { ([(header::CONTENT_TYPE, "application/json")], tree_json) }),
        )
        .route(
            "/argmaxinc/whisperkit-coreml/resolve/main/openai_whisper-tiny/config.json",
            get(|| async { br#"{"vocab_size":51865,"d_model":384}"#.as_slice() }),
        )
        .route(
            "/api/models/openai/whisper-tiny/tree/main",
            get(move || async move {
                ([(header::CONTENT_TYPE, "application/json")], tok_tree_json)
            }),
        )
        .route(
            "/openai/whisper-tiny/resolve/main/tokenizer.json",
            get(|| async { b"{\"tok\":true}".as_slice() }),
        )
        .route(
            "/openai/whisper-tiny/resolve/main/tokenizer_config.json",
            get(|| async { b"{\"cfg\":\"whisper\"}".as_slice() }),
        );
    let base = serve(app).await;

    let root = std::env::temp_dir().join(format!("cooee-ffi-tok-del-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let handle = SpeechStoreHandle::new(root.to_string_lossy().into_owned()).unwrap();
    let tiny = variant("openai_whisper-tiny");

    let folder = handle
        .download_variant(tiny.clone(), Some(base), None)
        .await
        .unwrap();
    assert_eq!(handle.ready_folder(tiny.clone()), Some(folder));

    let tok_json =
        PathBuf::from(handle.tokenizer_folder()).join("models/openai/whisper-tiny/tokenizer.json");
    assert!(tok_json.is_file());
    std::fs::remove_file(&tok_json).unwrap();
    assert!(handle.ready_folder(tiny).is_none());

    std::fs::remove_dir_all(&root).ok();
}

fn gated_model_router(
    payload: &'static [u8],
    hits: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    entered: std::sync::Arc<tokio::sync::Notify>,
    release: std::sync::Arc<tokio::sync::Notify>,
) -> Router {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    let tree_json = format!(
        r#"[
            {{"type":"file","path":"openai_whisper-base/config.json","size":{}}},
            {{"type":"file","path":"openai_whisper-base/tokenizer.json","size":12}},
            {{"type":"file","path":"openai_whisper-base/tokenizer_config.json","size":17}}
        ]"#,
        payload.len()
    );
    Router::new()
        .route(
            "/api/models/argmaxinc/whisperkit-coreml/tree/main/openai_whisper-base",
            get(move || {
                let body = tree_json.clone();
                async move { ([(header::CONTENT_TYPE, "application/json")], body) }
            }),
        )
        .route(
            "/argmaxinc/whisperkit-coreml/resolve/main/openai_whisper-base/config.json",
            get(move || {
                let hits = Arc::clone(&hits);
                let entered = Arc::clone(&entered);
                let release = Arc::clone(&release);
                async move {
                    if hits.fetch_add(1, Ordering::SeqCst) == 0 {
                        entered.notify_one();
                        release.notified().await;
                    }
                    payload
                }
            }),
        )
        .route(
            "/argmaxinc/whisperkit-coreml/resolve/main/openai_whisper-base/tokenizer.json",
            get(|| async { b"{\"tok\":true}".as_slice() }),
        )
        .route(
            "/argmaxinc/whisperkit-coreml/resolve/main/openai_whisper-base/tokenizer_config.json",
            get(|| async { b"{\"cfg\":\"whisper\"}".as_slice() }),
        )
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_downloads_across_handles_do_not_interfere_or_corrupt_files() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;

    let payload = b"0123456789abcdef0123456789abcdef";
    let hits = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let app = gated_model_router(
        payload,
        Arc::clone(&hits),
        Arc::clone(&entered),
        Arc::clone(&release),
    );
    let base = serve(app).await;

    let root = std::env::temp_dir().join(format!("cooee-ffi-concurrent-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let root_str = root.to_string_lossy().into_owned();
    let h1 = SpeechStoreHandle::new(root_str.clone()).unwrap();
    let h2 = SpeechStoreHandle::new(root_str).unwrap();
    let model = variant("openai_whisper-base");

    let t1 = tokio::spawn({
        let (h1, model, base) = (Arc::clone(&h1), model.clone(), base.clone());
        async move { h1.download_variant(model, Some(base), None).await }
    });
    entered.notified().await;

    let t2 = tokio::spawn({
        let (h2, model) = (Arc::clone(&h2), model.clone());
        async move { h2.download_variant(model, Some(base), None).await }
    });
    tokio::task::yield_now().await;
    release.notify_one();

    let (r1, r2) = tokio::join!(t1, t2);
    let (dir1, dir2) = (r1.unwrap().unwrap(), r2.unwrap().unwrap());
    assert_eq!(dir1, dir2);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    assert_eq!(
        std::fs::read(Path::new(&dir1).join("config.json")).unwrap(),
        payload
    );
    let leftovers: Vec<_> = std::fs::read_dir(&dir1)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().contains(".part"))
        .collect();
    assert!(leftovers.is_empty(), "leftover .part files: {leftovers:?}");
    std::fs::remove_dir_all(&root).ok();
}
