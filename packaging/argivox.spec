%global debug_package %{nil}
%global app_id io.github.Ndaru244.Argivox

Name:           argivox
Version:        %{cargo_version}
Release:        1%{?dist}
Summary:        GTK4 system monitor for Linux
License:        MIT
URL:            https://github.com/Ndaru244/argivox
Source0:        %{name}-%{version}.tar.gz
ExclusiveArch:  x86_64
Requires:       gtk4 >= 4.12

%description
Argivox displays resource usage by application and process, system graphs,
and hardware metrics.

%prep
%setup -q

%install
install -Dm755 argivox %{buildroot}%{_bindir}/argivox
install -Dm644 %{app_id}.desktop %{buildroot}%{_datadir}/applications/%{app_id}.desktop
install -Dm644 %{app_id}.png %{buildroot}%{_datadir}/icons/hicolor/512x512/apps/%{app_id}.png

%files
%license LICENSE
%doc README.md
%{_bindir}/argivox
%{_datadir}/applications/%{app_id}.desktop
%{_datadir}/icons/hicolor/512x512/apps/%{app_id}.png

%changelog
* Sat Dec 19 2026 Ndaru244 - 0.2.0-1
- Add Ctrl+F search and Delete to end a process, show pinned processes with a separate icon, report a stopped monitoring worker, and close without waiting for the worker.

* Thu Dec 17 2026 Ndaru244 - 0.1.0-1
- Initial Fedora 45 package.
