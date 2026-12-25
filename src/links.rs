//! Connects magnet links and .torrent files to `open`, per user and without admin rights: that of the desktop app if it
//! is installed, else that of the running program. Both share one entry.
//! What another program registered stays as it is, and so does a choice made in Settings
//! (`UserChoice`), which wins over everything here.

use std::io;
use std::path::PathBuf;

use serde::Serialize;

use crate::desktop_app;
use crate::registry::{delete_default_value, delete_key, delete_value, powershell, set_value};

/// The name of the entry, whichever program it starts.
const APPLICATION: &str = "mmagnet";
/// What Settings calls the desktop app.
const DESKTOP_APP: &str = "Magnet";
const DESCRIPTION: &str = "Torrent client that checks every download before you get it";
const MAGNET_ID: &str = "mmagnet.magnet";
const TORRENT_ID: &str = "mmagnet.torrent";
/// Relative to the user's hive, which is how `RegisteredApplications` names it.
const CAPABILITIES: &str = r"Software\mmagnet\Capabilities";

/// Answers one word per line, in the order of `State`'s fields, so no registry text has to survive
/// the console code page. reg.exe cannot do this: for a default value that is not set it succeeds
/// and prints a translated placeholder.
const READ: &str = r#"
$ErrorActionPreference = 'Stop'
$user = $env:MMAGNET_USER
$machine = $env:MMAGNET_MACHINE
$command = $env:MMAGNET_COMMAND
function value($key, $name = '') { [Microsoft.Win32.Registry]::GetValue($key, $name, '') }
function word($found, $ours) { if (!$found) { 'none' } elseif ($found -eq $ours) { 'ours' } else { 'other' } }
$own = value "$user\Classes\mmagnet.magnet\shell\open\command"
word $own $command
word (value "$user\Classes\mmagnet.torrent\shell\open\command") $command
word (value "$user\RegisteredApplications" 'mmagnet') 'Software\mmagnet\Capabilities'
if ($null -eq (value "$user\Classes\magnet")) { 'none' } else {
    $plain = value "$user\Classes\magnet\shell\open\command"
    if ($plain -and ($plain -eq $command -or $plain -eq $own)) { 'ours' } else { 'other' }
}
if ($null -eq (value "$machine\Classes\magnet")) { 'none' } else { 'other' }
word (value "$user\Classes\.torrent") 'mmagnet.torrent'
word (value "$machine\Classes\.torrent") 'mmagnet.torrent'
"#;

/// Deletes each key of the user's hive that holds nothing.
const PRUNE: &str = r#"
$ErrorActionPreference = 'Stop'
$hive = [Microsoft.Win32.Registry]::CurrentUser
foreach ($path in $env:MMAGNET_KEYS -split "`n") {
    $sub = $path.Substring($path.IndexOf('\') + 1)
    $key = $hive.OpenSubKey($sub)
    if ($null -eq $key) { continue }
    $empty = $key.ValueCount -eq 0 -and $key.SubKeyCount -eq 0
    $key.Close()
    if ($empty) { $hive.DeleteSubKey($sub) }
}
"#;

/// Makes Explorer read the associations again (`SHCNE_ASSOCCHANGED`).
const ANNOUNCE: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -Namespace Mmagnet -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int id, uint flags, System.IntPtr first, System.IntPtr second);'
[Mmagnet.Shell]::SHChangeNotify(0x08000000, 0, [System.IntPtr]::Zero, [System.IntPtr]::Zero)
"#;

/// Who a registration belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Registration {
    Ours,
    Other,
    None,
}

#[derive(Debug, Serialize)]
pub struct Status {
    /// mmagnet's own entry is complete, so Settings lists it.
    pub enabled: bool,
    /// The plain registration of magnet links, not what Settings may have chosen instead.
    pub magnet: Registration,
    /// The same for .torrent files.
    pub torrent: Registration,
    /// The entry starts another program file than `enable` would register.
    pub other_program: bool,
    /// What the user may have to do.
    pub notes: Vec<String>,
}

/// Registers the installed app, else the running program, also over an entry for another one. If that fails half-way, what
/// was written is removed again.
pub fn enable() -> io::Result<Status> {
    let mut status = enable_in(&Roots::real(), &Program::find()?)?;
    announce(&mut status);
    Ok(status)
}

/// Removes what is mmagnet's, whichever program it starts. Succeeds if there is nothing.
pub fn disable() -> io::Result<Status> {
    let mut status = disable_in(&Roots::real(), &Program::find()?)?;
    announce(&mut status);
    Ok(status)
}

