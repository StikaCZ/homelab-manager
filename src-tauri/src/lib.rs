// Shared by both versions: the desktop app (feature "desktop") and the web
// version in Docker (feature "web", see web.rs and bin/web.rs).
mod adopt;
mod alerts;
mod appupdate;
mod autoupdate;
mod catalog;
mod chunky;
mod disk;
mod docker;
mod game;
mod gamewatch;
mod health;
mod history;
mod ipban;
mod jellyfin;
mod maintenance;
mod map;
mod media;
mod mods;
mod nightly;
mod offsite;
mod players;
mod public;
mod rustmods;
mod schedules;
mod scripts;
mod security;
mod settings;
mod setup;
mod ssh;
mod stats;
mod statuspage;
mod tmod;
mod upnp;
mod versions;
mod weekly;
#[cfg(feature = "web")]
pub mod web;

#[cfg(feature = "desktop")]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            docker::check_connection,
            appupdate::app_update_info,
            health::health_check,
            security::security_check,
            scripts::scripts_refresh,
            security::security_fix,
            weekly::summary_get,
            weekly::summary_set,
            weekly::summary_send_now,
            chunky::chunky_status,
            chunky::chunky_start,
            chunky::chunky_action,
            chunky::chunky_auto,
            chunky::dh_start,
            chunky::dh_stop,
            gamewatch::gamewatch_get,
            gamewatch::gamewatch_set,
            gamewatch::gamewatch_check,
            autoupdate::autoupdate_get,
            autoupdate::autoupdate_set,
            autoupdate::autoupdate_run_now,
            media::media_guess,
            media::media_upload,
            media::media_cancel,
            public::public_status,
            public::public_set,
            upnp::router_status,
            upnp::router_set,
            appupdate::app_update,
            appupdate::app_restart,
            docker::list_services,
            docker::service_action,
            docker::get_logs,
            stats::get_stats,
            maintenance::update_service,
            maintenance::backup_service,
            maintenance::list_backups,
            maintenance::restore_backup,
            mods::mc_info,
            mods::save_file,
            mods::mc_old_mods,
            mods::mc_old_mods_remove,
            mods::mc_list_mods,
            mods::mc_set_enabled,
            mods::mc_remove_mod,
            mods::mc_install_url,
            mods::mc_upload_mod,
            tmod::tm_list_mods,
            tmod::tm_set_enabled,
            tmod::tm_install,
            tmod::tm_remove,
            tmod::tm_update_all,
            tmod::tm_workshop_info,
            tmod::tm_search,
            nightly::nightly_status,
            nightly::nightly_set,
            nightly::nightly_run_now,
            rustmods::rust_list_plugins,
            rustmods::rust_set_enabled,
            rustmods::rust_remove_plugin,
            rustmods::rust_install_plugin,
            rustmods::rust_search_plugins,
            players::players_snapshot,
            players::players_action,
            players::players_tool,
            map::game_map,
            history::players_history,
            history::players_tracking_enable,
            history::join_notify_get,
            history::join_notify_set,
            ipban::ipban_list,
            ipban::ipban_add,
            ipban::ipban_remove,
            statuspage::status_get,
            statuspage::status_save,
            jellyfin::jf_status,
            jellyfin::jf_dashboard,
            jellyfin::jf_set_key,
            jellyfin::jf_apply,
            versions::versions_info,
            versions::versions_switch,
            alerts::alerts_status,
            alerts::alerts_set,
            alerts::alerts_test,
            game::game_settings,
            game::game_settings_save,
            game::game_world_load,
            game::game_world_new,
            game::game_world_delete,
            catalog::catalog_list,
            catalog::catalog_add,
            catalog::catalog_add_custom,
            catalog::catalog_remove,
            adopt::adopt_scan,
            adopt::adopt_run,
            adopt::adopt_add,
            offsite::offsite_status,
            offsite::offsite_set,
            offsite::offsite_copy,
            settings::settings_get,
            settings::settings_set,
            settings::brand_set,
            settings::ui_set,
            settings::welcome_reset,
            settings::settings_probe,
            setup::setup_key,
            setup::setup_check,
            setup::setup_save,
            setup::setup_mark_done,
            schedules::schedules_list,
            schedules::schedules_save,
            disk::disk_report,
            disk::disk_clean,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Homelab Manager");
}
