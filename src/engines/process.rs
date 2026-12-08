//! Lanzar programas externos sin ventana, con cancelación.

use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
};

pub type CancelFlag = Arc<AtomicBool>;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug)]
pub struct Output {
    pub success: bool,
    pub stderr: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    Cancelled,
    TimedOut,
    Spawn(String),
}

pub fn command(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .creation_flags(CREATE_NO_WINDOW)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

pub fn kill_tree(pid: u32) {
    let _ = command(Path::new("taskkill"))
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .output();
}

/// Los hijos mueren con la app aunque se cierre a mitad de una descarga.
fn tie_to_app(child: &Child) {
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            size_of_val(&info) as u32,
        );
        job as usize
    });
    unsafe {
        AssignProcessToJobObject(job as _, child.as_raw_handle() as _);
    }
}

/// Ejecuta y entrega la salida estándar línea a línea.
pub fn run(
    mut command: Command,
    cancel: &CancelFlag,
    timeout: Option<Duration>,
    on_line: &mut dyn FnMut(&str),
) -> Result<Output, RunError> {
    let mut child = command.spawn().map_err(|e| RunError::Spawn(e.to_string()))?;
    tie_to_app(&child);
    let stdout = child.stdout.take().expect("stdout canalizado");
    let mut stderr = child.stderr.take().expect("stderr canalizado");
    let errors = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let (sender, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut bytes = Vec::new();
        while reader.read_until(b'\n', &mut bytes).is_ok_and(|n| n > 0) {
            if sender.send(String::from_utf8_lossy(&bytes).trim_end().to_owned()).is_err() {
                break;
            }
            bytes.clear();
        }
    });

    let start = Instant::now();
    loop {
        let stopped = if cancel.load(Ordering::Relaxed) {
            Some(RunError::Cancelled)
        } else if timeout.is_some_and(|t| start.elapsed() > t) {
            Some(RunError::TimedOut)
        } else {
            None
        };
        if let Some(reason) = stopped {
            kill_tree(child.id());
            let _ = child.kill();
            let _ = child.wait();
            return Err(reason);
        }
        match lines.recv_timeout(Duration::from_millis(80)) {
            Ok(line) => on_line(&line),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let success = child.wait().is_ok_and(|s| s.success());
    Ok(Output { success, stderr: errors.join().unwrap_or_default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(args: &[&str]) -> Command {
        let mut c = command(Path::new("cmd"));
        c.args(args);
        c
    }

    #[test]
    fn entrega_lineas() {
        let mut lines = Vec::new();
        let out = run(cmd(&["/C", "echo uno& echo dos"]), &CancelFlag::default(), None, &mut |l| lines.push(l.to_owned())).unwrap();
        assert!(out.success);
        assert_eq!(lines, ["uno", "dos"]);
    }

    #[test]
    fn cancelar_y_limite_de_tiempo_matan_el_proceso() {
        let start = Instant::now();
        let slow = || cmd(&["/C", "ping -n 20 127.0.0.1"]);
        let cancel = CancelFlag::default();
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(run(slow(), &cancel, None, &mut |_| {}).unwrap_err(), RunError::Cancelled);
        let limit = Some(Duration::from_millis(200));
        assert_eq!(run(slow(), &CancelFlag::default(), limit, &mut |_| {}).unwrap_err(), RunError::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
