//! External programs Skar uses on Linux, and package names for installing them.

#[cfg(target_os = "linux")]
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tool {
    pub name: &'static str,
    pub purpose: &'static str,
    pub installed: bool,
    pub needed: bool,
}

#[cfg(target_os = "linux")]
struct Requirement {
    name: &'static str,
    purpose: &'static str,
    programs: &'static [&'static str],
    needed: bool,
}

#[cfg(target_os = "linux")]
const REQUIREMENTS: &[Requirement] = &[
    Requirement {
        name: "pactl or wpctl",
        purpose: "Volume, microphone and audio outputs",
        programs: &["pactl", "wpctl"],
        needed: true,
    },
    Requirement {
        name: "nmcli",
        purpose: "Wi-Fi status and toggle",
        programs: &["nmcli"],
        needed: true,
    },
    Requirement {
        name: "ffmpeg",
        purpose: "Screen recording",
        programs: &["ffmpeg"],
        needed: true,
    },
    Requirement {
        name: "parec",
        purpose: "Audio visualizer",
        programs: &["parec"],
        needed: false,
    },
    Requirement {
        name: "ping",
        purpose: "Ping widget",
        programs: &["ping"],
        needed: false,
    },
    Requirement {
        name: "tesseract",
        purpose: "On-screen text search",
        programs: &["tesseract"],
        needed: true,
    },
    Requirement {
        name: "systemd-inhibit",
        purpose: "Keep awake toggle",
        programs: &["systemd-inhibit"],
        needed: false,
    },
    Requirement {
        name: "xdg-open",
        purpose: "Open links, files and folders",
        programs: &["xdg-open"],
        needed: true,
    },
    Requirement {
        name: "xdotool",
        purpose: "Paste and keyboard shortcuts",
        programs: &["xdotool"],
        needed: false,
    },
    Requirement {
        name: "wmctrl",
        purpose: "Always-on-top and show desktop",
        programs: &["wmctrl"],
        needed: false,
    },
    Requirement {
        name: "loginctl or xdg-screensaver",
        purpose: "Lock screen action",
        programs: &["loginctl", "xdg-screensaver"],
        needed: false,
    },
    Requirement {
        name: "xset",
        purpose: "Turn the screen off",
        programs: &["xset"],
        needed: false,
    },
    Requirement {
        name: "xfconf-query or gsettings",
        purpose: "Dark mode toggle and hidden system pop-ups",
        programs: &["xfconf-query", "gsettings"],
        needed: false,
    },
    Requirement {
        name: "pw-play or paplay or aplay",
        purpose: "Interface sounds",
        programs: &["pw-play", "paplay", "aplay"],
        needed: false,
    },
    Requirement {
        name: "xclip or wl-paste",
        purpose: "Copied file detection",
        programs: &["xclip", "wl-paste"],
        needed: false,
    },
    Requirement {
        name: "playerctl or gdbus or dbus-send or dbus-monitor",
        purpose: "Media and notification fallback",
        programs: &["playerctl", "gdbus", "dbus-send", "dbus-monitor"],
        needed: false,
    },
    Requirement {
        name: "lspci",
        purpose: "GPU name in stats",
        programs: &["lspci"],
        needed: false,
    },
    Requirement {
        name: "gtk-launch",
        purpose: "Open apps from notifications",
        programs: &["gtk-launch"],
        needed: false,
    },
    Requirement {
        name: "nerd-dictation",
        purpose: "Voice typing",
        programs: &["nerd-dictation"],
        needed: false,
    },
    Requirement {
        name: "rofi or ulauncher-toggle or xfce4-popup-whiskermenu",
        purpose: "App menu button",
        programs: &["rofi", "ulauncher-toggle", "xfce4-popup-whiskermenu"],
        needed: false,
    },
    Requirement {
        name: "gnome-characters or kcharselect or gucharmap or emote or ibus or rofimoji or smile",
        purpose: "Emoji picker",
        programs: &[
            "gnome-characters",
            "kcharselect",
            "gucharmap",
            "emote",
            "ibus",
            "rofimoji",
            "smile",
        ],
        needed: false,
    },
    Requirement {
        name: "gnome-system-monitor or plasma-systemmonitor or xfce4-taskmanager or mate-system-monitor or lxtask or ksysguard",
        purpose: "System monitor shortcut",
        programs: &[
            "gnome-system-monitor",
            "plasma-systemmonitor",
            "xfce4-taskmanager",
            "mate-system-monitor",
            "lxtask",
            "ksysguard",
        ],
        needed: false,
    },
    Requirement {
        name: "gnome-control-center or systemsettings or systemsettings5 or cinnamon-settings or xfce4-settings-manager or mate-control-center",
        purpose: "System settings shortcut",
        programs: &[
            "gnome-control-center",
            "systemsettings",
            "systemsettings5",
            "cinnamon-settings",
            "xfce4-settings-manager",
            "mate-control-center",
        ],
        needed: false,
    },
    Requirement {
        name: "python3",
        purpose: "Run Python script commands",
        programs: &["python3"],
        needed: false,
    },
];

