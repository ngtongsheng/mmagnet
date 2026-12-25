use super::*;
use crate::registry::reg;

/// Stand-ins for the user's and the machine's `Software` key, so no test touches the real ones.
struct TestKey {
    key: String,
    roots: Roots,
}

impl TestKey {
    fn new(name: &str) -> Self {
        let id = std::process::id();
        // Not `mmagnet-test-<pid>` itself: the autostart test deletes that one when it ends.
        let key = format!(r"HKEY_CURRENT_USER\Software\mmagnet-test-{id}-links-{name}");
        let roots = Roots {
            user: format!(r"{key}\user"),
            machine: format!(r"{key}\machine"),
        };
        // Windows has these two before anything registers.
        for sub_key in ["Classes", "RegisteredApplications"] {
            set_value(&roots.user(sub_key), Some("kept"), "1").expect("seed");
        }
        Self { key, roots }
    }

    /// Every key and value below `sub_key`, as reg.exe prints them.
    fn dump(&self, sub_key: &str) -> String {
        let key = format!(r"{}\{sub_key}", self.key);
        let output = reg(&["query", &key, "/s"]).expect("reg");
        assert!(output.status.success(), "no {key}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn value(&self, sub_key: &str, name: &str) -> String {
        let script = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
            $found = [Microsoft.Win32.Registry]::GetValue($env:MMAGNET_KEY, $env:MMAGNET_NAME, 'unset'); \
            if ($null -eq $found) { 'unset' } else { $found }";
        let key = self.roots.user(sub_key);
        let variables = [("MMAGNET_KEY", &*key), ("MMAGNET_NAME", name)];
        let printed = powershell(script, &variables).expect("read");
        printed.trim_end_matches(['\r', '\n']).to_owned()
    }

    fn command(&self, id: &str) -> String {
        self.value(&format!(r"Classes\{id}\shell\open\command"), "")
    }
}

impl Drop for TestKey {
    fn drop(&mut self) {
        // Fails if the test never created it.
        let _ = reg(&["delete", &self.key, "/f"]);
    }
}

fn command_file(folder: &str) -> PathBuf {
    PathBuf::from(format!(r"C:\{folder}\mmagnet.exe"))
}

/// The running command, without the app.
fn program(folder: &str) -> Program {
    Program::choose(None, command_file(folder))
}

/// The installed app, with the command or the app itself running.
fn app() -> Program {
    let file = PathBuf::from(r"C:\Apps\Magnet\Magnet.exe");
    Program::choose(Some(file), command_file("Apps"))
}

fn quoted(folder: &str) -> String {
    format!(r#""C:\{folder}\mmagnet.exe" open -- "%1""#)
}

/// Another program's registration of both, below `root`.
fn register_another(root: &str) {
    let magnet = format!(r"{root}\Classes\magnet");
    set_value(&magnet, None, "URL:Other").expect("seed");
    set_value(&magnet, Some("URL Protocol"), "").expect("seed");
    let command = format!(r"{magnet}\shell\open\command");
    set_value(&command, None, r#""C:\Other App\other.exe" "%1""#).expect("seed");
    let extension = format!(r"{root}\Classes\.torrent");
    set_value(&extension, None, "Other.torrent").expect("seed");
    let open_with = format!(r"{extension}\OpenWithProgids");
    set_value(&open_with, Some("Other.torrent"), "").expect("seed");
}

#[test]
fn enable_writes_the_entry_again_for_another_path_and_disable_leaves_nothing() {
    let test = TestKey::new("cycle");
    let before = test.dump("user");
    let first = program("Old Folder");
    disable_in(&test.roots, &first).expect("nothing to disable");
    assert_eq!(test.dump("user"), before);
    let status = status_in(&test.roots, &first).expect("status");
    assert!(!status.enabled && !status.other_program);
    assert_eq!(status.magnet, Registration::None);
    assert_eq!(status.torrent, Registration::None);

    // The second folder is not ASCII, so the comparison cannot go through the console code page.
    for folder in ["Old Folder", "Tools & Apps é"] {
        let status = enable_in(&test.roots, &program(folder)).expect("enable");
        assert!(status.enabled && !status.other_program, "{status:?}");
        assert_eq!(status.magnet, Registration::Ours);
        assert_eq!(status.torrent, Registration::Ours);
        assert_eq!(status.notes, Vec::<String>::new());
        for id in ["magnet", MAGNET_ID, TORRENT_ID] {
            assert_eq!(test.command(id), quoted(folder), "{id}");
        }
    }
    assert_eq!(test.value(r"Classes\magnet", "URL Protocol"), "");
    assert_eq!(test.value(r"Classes\mmagnet.magnet", "URL Protocol"), "");
    assert_eq!(test.value(r"Classes\.torrent", ""), TORRENT_ID);
    let open_with = r"Classes\.torrent\OpenWithProgids";
    assert_eq!(test.value(open_with, TORRENT_ID), "");
    let registered = test.value("RegisteredApplications", APPLICATION);
    assert_eq!(registered, CAPABILITIES);
    let urls = r"mmagnet\Capabilities\UrlAssociations";
    assert_eq!(test.value(urls, "magnet"), MAGNET_ID);
    let files = r"mmagnet\Capabilities\FileAssociations";
    assert_eq!(test.value(files, ".torrent"), TORRENT_ID);
    assert!(!test.dump("user").contains("REG_EXPAND_SZ"));

    let status = status_in(&test.roots, &first).expect("status");
    assert!(status.enabled && status.other_program, "{status:?}");
    assert!(status.notes[0].contains("links enable"), "{status:?}");

    // From a path that did not enable it.
    let status = disable_in(&test.roots, &first).expect("disable");
    assert!(!status.enabled && status.magnet == Registration::None);
    assert_eq!(test.dump("user"), before);
}

#[test]
fn the_installed_app_takes_over_the_entry_and_either_program_removes_it() {
    let test = TestKey::new("app");
    let before = test.dump("user");
    let name = || test.value(r"mmagnet\Capabilities", "ApplicationName");
    let started = r#""C:\Apps\Magnet\Magnet.exe" open -- "%1""#;

    enable_in(&test.roots, &program("Apps")).expect("enable without the app");
    assert_eq!(name(), "mmagnet");
    let status = status_in(&test.roots, &app()).expect("status");
    assert!(status.enabled && status.other_program, "{status:?}");
    assert!(status.notes[0].contains("installed Magnet"), "{status:?}");

    for remover in [program("Apps"), app()] {
        let status = enable_in(&test.roots, &app()).expect("enable");
        assert!(status.enabled && !status.other_program, "{status:?}");
        assert_eq!(status.magnet, Registration::Ours);
        assert_eq!(status.torrent, Registration::Ours);
        assert_eq!(name(), "Magnet");
        for id in ["magnet", MAGNET_ID, TORRENT_ID] {
            assert_eq!(test.command(id), started, "{id}");
        }
        disable_in(&test.roots, &remover).expect("disable");
        assert_eq!(test.dump("user"), before);
    }

    enable_in(&test.roots, &program("Apps")).expect("enable without the app");
    disable_in(&test.roots, &app()).expect("disable");
    assert_eq!(test.dump("user"), before);
}

#[test]
fn the_app_leaves_another_programs_registration_alone() {
    let test = TestKey::new("app-other");
    register_another(&test.roots.user);
    let before = test.dump("user");

    let status = enable_in(&test.roots, &app()).expect("enable");
    assert_eq!(status.magnet, Registration::Other);
    assert_eq!(status.torrent, Registration::Other);
    assert!(status.notes[0].contains("choose Magnet"), "{status:?}");

    disable_in(&test.roots, &app()).expect("disable");
    assert_eq!(test.dump("user"), before);
}

#[test]
fn another_programs_registration_survives_enable_and_disable() {
    let test = TestKey::new("user-other");
    register_another(&test.roots.user);
    let before = test.dump("user");
    let magnet = test.dump(r"user\Classes\magnet");

    let status = enable_in(&test.roots, &program("Apps")).expect("enable");
    assert!(status.enabled, "{status:?}");
    assert_eq!(status.magnet, Registration::Other);
    assert_eq!(status.torrent, Registration::Other);
    assert!(status.notes[0].contains("ms-settings:defaultapps"));
    assert_eq!(test.dump(r"user\Classes\magnet"), magnet);
    assert_eq!(test.value(r"Classes\.torrent", ""), "Other.torrent");

    disable_in(&test.roots, &program("Apps")).expect("disable");
    assert_eq!(test.dump("user"), before);
}

#[test]
fn what_the_machine_has_registered_is_not_overridden() {
    let test = TestKey::new("machine-other");
    register_another(&test.roots.machine);
    let before = (test.dump("user"), test.dump("machine"));

    let status = enable_in(&test.roots, &program("Apps")).expect("enable");
    assert_eq!(status.magnet, Registration::Other);
    assert_eq!(status.torrent, Registration::Other);
    assert_eq!(test.command("magnet"), "unset");
    assert_eq!(test.value(r"Classes\.torrent", ""), "unset");

    disable_in(&test.roots, &program("Apps")).expect("disable");
    assert_eq!((test.dump("user"), test.dump("machine")), before);
}

#[test]
fn a_program_that_took_over_after_enable_keeps_it() {
    let test = TestKey::new("taken-over");
    enable_in(&test.roots, &program("Apps")).expect("enable");
    register_another(&test.roots.user);
    let magnet = test.dump(r"user\Classes\magnet");

    disable_in(&test.roots, &program("Apps")).expect("disable");
    assert_eq!(test.dump(r"user\Classes\magnet"), magnet);
    assert_eq!(test.value(r"Classes\.torrent", ""), "Other.torrent");
    assert_eq!(test.value("RegisteredApplications", APPLICATION), "unset");
    assert_eq!(test.command(TORRENT_ID), "unset");
}

#[test]
fn a_failure_half_way_removes_what_was_written() {
    let test = TestKey::new("half-way");
    // A key that may not be written to stops `enable` near its end.
    let locked = test.roots.user(r"Classes\.torrent\OpenWithProgids");
    set_value(&locked, Some("Other.torrent"), "").expect("seed");
    let before = test.dump("user");
    let deny = "$ErrorActionPreference = 'Stop'; \
        $sub = $env:MMAGNET_KEY.Substring($env:MMAGNET_KEY.IndexOf('\\') + 1); \
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($sub, 'ReadWriteSubTree', 'ChangePermissions'); \
        $acl = $key.GetAccessControl(); \
        $user = [Security.Principal.WindowsIdentity]::GetCurrent().User; \
        $acl.AddAccessRule((New-Object Security.AccessControl.RegistryAccessRule($user, 'SetValue', 'Deny'))); \
        $key.SetAccessControl($acl)";
    powershell(deny, &[("MMAGNET_KEY", &locked)]).expect("deny");

    let result = enable_in(&test.roots, &program("Apps"));
    // Lifted before anything can fail the test: reg.exe cannot delete a locked key.
    let allow = deny.replace("$acl.AddAccessRule(", "$null = $acl.RemoveAccessRule(");
    powershell(&allow, &[("MMAGNET_KEY", &locked)]).expect("allow");
    let error = result.expect_err("cannot write");
    assert!(error.to_string().contains("OpenWithProgids"), "{error}");
    assert!(
        !error.to_string().contains("could not be removed"),
        "{error}"
    );
    assert_eq!(test.dump("user"), before);
}

#[test]
fn a_path_that_windows_would_rewrite_is_refused_before_anything_is_written() {
    let test = TestKey::new("refused");
    let before = test.dump("user");
    for folder in ["100% Apps", r"a\%TEMP%", "a\"b"] {
        assert!(
            enable_in(&test.roots, &program(folder)).is_err(),
            "{folder}"
        );
    }
    assert_eq!(test.dump("user"), before);
    status_in(&test.roots, &program("100% Apps")).expect("status");
}

#[test]
fn windows_can_be_told_about_a_change() {
    powershell(ANNOUNCE, &[]).expect("announce");
}
