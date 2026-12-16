use std::fs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Arch,
    Debian,
    Fedora,
    Suse,
    Alpine,
    Void,
    Gentoo,
    Nix,
    Guix,
    Solus,
    Slackware,
    Mageia,
    Termux,
    FreeBsd,
    OpenBsd,
    NetBsd,
    Other,
}

#[derive(Debug, Clone)]
pub struct Distro {
    pub id:     String,
    pub pretty: String,
    pub family: Family,
}

fn field(content: &str, key: &str) -> String {
    content
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim().trim_matches('"').to_string())
        })
        .unwrap_or_default()
}

fn termux() -> Option<Distro> {
    let prefix = std::env::var("PREFIX").unwrap_or_default();
    let is_termux = std::env::var_os("TERMUX_VERSION").is_some()
        || prefix.contains("com.termux")
        || std::path::Path::new("/data/data/com.termux/files/usr").exists();
    if is_termux {
        Some(Distro { id: "termux".into(), pretty: "Termux".into(), family: Family::Termux })
    } else {
        None
    }
}

impl Distro {
    pub fn detect() -> Self {
        if let Some(distro) = termux() {
            return distro;
        }

        let content = fs::read_to_string("/etc/os-release").unwrap_or_default();
        let mut id = field(&content, "ID").to_ascii_lowercase();
        let like = field(&content, "ID_LIKE").to_ascii_lowercase();
        let mut pretty = field(&content, "PRETTY_NAME");

        if id.is_empty() {
            match std::env::consts::OS {
                "android" => {
                    return Distro {
                        id:     "termux".into(),
                        pretty: "Termux".into(),
                        family: Family::Termux,
                    };
                }
                "freebsd" => {
                    id = "freebsd".into();
                    pretty = "FreeBSD".into();
                }
                "dragonfly" => {
                    id = "dragonfly".into();
                    pretty = "DragonFly BSD".into();
                }
                "openbsd" => {
                    id = "openbsd".into();
                    pretty = "OpenBSD".into();
                }
                "netbsd" => {
                    id = "netbsd".into();
                    pretty = "NetBSD".into();
                }
                _ => {}
            }
        }

        if pretty.is_empty() {
            pretty = if id.is_empty() { "Linux".into() } else { id.clone() };
        }

        let family = detect_family(&id, &like);
        Distro { id, pretty, family }
    }
}

pub fn detect_family(id: &str, like: &str) -> Family {
    let id = id.to_ascii_lowercase();
    let likes: Vec<String> =
        like.split_whitespace().map(|part| part.to_ascii_lowercase()).collect();
    let exact = |name: &str| id == name || likes.iter().any(|like| like == name);
    let one_of = |names: &[&str]| names.iter().any(|name| exact(name));
    let starts = |prefix: &str| id.starts_with(prefix);

    if exact("arch")
        || one_of(&[
            "manjaro",
            "endeavouros",
            "cachyos",
            "garuda",
            "artix",
            "steamos",
            "arcolinux",
            "blackarch",
            "rebornos",
            "parabola",
            "hyperbola",
        ])
    {
        Family::Arch
    } else if exact("debian")
        || exact("ubuntu")
        || one_of(&[
            "linuxmint",
            "mint",
            "pop",
            "kali",
            "elementary",
            "zorin",
            "mx",
            "devuan",
            "raspbian",
            "deepin",
            "parrot",
            "neon",
            "tails",
            "pureos",
            "antix",
            "sparky",
            "endless",
            "kde-neon",
        ])
    {
        Family::Debian
    } else if exact("fedora")
        || exact("rhel")
        || exact("centos")
        || one_of(&[
            "rocky",
            "almalinux",
            "ol",
            "oracle",
            "amzn",
            "nobara",
            "bazzite",
            "aurora",
            "bluefin",
            "ultramarine",
            "scientific",
            "eurolinux",
        ])
    {
        Family::Fedora
    } else if exact("suse")
        || exact("opensuse")
        || exact("sles")
        || exact("sled")
        || starts("opensuse")
        || starts("sles")
        || starts("sled")
    {
        Family::Suse
    } else if exact("alpine") || exact("postmarketos") || exact("chimera") {
        Family::Alpine
    } else if exact("void") {
        Family::Void
    } else if exact("gentoo") || exact("funtoo") || exact("calculate") {
        Family::Gentoo
    } else if exact("nixos") {
        Family::Nix
    } else if exact("guix") {
        Family::Guix
    } else if exact("solus") {
        Family::Solus
    } else if exact("slackware") || exact("slackware64") {
        Family::Slackware
    } else if one_of(&["mageia", "pclinuxos", "rosa", "openmandriva", "mandriva"]) {
        Family::Mageia
    } else if exact("termux") {
        Family::Termux
    } else if exact("freebsd")
        || exact("dragonfly")
        || exact("ghostbsd")
        || exact("midnightbsd")
        || exact("trueos")
        || exact("pcbsd")
    {
        Family::FreeBsd
    } else if exact("openbsd") {
        Family::OpenBsd
    } else if exact("netbsd") {
        Family::NetBsd
    } else {
        Family::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_linux_families() {
        let cases = [
            ("arch", "", Family::Arch),
            ("manjaro", "arch", Family::Arch),
            ("cachyos", "arch", Family::Arch),
            ("debian", "", Family::Debian),
            ("ubuntu", "debian", Family::Debian),
            ("linuxmint", "ubuntu debian", Family::Debian),
            ("pop", "ubuntu debian", Family::Debian),
            ("fedora", "", Family::Fedora),
            ("rocky", "rhel centos fedora", Family::Fedora),
            ("almalinux", "rhel centos fedora", Family::Fedora),
            ("amzn", "centos rhel fedora", Family::Fedora),
            ("opensuse-tumbleweed", "opensuse suse", Family::Suse),
            ("alpine", "", Family::Alpine),
            ("postmarketos", "alpine", Family::Alpine),
            ("void", "", Family::Void),
            ("gentoo", "", Family::Gentoo),
            ("nixos", "", Family::Nix),
            ("guix", "", Family::Guix),
            ("solus", "", Family::Solus),
            ("slackware", "", Family::Slackware),
            ("mageia", "", Family::Mageia),
            ("pclinuxos", "", Family::Mageia),
            ("termux", "", Family::Termux),
            ("freebsd", "", Family::FreeBsd),
            ("dragonfly", "", Family::FreeBsd),
            ("ghostbsd", "freebsd", Family::FreeBsd),
            ("openbsd", "", Family::OpenBsd),
            ("netbsd", "", Family::NetBsd),
            ("unknown", "", Family::Other),
        ];
        for (id, like, expected) in cases {
            assert_eq!(detect_family(id, like), expected, "{id} / {like}");
        }
    }
}
