
use std::path::{Path, PathBuf};

const PWSH: &str = include_str!("integration/pwsh.ps1");
const BASH: &str = include_str!("integration/bash.sh");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    Pwsh,
    PowerShell,
    Cmd,
    GitBash,
    Wsl,
}

impl Shell {
    pub const ALL: [Shell; 5] = [Shell::Pwsh, Shell::PowerShell, Shell::Cmd, Shell::GitBash, Shell::Wsl];

    pub fn id(self) -> &'static str {
        match self {
            Shell::Pwsh => "pwsh",
            Shell::PowerShell => "powershell",
            Shell::Cmd => "cmd",
            Shell::GitBash => "gitbash",
            Shell::Wsl => "wsl",
        }
    }

    pub fn setting_key(self) -> &'static str {
        match self {
            Shell::Pwsh => "terminal-marks-pwsh",
            Shell::PowerShell => "terminal-marks-powershell",
            Shell::Cmd => "terminal-marks-cmd",
            Shell::GitBash => "terminal-marks-gitbash",
            Shell::Wsl => "terminal-marks-wsl",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Shell::Pwsh => "PowerShell 7",
            Shell::PowerShell => "Windows PowerShell",
            Shell::Cmd => "cmd",
            Shell::GitBash => "Git Bash",
            Shell::Wsl => "WSL",
        }
    }

    pub fn reads_a_file(self) -> bool {
        matches!(self, Shell::GitBash | Shell::Wsl)
    }

    pub fn of(program: &str) -> Option<Shell> {
        let file = program.rsplit(['\\', '/']).next().unwrap_or(program).to_ascii_lowercase();
        let stem = file.strip_suffix(".exe").unwrap_or(&file);
        match stem {
            "pwsh" => Some(Shell::Pwsh),
            "powershell" => Some(Shell::PowerShell),
            "cmd" => Some(Shell::Cmd),
            "wsl" => Some(Shell::Wsl),
            "bash" if program.to_ascii_lowercase().contains("\\system32\\") => Some(Shell::Wsl),
            "bash" => Some(Shell::GitBash),
            _ => None,
        }
    }
}

pub fn launch(shell: Shell, program: &str, files: Option<&Path>) -> Option<(String, Vec<String>)> {
    match shell {
        Shell::Pwsh | Shell::PowerShell => {
            let utf16: Vec<u8> = PWSH.encode_utf16().flat_map(u16::to_le_bytes).collect();
            Some((program.to_owned(), vec!["-NoExit".into(), "-EncodedCommand".into(), base64(&utf16)]))
        }
        Shell::Cmd => Some((
            program.to_owned(),
            vec![
                "/S".into(),
                "/K".into(),
                "if defined PROMPT (prompt $e]9;9;$P$e\\$e]133;A$e\\%PROMPT%$e]133;B$e\\) else (prompt $e]9;9;$P$e\\$e]133;A$e\\$P$G$e]133;B$e\\)".into(),
            ],
        )),
        Shell::GitBash => {
            let file = script_file(files?)?;
            Some((program.to_owned(), vec!["--init-file".into(), file.to_string_lossy().replace('\\', "/")]))
        }
        Shell::Wsl => {
            let file = script_file(files?)?.to_string_lossy().replace('\\', "/");
            let wsl = if program.to_ascii_lowercase().ends_with("bash.exe") { "wsl.exe".to_owned() } else { program.to_owned() };
            let sh = format!(
                "s=$(getent passwd \"$(id -un)\" | cut -d: -f7); case \"$s\" in */bash) OC_LOGIN=1 exec bash --init-file \"$(wslpath -u '{file}')\" ;; *) exec \"${{s:-sh}}\" -l ;; esac"
            );
            Some((wsl, vec!["-e".into(), "sh".into(), "-c".into(), sh]))
        }
    }
}

pub fn wslenv(current: &str) -> String {
    let has = current.split(':').any(|v| v.split('/').next() == Some("COLORTERM"));
    match (has, current.is_empty()) {
        (true, _) => current.to_owned(),
        (false, true) => "COLORTERM".to_owned(),
        (false, false) => format!("{current}:COLORTERM"),
    }
}

fn script_file(dir: &Path) -> Option<PathBuf> {
    let file = dir.join("bash.sh");
    let body = BASH.replace('\r', "");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(body.as_str()) {
        std::fs::create_dir_all(dir).ok()?;
        std::fs::write(&file, body).ok()?;
    }
    Some(file)
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= chunk.len() { char::from(ABC[(n >> (18 - 6 * i)) as usize & 63]) } else { '=' });
        }
    }
    out
}