//! Windows: another Rift started as administrator, after Windows asked.

use windows_sys::Win32::Foundation::{ERROR_CANCELLED, GetLastError};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// `args` as one command line that a program splits back into them.
fn command_line(args: &[&str]) -> String {
    let quoted = args.iter().map(|a| {
        let mut out = String::from("\"");
        let mut slashes = 0;
        for c in a.chars() {
            // backslashes before a quote are doubled, the quote escaped
            if c == '"' {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
            }
            slashes = if c == '\\' { slashes + 1 } else { 0 };
            out.push(c);
        }
        out.extend(std::iter::repeat_n('\\', slashes));
        out.push('"');
        out
    });
    quoted.collect::<Vec<_>>().join(" ")
}

/// Start this program with `args` as administrator. Returns once the user
/// answered; refusing is not an error.
pub fn start(args: &[&str]) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("runas".as_ref()), wide(exe.as_os_str()));
    let args = wide(command_line(args).as_ref());
    // SAFETY: a plain struct of numbers and pointers, zero is "not given"
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = args.as_ptr();
    info.nShow = SW_SHOWNORMAL;
    // SAFETY: the strings are NUL-terminated and outlive the call
    if unsafe { ShellExecuteExW(&mut info) } != 0 {
        return Ok(());
    }
    // SAFETY: reads this thread's last error
    match unsafe { GetLastError() } {
        ERROR_CANCELLED => Ok(()),
        code => Err(std::io::Error::from_raw_os_error(code as i32).to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::command_line;

    #[test]
    fn a_profile_name_stays_one_argument() {
        assert_eq!(command_line(&["--a", "my shell"]), r#""--a" "my shell""#);
        assert_eq!(
            command_line(&[r#"x" --script "y"#]),
            r#""x\" --script \"y""#
        );
        assert_eq!(command_line(&[r"end\", r#"a\"b"#]), r#""end\\" "a\\\"b""#);
    }
}
