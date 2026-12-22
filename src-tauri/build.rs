//! Builds the AI engine (`wisp-llm`, llama.cpp) before the app, so Tauri can
//! bundle it next to Wisp as a sidecar (`bundle.externalBin`). It is a
//! separate executable because llama.cpp and whisper.cpp each bundle their
//! own ggml, which must not be linked into one binary.
//!
//! The engine is always built in release mode, in `target/sidecar`, so it
//! never contends with the outer build's lock. Set `WISP_SIDECAR=<path>` to
//! use a prebuilt engine instead.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    for p in ["crates/wisp-llm-engine/src", "crates/wisp-llm-engine/Cargo.toml", "crates/wisp-llm/src", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={p}");
    }
    println!("cargo:rerun-if-env-changed=WISP_SIDECAR");

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let target = std::env::var("TARGET").unwrap();
    let host = std::env::var("HOST").unwrap();
    let exe = if target.contains("windows") { ".exe" } else { "" };
    let dest_dir = manifest_dir.join("binaries");
    let dest = dest_dir.join(format!("wisp-llm-{target}{exe}"));

    let built = if let Ok(prebuilt) = std::env::var("WISP_SIDECAR") {
        PathBuf::from(prebuilt)
    } else {
        let target_dir = manifest_dir.join("target").join("sidecar");
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let mut cmd = Command::new(cargo);
        cmd.current_dir(&manifest_dir)
            .args(["build", "--release", "--locked", "-p", "wisp-llm-engine", "--target-dir"])
            .arg(&target_dir)
            // Settings meant for the outer build must not leak into this one.
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_BUILD_TARGET");
        if target != host {
            cmd.args(["--target", &target]);
        }
        if target.ends_with("windows-msvc") {
            // The Windows build links the C runtime statically (.cargo/config.toml).
            // llama.cpp's CMake files use the newer runtime setting, which ignores
            // the /MT flag LLAMA_STATIC_CRT passes and defaults to /MD; llama-cpp-sys
            // forwards CMAKE_* variables to CMake, so name the runtime directly.
            cmd.env("CMAKE_MSVC_RUNTIME_LIBRARY", "MultiThreaded");
        }
        let status = cmd.status().expect("could not run cargo to build the AI engine");
        assert!(status.success(), "building the AI engine (wisp-llm-engine) failed");
        let mut out = target_dir;
        if target != host {
            out = out.join(&target);
        }
        out.join("release").join(format!("wisp-llm{exe}"))
    };
    std::fs::create_dir_all(&dest_dir).unwrap();
    let fresh = std::fs::metadata(&dest).and_then(|d| d.modified()).ok() >= std::fs::metadata(&built).and_then(|b| b.modified()).ok()
        && dest.exists();
    if !fresh {
        std::fs::copy(&built, &dest).unwrap_or_else(|e| panic!("could not copy the AI engine from {}: {e}", built.display()));
    }

    // App commands are declared so each window gets only the ones it needs
    // (capabilities/*.json, permissions/windows.toml). A test checks this
    // list against `generate_handler!` in lib.rs.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)))
        .expect("tauri build");
}

/// Every command in `generate_handler!` (src/lib.rs).
const COMMANDS: &[&str] = &[
    "widget_open",
    "backup_overview",
    "backup_export",
    "backup_cancel",
    "backup_choose",
    "backup_unlock",
    "backup_import",
    "backup_discard",
    "list_meetings",
    "get_meeting",
    "update_meeting",
    "delete_meeting",
    "save_notes",
    "start_recording",
    "stop_recording",
    "pause_recording",
    "resume_recording",
    "set_mic_muted",
    "create_notes_meeting",
    "call_mute_access",
    "allow_call_mute",
    "cancel_recording",
    "recording_status",
    "list_input_devices",
    "start_audio_test",
    "stop_audio_test",
    "system_audio_support",
    "open_privacy_settings",
    "get_launch_at_login",
    "set_launch_at_login",
    "update_transcript_segment",
    "set_segment_speaker",
    "rename_speaker",
    "merge_speakers",
    "list_actions",
    "create_action",
    "update_action",
    "delete_action",
    "get_settings",
    "set_setting",
    "system_info",
    "shortcut_info",
    "list_models",
    "download_model",
    "cancel_model_download",
    "delete_model",
    "select_model",
    "transcribe_meeting",
    "cancel_transcription",
    "get_intelligence",
    "summarize_meeting",
    "cancel_summary",
    "set_decision_status",
    "delete_decision",
    "edit_summary",
    "summary_versions",
    "summary_version",
    "restore_summary",
    "live_notes",
    "ai_info",
    "export_info",
    "export_meeting",
    "cancel_export",
    "reveal_in_folder",
    "detection_status",
    "answer_detection",
    "detection_preview",
    "remembered_voices",
    "forget_voice",
    "import_transcript",
    "set_audio_choice",
    "detection_apps",
    "call_app_icons",
    "translate_meeting",
    "cancel_translation",
    "clear_translation",
    "search",
    "search_status",
    "ask",
    "cloud_settings",
    "save_cloud_settings",
    "set_provider_key",
    "test_provider",
    "cloud_preview",
    "cloud_approve",
    "cloud_forget_approvals",
    "chatgpt_status",
    "chatgpt_sign_in",
    "chatgpt_sign_out",
    "chatgpt_welcomed",
    "chatgpt_manage_usage",
    "handoff_prompt",
    "handoff_import",
    "mcp_info",
    "get_profile",
    "save_profile",
    "update_status",
    "update_check",
    "update_install",
    "update_set_options",
    "calendar_status",
    "calendar_connect",
    "calendar_add_link",
    "calendar_remove",
    "calendar_set_enabled",
    "calendar_sync",
    "calendar_upcoming",
    "calendar_attendee_hints",
    "meeting_people",
    "calendar_join",
    "calendar_set_app",
    "calendar_clear_app",
    "calendar_open_guide",
    "open_website",
    "reveal_data_folder",
    "save_mcp_settings",
    "set_meeting_shared",
    "memory_overview",
    "create_memory",
    "update_memory",
    "delete_memory",
    "clear_memory",
    "known_people",
    "prepare_brief",
    "encryption_status",
    "third_party_notices",
    "lock_status",
    "unlock_with_recovery_key",
    "recovery_key",
    "app_lock_status",
    "app_unlock",
    "app_lock_set",
    "app_sign_out",
    "list_spaces",
    "create_space",
    "rename_space",
    "delete_space",
    "move_to_space",
    "data_location",
    "data_location_choose",
    "data_location_apply",
    "data_location_reset",
];
