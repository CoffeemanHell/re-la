%global debug_package %{nil}
%global app_id io.github.coffeemanhell.re_la

Name:           re-la
# .copr/Makefile puts in the newest release's version, and its changelog entry at the end
Version:        0
Release:        1%{?dist}
Summary:        Navidrome music player that listens together
# the release's tag: 0.0.69~alpha is v0.0.69-alpha there
%global tag %(echo '%{version}' | tr '~' '-')

License:        AGPL-3.0-only AND OFL-1.1
URL:            https://github.com/CoffeemanHell/re-la
# the release's source with its Rust crates (cargo vendor), so the build needs no network: .copr/Makefile makes it
Source0:        re-la-%{tag}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc-c++
BuildRequires:  desktop-file-utils
BuildRequires:  libappstream-glib
BuildRequires:  qt6-qtbase-devel
BuildRequires:  qt6-qtdeclarative-devel
BuildRequires:  qt6-linguist
BuildRequires:  pkgconfig(mpv)

Requires:       qt6-qtdeclarative
Requires:       hicolor-icon-theme

Obsoletes:      nsync < %{version}-%{release}

%description
A small native music player for Navidrome that lets people listen to the same
song at the same time. Uses the system Qt, so it follows the desktop's style.

%prep
%autosetup -n %{name}-%{tag}

%build
# Cargo.toml's own release profile, not Fedora's flags
unset RUSTFLAGS CFLAGS CXXFLAGS LDFLAGS
export RELA_VERSION=%{tag}
cargo build --release --locked --offline -p rela_desktop

%install
install -Dm755 target/release/re-la %{buildroot}%{_bindir}/re-la
install -Dm644 crates/rela_desktop/extras/linux/re-la.desktop %{buildroot}%{_datadir}/applications/re-la.desktop
install -Dm644 crates/rela_desktop/extras/linux/re-la.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/re-la.svg

mkdir -p %{buildroot}%{_metainfodir}
cat > %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml << 'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>%{app_id}</id>
  <name>re-la</name>
  <summary>Navidrome music player that listens together</summary>
  <summary xml:lang="tr">Birlikte dinlenen Navidrome müzik çaları</summary>
  <metadata_license>FSFAP</metadata_license>
  <project_license>AGPL-3.0-only AND OFL-1.1</project_license>
  <developer id="io.github.coffeemanhell">
    <name>Coffeeicus</name>
  </developer>
  <description>
    <p>A small native music player for Navidrome that lets people listen to the same song at the same time.</p>
    <p xml:lang="tr">Navidrome için küçük, yerel bir müzik çalar; aynı şarkıyı aynı anda birlikte dinlemenizi sağlar.</p>
  </description>
  <launchable type="desktop-id">re-la.desktop</launchable>
  <url type="homepage">%{url}</url>
  <url type="bugtracker">%{url}/issues</url>
  <content_rating type="oars-1.1"/>
</component>
EOF

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/re-la.desktop
appstream-util validate-relax --nonet %{buildroot}%{_metainfodir}/%{app_id}.metainfo.xml

%files
%license LICENSE crates/rela_desktop/themes/nothing/fonts/OFL-*.txt
%{_bindir}/re-la
%{_datadir}/applications/re-la.desktop
%{_datadir}/icons/hicolor/scalable/apps/re-la.svg
%{_metainfodir}/%{app_id}.metainfo.xml

%changelog
