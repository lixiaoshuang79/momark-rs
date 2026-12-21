# RPM package for Fedora, RHEL 10 and openSUSE Tumbleweed: wraps the binaries already built on the
# release runner, it does not compile. `package.sh` passes `momark_version` and `momark_files`.
Name:           momark
Version:        %{momark_version}
Release:        1
Summary:        A local-first Markdown writing app
License:        AGPL-3.0-only
URL:            https://github.com/lixiaoshuang79/momark-rs
ExclusiveArch:  x86_64

# Libraries linked at build time (glibc and its symbol versions, libgcc) are found by rpmbuild. The
# window system libraries are loaded at run time and are named here by soname, which Fedora and
# openSUSE both provide under different package names.
Requires:       fontconfig
Requires:       libX11.so.6()(64bit)
Requires:       libX11-xcb.so.1()(64bit)
Requires:       libxcb.so.1()(64bit)
Requires:       libXcursor.so.1()(64bit)
Requires:       libXi.so.6()(64bit)
Requires:       libXrandr.so.2()(64bit)
Requires:       libxkbcommon.so.0()(64bit)
Requires:       libxkbcommon-x11.so.0()(64bit)
Requires:       libwayland-client.so.0()(64bit)
Recommends:     (dejavu-sans-fonts or dejavu-fonts)

# Ship the release binaries as built: no stripping and no debug package.
%global debug_package %{nil}
# There is no %changelog to take a build date from; the release notes live on github.com/lixiaoshuang79/momark-rs.
%global source_date_epoch_from_changelog 0
%global __os_install_post %{nil}
%global _build_id_links none

%description
A native Rust editor with its own rendering engine, Git integration and terminal.

%install
src=%{momark_files}
install -Dm755 "$src/momark" -t %{buildroot}%{_bindir}
install -Dm644 "$src/momark.desktop" "$src/momark-url-handler.desktop" \
  -t %{buildroot}%{_datadir}/applications
install -Dm644 "$src/momark.png" %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/momark.png
install -Dm644 "$src/momark-open-file.desktop" "$src/momark-open-folder.desktop" \
  -t %{buildroot}%{_datadir}/kio/servicemenus
install -Dm644 "$src"/momark-open-*.nemo_action -t %{buildroot}%{_datadir}/nemo/actions
install -Dm644 "$src/LICENSE" "$src/LICENSE-APACHE" "$src/NOTICE.md" -t %{buildroot}%{_datadir}/licenses/momark

%files
%{_bindir}/momark
%{_datadir}/applications/momark.desktop
%{_datadir}/applications/momark-url-handler.desktop
%{_datadir}/icons/hicolor/256x256/apps/momark.png
%{_datadir}/kio/servicemenus/momark-open-file.desktop
%{_datadir}/kio/servicemenus/momark-open-folder.desktop
%{_datadir}/nemo/actions/momark-open-*.nemo_action
%{_datadir}/licenses/momark
