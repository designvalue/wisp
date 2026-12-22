//! Wisp desktop application core.
//!
//! Presentation (React) → Tauri IPC (`commands.rs`) → application core
//! (`recording.rs`, `transcription.rs`, `models.rs`, `tray.rs`) →
//! `wisp-audio` / `wisp-transcription` / `wisp-models` / `wisp-storage` crates.
//! See docs/ARCHITECTURE.md.

mod app_icons;
#[cfg(target_os = "macos")]
mod ax;
mod call_mute;
mod call_names;
mod applock;
mod location;
mod audio_protocol;
mod calendar;
mod chatgpt;
mod cloud;
mod commands;
mod detection;
mod error;
mod export;
mod handoff;
mod import;
mod live_notes;
mod intelligence;
mod models;
mod notify;
mod power;
mod recording;
mod state;
mod storage_guard;
mod tray;
mod transcription;
mod knowledge;
mod mcp;
mod profile;
mod updates;
mod memory;
mod prep;
mod translation;
mod vault;
mod backup;
mod widget;
mod worker;

pub use worker::{worker_main, WORKER_ARG};
pub use mcp::{main as mcp_main, ARG as MCP_ARG};

use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use state::AppState;

/// Global start/stop shortcut (FR-01.07): two keys, Option+R on macOS and
/// Alt+R on Windows/Linux. While Wisp runs, this combination is reserved
/// system-wide (on macOS it no longer types "®").
fn toggle_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::ALT), Code::KeyR)
}

fn shortcut_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌥ R"
    } else {
        "Alt R"
    }
}

/// While sign-in is pending (ADR 0011), only the sign-in screen and the call
/// prompt get answers; every other command is refused here.
fn gated<R: tauri::Runtime>(
    handler: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if applock::is_locked() && !applock::allowed_while_locked(invoke.message.command()) {
            invoke.resolver.reject("Wisp is locked. Sign in first.");
            return true;
        }
        handler(invoke)
    }
}

