pub mod app_caches;
pub mod browser;
pub mod builds;
pub mod caches;
pub mod cargo_cache;
pub mod container_cache;
pub mod containers;
pub mod custom;
pub mod desktop_index;
pub mod devcaches;
pub mod flatpak;
pub mod flatpak_apps;
pub mod game_caches;
pub mod home_logs;
pub mod journal;
pub mod leftovers;
pub mod logs;
pub mod orphans;
pub mod ostree;
pub mod pkgcache;
pub mod project_caches;
pub mod root_caches;
pub mod rustup_tmp;
pub mod snap;
pub mod system_caches;
pub mod tmp;
pub mod tool_caches;
pub mod toolchains;
pub mod trash;
pub mod user_journal;
pub mod user_logs;

use crate::target::Target;

pub fn all() -> Vec<Box<dyn Target>> {
    vec![
        Box::new(pkgcache::PkgCache),
        Box::new(journal::Journal),
        Box::new(user_journal::UserJournal),
        Box::new(logs::Logs),
        Box::new(user_logs::UserLogs),
        Box::new(home_logs::HomeLogs),
        Box::new(caches::Caches),
        Box::new(devcaches::DevCaches),
        Box::new(tool_caches::ToolCaches),
        Box::new(cargo_cache::CargoCache),
        Box::new(rustup_tmp::RustupTmp),
        Box::new(builds::Builds),
        Box::new(project_caches::ProjectCaches),
        Box::new(toolchains::Toolchains),
        Box::new(system_caches::SystemCaches),
        Box::new(flatpak::Flatpak),
        Box::new(flatpak_apps::FlatpakApps),
        Box::new(snap::Snap),
        Box::new(trash::Trash),
        Box::new(tmp::Tmp),
        Box::new(root_caches::RootCaches),
        Box::new(browser::Browser),
        Box::new(app_caches::AppCaches),
        Box::new(game_caches::GameCaches),
        Box::new(desktop_index::DesktopIndex),
        Box::new(container_cache::ContainerCache),
        Box::new(orphans::Orphans),
        Box::new(containers::Containers),
        Box::new(leftovers::Leftovers),
        Box::new(ostree::Ostree),
        Box::new(custom::Custom),
    ]
}

pub fn get(id: &str) -> Option<Box<dyn Target>> {
    all().into_iter().find(|target| target.id() == id)
}
