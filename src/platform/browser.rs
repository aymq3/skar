/// Exact executable names or X11 classes. Chromium window classes alone also
/// match Electron apps, and page titles can contain arbitrary browser names.
pub(crate) fn browser_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(lower.strip_suffix(".exe").unwrap_or(&lower),
        "chrome" | "google-chrome" | "google-chrome-stable" | "google-chrome-beta"
        | "google-chrome-unstable" | "chromium" | "chromium-browser" | "ungoogled-chromium"
        | "msedge" | "microsoft-edge" | "microsoft-edge-beta" | "microsoft-edge-dev"
        | "firefox" | "firefox-esr" | "firefoxdeveloperedition" | "firefox-nightly"
        | "brave" | "brave-browser" | "brave-browser-beta" | "brave-browser-nightly"
        | "opera" | "opera_gx" | "opera-gx" | "opera-beta" | "opera-developer"
        | "vivaldi" | "vivaldi-stable" | "vivaldi-snapshot" | "arc" | "dia"
        | "zen" | "zen-browser" | "librewolf" | "waterfox" | "floorp" | "mercury"
        | "tor browser" | "torbrowser" | "mullvadbrowser" | "mullvad browser"
        | "palemoon" | "basilisk" | "seamonkey" | "icecat" | "firedragon"
        | "thorium" | "thorium-browser" | "supermium" | "iron" | "cromite"
        | "yandex-browser" | "yandexbrowser" | "whale" | "naverwhale" | "maxthon"
        | "duckduckgo" | "duckduckgo.browser" | "avastbrowser" | "avgbrowser"
        | "epic" | "dragon" | "icedragon" | "sidekick" | "wavebox" | "slimjet"
        | "qutebrowser" | "falkon" | "midori" | "epiphany" | "org.gnome.epiphany"
        | "iexplore" | "safari" | "coccoc" | "360chrome" | "360se" | "qqbrowser"
    )
}

#[test]
fn browser_names_are_exact() {
    for name in ["chrome.exe","msedge.exe","Firefox.EXE","Zen","Brave-browser","opera.exe","Arc.exe","vivaldi"] {
        assert!(browser_name(name));
    }
    for name in ["Code.exe","Discord.exe","msedgewebview2.exe","Chrome_WidgetWin_1","Firefox notes"] {
        assert!(!browser_name(name));
    }
}
