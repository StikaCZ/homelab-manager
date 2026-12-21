// Shared by both versions: the desktop app (feature "desktop") and the web
// version in Docker (feature "web", see web.rs and bin/web.rs).
mod activity;
mod adopt;
mod alerts;
mod appupdate;
mod autoupdate;
mod beeswarm;
mod border;
mod catalog;
mod chunky;
mod disk;
mod docker;
mod doctor;
mod drives;
mod economy;
mod game;
mod gamemods;
mod gamerules;
mod gamewatch;
mod health;
mod history;
mod ipban;
mod jellyfin;
mod livemap;
mod maintenance;
mod map;
mod media;
mod modconfig;
mod mods;
mod nightly;
mod offsite;
mod players;
mod playtime;
mod public;
mod rustmods;
mod schedules;
mod scripts;
mod security;
mod settings;
mod setup;
mod shopedit;
mod shoptools;
mod ssh;
mod stats;
mod svchealth;
mod statuspage;
mod system;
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
            map::open_map_window,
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
            beeswarm::bss_status,
            beeswarm::bss_action,
            beeswarm::bss_screenshot,
            beeswarm::bss_logs,
            beeswarm::bss_input,
            beeswarm::bss_install_url,
            beeswarm::bss_install_file,
            beeswarm::bss_remove,
            beeswarm::bss_set_active,
            beeswarm::bss_config_set,
            beeswarm::bss_rev_get,
            beeswarm::bss_rev_set,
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
            activity::log_sources,
            activity::log_read,
            doctor::mc_crash_check,
            doctor::mc_memory,
            doctor::mc_memory_set,
            doctor::mc_lag,
            doctor::mc_lag_profile,
            doctor::mc_restart_status,
            doctor::mc_restart_countdown,
            doctor::mc_restart_cancel,
            drives::drives_report,
            drives::drive_prepare,
            drives::mc_move_to,
            drives::mc_move_cleanup,
            svchealth::service_health,
            gamemods::game_mods_list,
            gamemods::game_mods_search,
            gamemods::game_mods_add,
            gamemods::game_mods_remove,
            gamerules::game_rules,
            gamerules::game_rule_set,
            livemap::live_map_status,
            livemap::live_map_setup,
            livemap::live_map_render,
            border::mc_border,
            border::mc_border_set,
            economy::economy_report,
            economy::economy_available,
            economy::economy_mods,
            playtime::playtime_get,
            playtime::playtime_set,
            shopedit::shop_get,
            shopedit::shop_settings_set,
            shopedit::shop_prices_set,
            shopedit::shop_category_set,
            shopedit::shop_rules_set,
            shopedit::shop_prices_preview,
            shopedit::shop_rarity,
            shopedit::shop_rarity_adjust,
            shopedit::shop_rarity_rebase,
            shopedit::extras_get,
            shoptools::shop_sales,
            shoptools::shop_item_info,
            shoptools::shop_history,
            shoptools::shop_history_restore,
            shoptools::shop_profiles,
            shoptools::shop_profile_save,
            shoptools::shop_profile_apply,
            shoptools::shop_profile_delete,
            shoptools::shop_item_add,
            shoptools::shop_category_rename,
            shoptools::shop_categories_order,
            shoptools::rare_get,
            shoptools::rare_item_set,
            shoptools::rare_black_market_set,
            system::system_updates_get,
            system::system_updates_install,
            system::system_reboot,
            system::system_reboot_cancel,
            shopedit::extras_set,
            modconfig::mod_config_list,
            modconfig::mod_config_read,
            modconfig::mod_config_write,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Homelab Manager");
}
