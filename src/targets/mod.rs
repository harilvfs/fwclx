pub mod browser;
pub mod builds;
pub mod caches;
pub mod cargo_cache;
pub mod containers;
pub mod devcaches;
pub mod flatpak;
pub mod journal;
pub mod leftovers;
pub mod logs;
pub mod pkgcache;
pub mod root_caches;
pub mod rustup_tmp;
pub mod toolchains;
pub mod trash;

use crate::target::Target;

pub fn all() -> Vec<Box<dyn Target>> {
    vec![
        Box::new(pkgcache::PkgCache),
        Box::new(journal::Journal),
        Box::new(logs::Logs),
        Box::new(caches::Caches),
        Box::new(devcaches::DevCaches),
        Box::new(cargo_cache::CargoCache),
        Box::new(rustup_tmp::RustupTmp),
        Box::new(builds::Builds),
        Box::new(toolchains::Toolchains),
        Box::new(flatpak::Flatpak),
        Box::new(trash::Trash),
        Box::new(root_caches::RootCaches),
        Box::new(browser::Browser),
        Box::new(containers::Containers),
        Box::new(leftovers::Leftovers),
    ]
}

pub fn get(id: &str) -> Option<Box<dyn Target>> {
    all().into_iter().find(|target| target.id() == id)
}