/// Data can't be opened: the window shows why (and, when it may help, asks
/// for the recovery key). Nothing else starts and nothing on disk is touched.
fn locked(app: &mut tauri::App, why: vault::Locked) -> Result<(), Box<dyn std::error::Error>> {
    tracing::error!(recoverable = why.recoverable, "{}", why.reason);
    app.manage(why);
    READY.store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

/// Set once the data is open (or Wisp is locked). The page can load while
/// startup still waits on the keychain prompt; it asks `lock_status` first,
/// which waits for this, so no command runs before the data is ready.
pub static READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One Wisp per data folder: a second copy (e.g. launch at login plus a
/// click) would recover the first one's live recording as "interrupted" and
/// race it on keys and files. Held for the life of the process.
pub struct DataLock(#[allow(dead_code)] std::fs::File);

fn lock_data_dir(dir: &std::path::Path) -> std::io::Result<Option<DataLock>> {
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(".lock"))?;
    // After a restart (recovery key, new data location) the old process may
    // still be exiting: give it a few seconds.
    for _ in 0..20 {
        match f.try_lock() {
            Ok(()) => return Ok(Some(DataLock(f))),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(250)),
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
    Ok(None)
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            // Debug detail only in development builds (PRD §12: no sensitive logs).
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                if cfg!(debug_assertions) { "info,wisp=debug,wisp_lib=debug" } else { "info" }.into()
            }),
        )
        .init();

    let shortcut = toggle_shortcut();
    let app = tauri::Builder::default()
        // A second launch shows the running Wisp instead of starting another.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_main_window(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, sc, event| {
                    if sc == &shortcut && event.state() == ShortcutState::Pressed {
                        recording::toggle(app);
                    }
                })
                .build(),
        )
        .register_asynchronous_uri_scheme_protocol(audio_protocol::SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let webview = ctx.webview_label().to_string();
            std::thread::spawn(move || responder.respond(audio_protocol::serve(&app, &webview, &request)));
        })
        .setup(move |app| {
            let default_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&default_dir)?;
            // The data may live elsewhere (ADR 0012); a pending move happens here,
            // before anything is opened.
            let data_dir = match location::prepare(&default_dir) {
                Ok(d) => d,
                Err(reason) => return locked(app, vault::Locked { reason, recoverable: false, location_missing: true }),
            };
            std::fs::create_dir_all(data_dir.join("recordings"))?;
            tracing::info!(dir = %data_dir.display(), "data directory");
            match lock_data_dir(&data_dir) {
                Ok(Some(lock)) => {
                    app.manage(lock);
                }
                Ok(None) => {
                    tracing::warn!("Wisp is already running with this data folder; quitting");
                    std::process::exit(0);
                }
                Err(e) => return locked(app, vault::Locked::fatal(format!("Wisp couldn't open its data folder ({e})."))),
            }

            // Encryption at rest (PRD §12): unlock, convert older plaintext
            // data, open the encrypted database.
            let vault = match vault::unlock(&data_dir) {
                Ok(v) => v,
                Err(why) => return locked(app, why),
            };
            wisp_crypto::install(vault.master.clone());
            let db_path = data_dir.join("wisp.db");
            let converted = match vault::encrypt_database(&db_path, &vault) {
                Ok(c) => c,
                Err(msg) => return locked(app, vault::Locked::fatal(msg)),
            };
            let db = match wisp_storage::Db::open(&db_path, vault.db_key().bytes()) {
                Ok(db) => db,
                Err(wisp_storage::StorageError::WrongKey) => {
                    return locked(
                        app,
                        vault::Locked {
                            reason: "The encryption key in the system keychain doesn't open your meetings database.".into(),
                            recoverable: true,
                            location_missing: false,
                        },
                    )
                }
                Err(e) => return Err(e.into()),
            };
            if converted {
                tracing::info!("database encrypted");
                let _ = db.log_privacy_event("database_encrypted", None, None);
            }
            app.manage(vault::VaultInfo { store: vault.store });
            drop(vault);
            location::finish(&default_dir, &data_dir, &db);
            app.manage(AppState::new(data_dir, db));
            app.manage(location::Planned::default());
            applock::init(&app.state::<AppState>());
            READY.store(true, std::sync::atomic::Ordering::SeqCst);
            app.manage(models::Downloads::default());
            app.manage(export::Exported::default());
            app.manage(backup::Restore::default());
            app.manage(knowledge::QueryEngine::default());

            let state = app.state::<AppState>();
            match recording::recover_interrupted(&state) {
                Ok(0) => {}
                Ok(n) => tracing::warn!(count = n, "recovered interrupted recordings"),
                Err(e) => tracing::error!(error = %e, "crash recovery failed"),
            }
            if let Err(e) = recording::apply_retention(&state) {
                tracing::error!(error = %e, "retention cleanup failed");
            }
            vault::seal_old_recordings(app.handle().clone());
            models::install_bundled(app.handle());

            tray::build(app.handle())?;
            let registered = match app.global_shortcut().register(shortcut) {
                Ok(()) => true,
                Err(e) => {
                    // Another app may own the combination; recording still works from the UI/tray.
                    tracing::warn!(error = %e, "could not register global shortcut");
                    false
                }
            };
            app.manage(commands::ShortcutInfo { label: shortcut_label().into(), registered });
            recording::spawn_level_ticker(app.handle().clone());
            storage_guard::spawn_monitor(app.handle().clone());
            detection::spawn(app.handle().clone());
            if let Err(e) = transcription::init(app.handle()) {
                tracing::error!(error = %e, "transcription worker failed to start");
            }
            knowledge::index_all(app.handle());
            updates::spawn(app.handle().clone());
            calendar::spawn(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            // FR-01.04 background operation: closing the window keeps Wisp in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Locked out of the data: there is no tray, so closing quits.
                if window.try_state::<vault::Locked>().is_some() {
                    window.app_handle().exit(1);
                    return;
                }
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(gated(tauri::generate_handler![
            commands::widget_open,
            commands::backup_overview,
            commands::backup_export,
            commands::backup_cancel,
            commands::backup_choose,
            commands::backup_unlock,
            commands::backup_import,
            commands::backup_discard,
            commands::list_meetings,
            commands::get_meeting,
            commands::update_meeting,
            commands::delete_meeting,
            commands::save_notes,
            commands::start_recording,
            commands::stop_recording,
            commands::pause_recording,
            commands::resume_recording,
            commands::set_mic_muted,
            commands::create_notes_meeting,
            commands::call_mute_access,
            commands::allow_call_mute,
            commands::cancel_recording,
            commands::recording_status,
            commands::list_input_devices,
            commands::start_audio_test,
            commands::stop_audio_test,
            commands::system_audio_support,
            commands::open_privacy_settings,
            commands::get_launch_at_login,
            commands::set_launch_at_login,
            commands::update_transcript_segment,
            commands::set_segment_speaker,
            commands::rename_speaker,
            commands::merge_speakers,
            commands::list_actions,
            commands::create_action,
            commands::update_action,
            commands::delete_action,
            commands::get_settings,
            commands::set_setting,
            commands::system_info,
            commands::shortcut_info,
            commands::list_models,
            commands::download_model,
            commands::cancel_model_download,
            commands::delete_model,
            commands::select_model,
            commands::transcribe_meeting,
            commands::cancel_transcription,
            commands::get_intelligence,
            commands::summarize_meeting,
            commands::cancel_summary,
            commands::set_decision_status,
            commands::delete_decision,
            commands::edit_summary,
            commands::summary_versions,
            commands::summary_version,
            commands::restore_summary,
            commands::live_notes,
            commands::ai_info,
            commands::export_info,
            commands::export_meeting,
            commands::cancel_export,
            commands::reveal_in_folder,
            commands::detection_status,
            commands::answer_detection,
            commands::detection_preview,
            commands::remembered_voices,
            commands::forget_voice,
            commands::import_transcript,
            commands::set_audio_choice,
            commands::detection_apps,
            commands::call_app_icons,
            commands::translate_meeting,
            commands::cancel_translation,
            commands::clear_translation,
            commands::search,
            commands::search_status,
            commands::ask,
            commands::cloud_settings,
            commands::save_cloud_settings,
            commands::set_provider_key,
            commands::test_provider,
            commands::cloud_preview,
            commands::cloud_approve,
            commands::cloud_forget_approvals,
            commands::chatgpt_status,
            commands::chatgpt_sign_in,
            commands::chatgpt_sign_out,
            commands::chatgpt_welcomed,
            commands::chatgpt_manage_usage,
            commands::handoff_prompt,
            commands::handoff_import,
            commands::mcp_info,
            commands::get_profile,
            commands::save_profile,
            commands::update_status,
            commands::update_check,
            commands::update_install,
            commands::update_set_options,
            commands::calendar_status,
            commands::calendar_connect,
            commands::calendar_add_link,
            commands::calendar_remove,
            commands::calendar_set_enabled,
            commands::calendar_sync,
            commands::calendar_upcoming,
            commands::calendar_attendee_hints,
            commands::meeting_people,
            commands::calendar_join,
            commands::calendar_set_app,
            commands::calendar_clear_app,
            commands::calendar_open_guide,
            commands::open_website,
            commands::reveal_data_folder,
            commands::save_mcp_settings,
            commands::set_meeting_shared,
            commands::memory_overview,
            commands::create_memory,
            commands::update_memory,
            commands::delete_memory,
            commands::clear_memory,
            commands::known_people,
            commands::prepare_brief,
            commands::encryption_status,
            commands::third_party_notices,
            commands::lock_status,
            commands::unlock_with_recovery_key,
            commands::recovery_key,
            commands::app_lock_status,
            commands::app_unlock,
            commands::app_lock_set,
            commands::app_sign_out,
            commands::list_spaces,
            commands::create_space,
            commands::rename_space,
            commands::delete_space,
            commands::move_to_space,
            commands::data_location,
            commands::data_location_choose,
            commands::data_location_apply,
            commands::data_location_reset,
        ]))
        .build(tauri::generate_context!())
        .expect("error while building Wisp");

    app.run(|app, event| match event {
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => tray::show_main_window(app),
        RunEvent::ExitRequested { .. } if app.try_state::<AppState>().is_some() => {
            // Finalize any in-progress recording so no audio is lost on quit.
            if recording::status(&app.state()).map(|s| s.active).unwrap_or(false) {
                let _ = recording::stop(app);
            }
            // No speech engine outlives Wisp; an unfinished job resumes next launch.
            transcription::shutdown(app);
        }
        _ => {}
    });
}

#[cfg(test)]
mod permission_tests {
    /// Every command handled is declared in build.rs and allowed for the main
    /// window, so none is reachable without a capability (and none missing).
    #[test]
    fn every_command_is_declared_and_granted() {
        let lib = include_str!("lib.rs");
        let start = lib.find("tauri::generate_handler![").unwrap();
        let block = &lib[start..start + lib[start..].find("]))").unwrap()];
        let handled: Vec<&str> = block.split("commands::").skip(1).map(|s| s.split(',').next().unwrap().trim()).collect();
        let build = include_str!("../build.rs");
        let perms = include_str!("../permissions/windows.toml");
        assert!(handled.len() > 50);
        for c in &handled {
            assert!(build.contains(&format!("\"{c}\",")), "{c} missing from build.rs COMMANDS");
            assert!(perms.contains(&format!("\"allow-{}\"", c.replace('_', "-"))), "{c} missing from permissions/windows.toml");
        }
    }
}