pub fn status() -> io::Result<Status> {
    status_in(&Roots::real(), &Program::find()?)
}

fn announce(status: &mut Status) {
    // The registry is already changed, so this is something to tell and not a failure.
    if let Err(e) = powershell(ANNOUNCE, &[]) {
        status.notes.push(format!(
            "Windows was not told about the change; signing out applies it: {e}"
        ));
    }
}

/// What a click starts.
struct Program {
    file: PathBuf,
    /// What Settings calls it.
    name: &'static str,
}

impl Program {
    fn find() -> io::Result<Self> {
        Ok(Self::choose(
            desktop_app::installed(),
            std::env::current_exe()?,
        ))
    }

    fn choose(app: Option<PathBuf>, running: PathBuf) -> Self {
        match app {
            Some(file) => Self {
                file,
                name: DESKTOP_APP,
            },
            None => Self {
                file: running,
                name: APPLICATION,
            },
        }
    }
}

/// The keys that stand for `HKCU\Software` and `HKLM\Software`.
struct Roots {
    user: String,
    machine: String,
}

impl Roots {
    fn real() -> Self {
        Self {
            user: r"HKEY_CURRENT_USER\Software".to_owned(),
            machine: r"HKEY_LOCAL_MACHINE\Software".to_owned(),
        }
    }

    fn user(&self, sub_key: &str) -> String {
        format!(r"{}\{sub_key}", self.user)
    }
}

struct State {
    magnet_id: Registration,
    torrent_id: Registration,
    registered: Registration,
    user_magnet: Registration,
    machine_magnet: Registration,
    user_torrent: Registration,
    machine_torrent: Registration,
}

impl State {
    fn read(roots: &Roots, command: &str) -> io::Result<Self> {
        let variables = [
            ("MMAGNET_USER", roots.user.as_str()),
            ("MMAGNET_MACHINE", roots.machine.as_str()),
            ("MMAGNET_COMMAND", command),
        ];
        let answer = powershell(READ, &variables)?;
        let words: Option<Vec<_>> = answer
            .lines()
            .map(|word| match word.trim() {
                "ours" => Some(Registration::Ours),
                "other" => Some(Registration::Other),
                "none" => Some(Registration::None),
                _ => None,
            })
            .collect();
        let Some(
            &[
                magnet_id,
                torrent_id,
                registered,
                user_magnet,
                machine_magnet,
                user_torrent,
                machine_torrent,
            ],
        ) = words.as_deref()
        else {
            return Err(io::Error::other(format!(
                "cannot read the registry, PowerShell answered {answer:?}"
            )));
        };
        Ok(Self {
            magnet_id,
            torrent_id,
            registered,
            user_magnet,
            machine_magnet,
            user_torrent,
            machine_torrent,
        })
    }

    fn status(&self, program: &Program) -> Status {
        let name = program.name;
        // The user's registration overrides the machine's.
        let effective = |user, machine| match user {
            Registration::None => machine,
            _ => user,
        };
        let ids = [self.magnet_id, self.torrent_id];
        let status = Status {
            enabled: !ids.contains(&Registration::None) && self.registered != Registration::None,
            magnet: effective(self.user_magnet, self.machine_magnet),
            torrent: effective(self.user_torrent, self.machine_torrent),
            other_program: ids.contains(&Registration::Other),
            notes: Vec::new(),
        };
        let mut notes = Vec::new();
        if status.enabled && status.other_program {
            // No path: the app shows the notes on its page.
            notes.push(if name == DESKTOP_APP {
                "the entry does not start the installed Magnet; `mmagnet links enable` points it there"
                    .to_owned()
            } else {
                "the entry starts another program file than this one; `mmagnet links enable` \
                 points it here"
                    .to_owned()
            });
        }
        if status.enabled && [status.magnet, status.torrent].contains(&Registration::Other) {
            notes.push(format!(
                "another program is registered and stays so; choose {name} under Settings, Apps, \
                 Default apps (ms-settings:defaultapps)"
            ));
        }
        Status { notes, ..status }
    }
}