#[cfg(target_os = "linux")]
pub fn check() -> Vec<Tool> {
    let mut tools: Vec<Tool> = REQUIREMENTS
        .iter()
        .map(|requirement| Tool {
            name: requirement.name,
            purpose: requirement.purpose,
            installed: requirement.programs.iter().any(|program| on_path(program)),
            needed: requirement.needed,
        })
        .collect();
    if Path::new("/proc/driver/nvidia").exists() {
        tools.push(Tool {
            name: "nvidia-smi",
            purpose: "NVIDIA GPU stats",
            installed: on_path("nvidia-smi"),
            needed: false,
        });
    }
    tools
}

#[cfg(not(target_os = "linux"))]
pub fn check() -> Vec<Tool> {
    Vec::new()
}

#[cfg(target_os = "linux")]
fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| find_in_path_var(program, &paths))
}

#[cfg(target_os = "linux")]
fn find_in_path_var(program: &str, paths: &std::ffi::OsStr) -> bool {
    use std::os::unix::fs::PermissionsExt;

    std::env::split_paths(paths).any(|dir| {
        let candidate = dir.join(program);
        std::fs::metadata(candidate).is_ok_and(|metadata| {
            metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
        })
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Distro {
    Apt,
    Dnf,
    Pacman,
    Zypper,
}

fn parse_os_release(text: &str) -> (Option<String>, Vec<String>) {
    let mut id = None;
    let mut id_like = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .trim()
            .to_ascii_lowercase();
        match key.trim() {
            "ID" => id = Some(value),
            "ID_LIKE" => id_like = value.split_whitespace().map(str::to_owned).collect(),
            _ => {}
        }
    }
    (id, id_like)
}

fn distro_from_ids(id: Option<&str>, id_like: &[String]) -> Option<Distro> {
    let id = id.into_iter();
    let likes = id_like.iter().map(String::as_str);
    for value in id.chain(likes) {
        let value = value.to_ascii_lowercase();
        if value == "debian" || value == "ubuntu" {
            return Some(Distro::Apt);
        }
        if value == "fedora" || value == "rhel" || value == "centos" {
            return Some(Distro::Dnf);
        }
        if value == "arch" {
            return Some(Distro::Pacman);
        }
        if value == "suse"
            || value == "opensuse"
            || value.starts_with("opensuse")
            || value == "sles"
            || value == "sled"
        {
            return Some(Distro::Zypper);
        }
    }
    None
}

fn distro_from_os_release(text: &str) -> Option<Distro> {
    let (id, id_like) = parse_os_release(text);
    distro_from_ids(id.as_deref(), &id_like)
}

fn package_for(program: &str, distro: Distro) -> &'static [&'static str] {
    use Distro::*;

    match (program, distro) {
        ("wpctl", _) => &["wireplumber"],
        ("pactl" | "parec" | "paplay", Apt | Dnf | Zypper) => &["pulseaudio-utils"],
        ("pactl" | "parec" | "paplay", Pacman) => &["libpulse"],
        ("nmcli", Apt) => &["network-manager"],
        ("nmcli", Dnf | Zypper) => &["NetworkManager"],
        ("nmcli", Pacman) => &["networkmanager"],
        ("ffmpeg", _) => &["ffmpeg"],
        ("ping", Apt) => &["iputils-ping"],
        ("ping", Dnf | Pacman | Zypper) => &["iputils"],
        ("tesseract", Apt) => &["tesseract-ocr"],
        ("tesseract", Dnf) => &["tesseract"],
        ("tesseract", Pacman) => &["tesseract", "tesseract-data-eng"],
        ("tesseract", Zypper) => &["tesseract-ocr"],
        ("systemd-inhibit" | "loginctl", _) => &["systemd"],
        ("xdg-open" | "xdg-screensaver", _) => &["xdg-utils"],
        ("xdotool", _) => &["xdotool"],
        ("wmctrl", _) => &["wmctrl"],
        ("xset", Apt) => &["x11-xserver-utils"],
        ("xset", Dnf) => &["xorg-x11-server-utils"],
        ("xset", Pacman) => &["xorg-xset"],
        ("xset", Zypper) => &["xorg-x11"],
        ("xfconf-query", _) => &["xfconf"],
        ("gsettings" | "gdbus", Apt) => &["libglib2.0-bin"],
        ("gsettings" | "gdbus", Dnf | Pacman | Zypper) => &["glib2"],
        ("pw-play", Apt) => &["pipewire-bin"],
        ("pw-play", Dnf) => &["pipewire-utils"],
        ("pw-play", Pacman) => &["pipewire"],
        ("pw-play", Zypper) => &["pipewire-tools"],
        ("aplay", _) => &["alsa-utils"],
        ("xclip", _) => &["xclip"],
        ("wl-paste", _) => &["wl-clipboard"],
        ("playerctl", _) => &["playerctl"],
        ("dbus-send" | "dbus-monitor", Apt | Dnf | Pacman) => &["dbus"],
        ("dbus-send" | "dbus-monitor", Zypper) => &["dbus-1"],
        ("nvidia-smi", Dnf) => &["xorg-x11-drv-nvidia-cuda"],
        ("nvidia-smi", Pacman) => &["nvidia-utils"],
        ("lspci", _) => &["pciutils"],
        ("gtk-launch", Apt) => &["libgtk-3-bin"],
        ("gtk-launch", Dnf | Pacman) => &["gtk3"],
        ("gtk-launch", Zypper) => &["gtk3-tools"],
        ("rofi", _) => &["rofi"],
        ("ulauncher-toggle", _) => &["ulauncher"],
        ("xfce4-popup-whiskermenu", _) => &["xfce4-whiskermenu-plugin"],
        ("emote", _) => &["emote"],
        ("gnome-characters", _) => &["gnome-characters"],
        ("ibus", _) => &["ibus"],
        ("rofimoji", _) => &["rofimoji"],
        ("smile", _) => &["smile"],
        ("kcharselect", _) => &["kcharselect"],
        ("gucharmap", _) => &["gucharmap"],
        ("flatpak", _) => &["flatpak"],
        ("gnome-system-monitor", _) => &["gnome-system-monitor"],
        ("plasma-systemmonitor", Apt | Dnf | Pacman) => &["plasma-systemmonitor"],
        ("plasma-systemmonitor", Zypper) => &["plasma6-systemmonitor"],
        ("xfce4-taskmanager", _) => &["xfce4-taskmanager"],
        ("mate-system-monitor", _) => &["mate-system-monitor"],
        ("lxtask", _) => &["lxtask"],
        ("ksysguard", Apt | Dnf | Pacman) => &["ksysguard"],
        ("ksysguard", Zypper) => &["ksysguard5"],
        ("gnome-control-center", _) => &["gnome-control-center"],
        ("systemsettings", _) => &["systemsettings"],
        ("systemsettings5", Apt | Dnf | Pacman) => &["systemsettings"],
        ("systemsettings5", Zypper) => &["systemsettings5"],
        ("cinnamon-settings", _) => &["cinnamon"],
        ("xfce4-settings-manager", _) => &["xfce4-settings"],
        ("mate-control-center", _) => &["mate-control-center"],
        ("python3", Apt | Dnf | Zypper) => &["python3"],
        ("python3", Pacman) => &["python"],
        _ => &[],
    }
}

fn packages_for_tool(tool: &Tool, distro: Distro) -> Vec<String> {
    let mut packages = Vec::new();
    let alternatives = tool.name.split(" or ").map(str::trim);
    for program in alternatives {
        let mapped = package_for(program, distro);
        if !mapped.is_empty() {
            packages.extend(mapped.iter().map(|package| (*package).to_owned()));
            // One package from a fallback group is enough to make the feature work.
            if tool.name.contains(" or ") {
                break;
            }
        }
    }
    packages
}

fn install_command_for(os_release: &str, missing: &[Tool]) -> Option<String> {
    if missing.is_empty() {
        return None;
    }
    let distro = distro_from_os_release(os_release)?;
    let mut packages: Vec<String> = missing
        .iter()
        .flat_map(|tool| packages_for_tool(tool, distro))
        .collect();
    packages.sort();
    packages.dedup();
    if packages.is_empty() {
        return None;
    }
    let packages = packages.join(" ");
    Some(match distro {
        Distro::Apt => format!("sudo apt install {packages}"),
        Distro::Dnf => format!("sudo dnf install {packages}"),
        Distro::Pacman => format!("sudo pacman -S --needed {packages}"),
        Distro::Zypper => format!("sudo zypper install {packages}"),
    })
}

pub fn install_command(missing: &[Tool]) -> Option<String> {
    if missing.is_empty() {
        return None;
    }
    static OS_RELEASE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let os_release = OS_RELEASE.get_or_init(|| {
        std::fs::read_to_string("/etc/os-release")
            .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
            .unwrap_or_default()
    });
    install_command_for(os_release, missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &'static str) -> Tool {
        Tool {
            name,
            purpose: "",
            installed: false,
            needed: false,
        }
    }

    #[test]
    fn parses_os_release_fields() {
        let text = "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=\"debian\"\nVERSION_ID='24.04'\n";
        let (id, like) = parse_os_release(text);
        assert_eq!(id.as_deref(), Some("ubuntu"));
        assert_eq!(like, vec!["debian"]);
    }

    #[test]
    fn detects_supported_distro_families() {
        assert_eq!(distro_from_os_release("ID=ubuntu\nID_LIKE=debian\n"), Some(Distro::Apt));
        assert_eq!(distro_from_os_release("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"), Some(Distro::Apt));
        assert_eq!(distro_from_os_release("ID=fedora\n"), Some(Distro::Dnf));
        assert_eq!(distro_from_os_release("ID=rocky\nID_LIKE=\"rhel centos fedora\"\n"), Some(Distro::Dnf));
        assert_eq!(distro_from_os_release("ID=manjaro\nID_LIKE=arch\n"), Some(Distro::Pacman));
        assert_eq!(distro_from_os_release("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n"), Some(Distro::Zypper));
        assert_eq!(distro_from_os_release("ID=gentoo\n"), None);
    }

    #[test]
    fn maps_package_names_per_distro() {
        assert_eq!(package_for("parec", Distro::Apt), &["pulseaudio-utils"]);
        assert_eq!(package_for("pactl", Distro::Dnf), &["pulseaudio-utils"]);
        assert_eq!(package_for("pactl", Distro::Pacman), &["libpulse"]);
        assert_eq!(package_for("nmcli", Distro::Apt), &["network-manager"]);
        assert_eq!(package_for("nmcli", Distro::Dnf), &["NetworkManager"]);
        assert_eq!(package_for("nmcli", Distro::Pacman), &["networkmanager"]);
    }

    #[test]
    fn builds_sorted_deduplicated_install_commands() {
        let missing = [tool("nmcli"), tool("parec"), tool("pactl"), tool("pactl or wpctl")];
        assert_eq!(
            install_command_for("ID=ubuntu\nID_LIKE=debian\n", &missing).as_deref(),
            Some("sudo apt install network-manager pulseaudio-utils")
        );
        assert_eq!(
            install_command_for("ID=fedora\n", &missing).as_deref(),
            Some("sudo dnf install NetworkManager pulseaudio-utils")
        );
        assert_eq!(
            install_command_for("ID=arch\n", &missing).as_deref(),
            Some("sudo pacman -S --needed libpulse networkmanager")
        );
        assert_eq!(
            install_command_for("ID=opensuse-leap\nID_LIKE=suse\n", &missing).as_deref(),
            Some("sudo zypper install NetworkManager pulseaudio-utils")
        );
    }

    #[test]
    fn install_command_needs_missing_tools_and_known_distro() {
        assert_eq!(install_command_for("ID=ubuntu\n", &[]), None);
        assert_eq!(install_command_for("ID=gentoo\n", &[tool("ffmpeg")]), None);
        assert_eq!(install_command_for("ID=ubuntu\n", &[tool("unknown-tool")]), None);
        assert_eq!(
            install_command_for("ID=ubuntu\n", &[tool("ffmpeg")]).as_deref(),
            Some("sudo apt install ffmpeg")
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn finds_executable_regular_files_in_path() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "skar-deps-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tool_path = dir.join("my-tool");
        std::fs::write(&tool_path, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&tool_path, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(find_in_path_var("my-tool", dir.as_os_str()));
        std::fs::set_permissions(&tool_path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!find_in_path_var("my-tool", dir.as_os_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reports_linux_tools() {
        let tools = check();
        assert!(tools.iter().any(|tool| tool.name == "pactl or wpctl"));
        assert!(tools.iter().any(|tool| tool.name == "ffmpeg"));
    }
}