/// What Windows runs for a click. `%1`, in quotes, is the only thing it may replace.
fn open_command(program: &Program) -> io::Result<String> {
    let Some(program) = program.file.to_str() else {
        return Err(io::Error::other("the program's path is not valid Unicode"));
    };
    if program.contains(['%', '"']) {
        return Err(io::Error::other(
            "the program's path has a % or a quote, which Windows would not take as written",
        ));
    }
    Ok(format!(r#""{program}" open -- "%1""#))
}

fn status_in(roots: &Roots, program: &Program) -> io::Result<Status> {
    // A program that cannot be registered owns no entry, and no command equals the empty one.
    let command = open_command(program).unwrap_or_default();
    Ok(State::read(roots, &command)?.status(program))
}

fn enable_in(roots: &Roots, program: &Program) -> io::Result<Status> {
    let command = open_command(program)?;
    let state = State::read(roots, &command)?;
    // Taken only where it is ours already, or nobody has it.
    let free = |user, machine| {
        user == Registration::Ours || (user == Registration::None && machine == Registration::None)
    };
    let magnet = free(state.user_magnet, state.machine_magnet);
    let torrent = free(state.user_torrent, state.machine_torrent);
    if let Err(error) = write_entry(roots, &command, program.name, magnet, torrent) {
        // The .torrent default is written last, so only an older one can be there.
        return match remove(roots, magnet, state.user_torrent == Registration::Ours) {
            Ok(()) => Err(error),
            Err(undo) => Err(io::Error::other(format!(
                "{error}; and what was written could not be removed: {undo}"
            ))),
        };
    }
    status_in(roots, program)
}

fn disable_in(roots: &Roots, program: &Program) -> io::Result<Status> {
    let command = open_command(program).unwrap_or_default();
    let state = State::read(roots, &command)?;
    remove(
        roots,
        state.user_magnet == Registration::Ours,
        state.user_torrent == Registration::Ours,
    )?;
    status_in(roots, program)
}

fn write_entry(
    roots: &Roots,
    command: &str,
    name: &str,
    magnet: bool,
    torrent: bool,
) -> io::Result<()> {
    let class = |id: &str| roots.user(&format!(r"Classes\{id}"));
    // The command goes first: by it a key is recognised as ours, should the rest never be written.
    let handler = |id: &str, name: &str, protocol: bool| {
        let key = class(id);
        set_value(&format!(r"{key}\shell\open\command"), None, command)?;
        set_value(&key, None, name)?;
        if protocol {
            set_value(&key, Some("URL Protocol"), "")?;
        }
        Ok::<_, io::Error>(())
    };
    if magnet {
        handler("magnet", "URL:Magnet link", true)?;
    }
    handler(MAGNET_ID, "URL:Magnet link", true)?;
    handler(TORRENT_ID, "Torrent file", false)?;

    let capabilities = roots.user(r"mmagnet\Capabilities");
    set_value(&capabilities, Some("ApplicationName"), name)?;
    set_value(&capabilities, Some("ApplicationDescription"), DESCRIPTION)?;
    let urls = format!(r"{capabilities}\UrlAssociations");
    set_value(&urls, Some("magnet"), MAGNET_ID)?;
    let files = format!(r"{capabilities}\FileAssociations");
    set_value(&files, Some(".torrent"), TORRENT_ID)?;
    let applications = roots.user("RegisteredApplications");
    set_value(&applications, Some(APPLICATION), CAPABILITIES)?;

    let extension = class(".torrent");
    let open_with = format!(r"{extension}\OpenWithProgids");
    set_value(&open_with, Some(TORRENT_ID), "")?;
    if torrent {
        set_value(&extension, None, TORRENT_ID)?;
    }
    Ok(())
}

/// Shared keys lose only our value. `magnet` and `torrent` say whether their plain registration is
/// ours to remove.
fn remove(roots: &Roots, magnet: bool, torrent: bool) -> io::Result<()> {
    let class = |id: &str| roots.user(&format!(r"Classes\{id}"));
    let extension = class(".torrent");
    let open_with = format!(r"{extension}\OpenWithProgids");
    if magnet {
        delete_key(&class("magnet"))?;
    }
    if torrent {
        delete_default_value(&extension)?;
    }
    delete_value(&roots.user("RegisteredApplications"), APPLICATION)?;
    delete_value(&open_with, TORRENT_ID)?;
    delete_key(&class(MAGNET_ID))?;
    delete_key(&class(TORRENT_ID))?;
    delete_key(&roots.user(r"mmagnet\Capabilities"))?;
    // Children first.
    let keys = [open_with, extension, roots.user("mmagnet")].join("\n");
    powershell(PRUNE, &[("MMAGNET_KEYS", &keys)])?;
    Ok(())
}

#[cfg(test)]
mod tests;
