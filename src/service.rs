//! Session D-Bus endpoint. A single event loop serializes CLI operations and
//! refreshes, with a filesystem lock shared by direct CLI invocations.

use crate::{
    device,
    hidraw::{HidRaw, Node},
    proto, status,
};
use libc::{c_char, c_int, c_void};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    ffi::{CStr, CString},
    fs::{self, File, OpenOptions},
    io,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr,
    time::{Duration, Instant},
};

const NAME: &CStr = c"org.mchose.Mouse";
const PATH: &CStr = c"/org/mchose/Mouse";
const INTERFACE: &CStr = NAME;
const RECEIVER_WAKE_INTERVAL: Duration = Duration::from_secs(2);
const INTROSPECTION: &str = r#"<node>
  <interface name="org.mchose.Mouse">
    <method name="GetStatus"><arg type="s" direction="out"/></method>
    <method name="Refresh"><arg type="s" direction="out"/></method>
    <method name="Run"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
    <method name="Launch"><arg type="s" direction="out"/></method>
    <method name="GetPreferences"><arg type="s" direction="out"/></method>
    <method name="SetPreferences"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
    <signal name="StatusChanged"><arg type="s"/></signal>
  </interface>
  <interface name="org.freedesktop.DBus.Introspectable">
    <method name="Introspect"><arg type="s" direction="out"/></method>
  </interface>
</node>"#;

type Bus = c_void;
type Message = c_void;

#[repr(C)]
struct BusError {
    name: *const c_char,
    message: *const c_char,
    need_free: c_int,
}

#[link(name = "systemd")]
extern "C" {
    fn sd_bus_open_user(bus: *mut *mut Bus) -> c_int;
    fn sd_bus_unref(bus: *mut Bus) -> *mut Bus;
    fn sd_bus_message_unref(message: *mut Message) -> *mut Message;
    fn sd_bus_error_free(error: *mut BusError);
    fn sd_bus_request_name(bus: *mut Bus, name: *const c_char, flags: u64) -> c_int;
    fn sd_bus_set_method_call_timeout(bus: *mut Bus, usec: u64) -> c_int;
    fn sd_bus_add_object(
        bus: *mut Bus,
        slot: *mut *mut c_void,
        path: *const c_char,
        callback: unsafe extern "C" fn(*mut Message, *mut c_void, *mut BusError) -> c_int,
        userdata: *mut c_void,
    ) -> c_int;
    fn sd_bus_process(bus: *mut Bus, message: *mut *mut Message) -> c_int;
    fn sd_bus_wait(bus: *mut Bus, usec: u64) -> c_int;
    fn sd_bus_call_method(
        bus: *mut Bus,
        destination: *const c_char,
        path: *const c_char,
        interface: *const c_char,
        member: *const c_char,
        error: *mut BusError,
        reply: *mut *mut Message,
        types: *const c_char,
        ...
    ) -> c_int;
    fn sd_bus_message_read_basic(message: *mut Message, kind: c_char, value: *mut c_void) -> c_int;
    fn sd_bus_message_is_method_call(
        message: *mut Message,
        interface: *const c_char,
        member: *const c_char,
    ) -> c_int;
    fn sd_bus_reply_method_return(message: *mut Message, types: *const c_char, ...) -> c_int;
    fn sd_bus_reply_method_errorf(
        message: *mut Message,
        name: *const c_char,
        format: *const c_char,
        ...
    ) -> c_int;
    fn sd_bus_emit_signal(
        bus: *mut Bus,
        path: *const c_char,
        interface: *const c_char,
        member: *const c_char,
        types: *const c_char,
        ...
    ) -> c_int;
}

fn check(rc: c_int) -> io::Result<c_int> {
    if rc < 0 {
        Err(io::Error::from_raw_os_error(-rc))
    } else {
        Ok(rc)
    }
}

struct Connection(*mut Bus);

impl Connection {
    fn open() -> io::Result<Self> {
        let mut bus = ptr::null_mut();
        check(unsafe { sd_bus_open_user(&mut bus) })?;
        let connection = Self(bus);
        check(unsafe { sd_bus_set_method_call_timeout(bus, 90_000_000) })?;
        Ok(connection)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        unsafe {
            sd_bus_unref(self.0);
        }
    }
}

pub fn hid_lock() -> io::Result<File> {
    lock_hid(libc::LOCK_EX)
}

fn lock_hid(operation: c_int) -> io::Result<File> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::log::path().parent().unwrap().to_path_buf());
    fs::create_dir_all(&dir)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .open(dir.join("mchose-hid.lock"))?;
    loop {
        if unsafe { libc::flock(file.as_raw_fd(), operation) } == 0 {
            return Ok(file);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct CommandResult {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Serialize, Deserialize)]
struct Request {
    args: Vec<String>,
    cwd: Option<PathBuf>,
}

pub fn forward(args: &[String]) -> Result<Option<CommandResult>, String> {
    let Ok(bus) = Connection::open() else {
        return Ok(None);
    };
    let request = Request {
        args: args.to_vec(),
        cwd: Some(std::env::current_dir().map_err(|e| e.to_string())?),
    };
    let input = CString::new(serde_json::to_string(&request).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut error = BusError {
        name: ptr::null(),
        message: ptr::null(),
        need_free: 0,
    };
    let mut reply = ptr::null_mut();
    let rc = unsafe {
        sd_bus_call_method(
            bus.0,
            NAME.as_ptr(),
            PATH.as_ptr(),
            INTERFACE.as_ptr(),
            c"Run".as_ptr(),
            &mut error,
            &mut reply,
            c"s".as_ptr(),
            input.as_ptr(),
        )
    };
    if rc < 0 {
        let name = unsafe {
            if error.name.is_null() {
                String::new()
            } else {
                CStr::from_ptr(error.name).to_string_lossy().into_owned()
            }
        };
        let detail = unsafe {
            if error.message.is_null() {
                io::Error::from_raw_os_error(-rc).to_string()
            } else {
                CStr::from_ptr(error.message).to_string_lossy().into_owned()
            }
        };
        unsafe {
            sd_bus_error_free(&mut error);
        }
        return if name == "org.freedesktop.DBus.Error.ServiceUnknown"
            || name == "org.freedesktop.DBus.Error.NameHasNoOwner"
        {
            Ok(None)
        } else {
            Err(detail)
        };
    }
    let result = unsafe { read_string(reply) };
    unsafe {
        sd_bus_message_unref(reply);
        sd_bus_error_free(&mut error);
    }
    serde_json::from_str(&result.map_err(|e| e.to_string())?)
        .map(Some)
        .map_err(|e| e.to_string())
}

unsafe fn read_string(message: *mut Message) -> io::Result<String> {
    let mut value: *const c_char = ptr::null();
    let rc = check(sd_bus_message_read_basic(
        message,
        b's' as c_char,
        (&mut value as *mut *const c_char).cast(),
    ))?;
    if rc == 0 || value.is_null() {
        return Err(io::Error::other("Expected a D-Bus string"));
    }
    Ok(CStr::from_ptr(value).to_string_lossy().into_owned())
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    notifications: bool,
    interval_seconds: u64,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            notifications: true,
            interval_seconds: 60,
        }
    }
}

impl Preferences {
    fn path() -> PathBuf {
        crate::preset::path().with_file_name("preferences.json")
    }

    fn load() -> Self {
        fs::read(Self::path())
            .ok()
            .and_then(|data| serde_json::from_slice::<Self>(&data).ok())
            .filter(|p| (10..=600).contains(&p.interval_seconds))
            .unwrap_or_default()
    }

    fn save(&self) -> io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, path)
    }
}

/// A persistent pause marker lets the official web driver use the mouse
/// without background HID queries, even if the service restarts.
fn pause_path() -> PathBuf {
    crate::preset::path().with_file_name("monitor.paused")
}

pub fn monitor_paused() -> bool {
    pause_path().exists()
}

/// The caller holds the shared HID lock during this change.
pub fn monitor_command(action: &str) -> io::Result<&'static str> {
    let path = pause_path();
    match action {
        "pause" => {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, b"paused\n")?;
            Ok("Mouse monitoring paused. M HUB can access the mouse.")
        }
        "resume" => {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            Ok("Mouse monitoring resumed.")
        }
        "status" => Ok(if monitor_paused() {
            "paused"
        } else {
            "running"
        }),
        _ => Err(io::Error::other(
            "Usage: mchose monitor <pause|resume|status>",
        )),
    }
}

pub fn paused_status() -> Value {
    json!({
        "connected": false,
        "config_available": false,
        "paused": true,
        "error": "Monitoring paused for M HUB. Resume when the web driver is closed."
    })
}

/// Keep the most recent battery reading while the same receiver is present.
/// The live state remains disconnected until the mouse responds again.
fn retain_last_battery(state: &mut Value, previous: &Value, present: &[PathBuf]) {
    let Some(path) = previous["device"].as_str() else {
        return;
    };
    if !present
        .iter()
        .any(|device| device == std::path::Path::new(path))
    {
        return;
    }
    let battery = previous["battery"]
        .as_u64()
        .or_else(|| previous["last_battery"].as_u64());
    if let Some(battery) = battery {
        state["device"] = json!(path);
        state["last_battery"] = json!(battery);
        state["last_name"] = previous["name"]
            .as_str()
            .or_else(|| previous["last_name"].as_str())
            .map_or(Value::Null, |name| json!(name));
    }
}

fn battery_warning_level(battery: u64, charging: bool, notified: u8) -> Option<u8> {
    if charging {
        return None;
    }
    let level = if battery <= 10 {
        2
    } else if battery <= 20 {
        1
    } else {
        0
    };
    (level > notified).then_some(level)
}

/// Prefer the normal discovery flow if another candidate could be active.
fn recovery_receiver<'a>(state: &Value, candidates: &'a [Node]) -> Option<&'a Path> {
    if state["paused"] == true || (state["connected"] == true && state["config_available"] == true)
    {
        return None;
    }
    match candidates {
        [node] if device::is_l7_receiver(node) => Some(&node.dev),
        _ => None,
    }
}

struct Service {
    bus: *mut Bus,
    cached: Value,
    preferences: Preferences,
    next_refresh: Instant,
    notified: u8,
    notification_device: String,
    notification: Option<std::process::Child>,
    applications: Vec<std::process::Child>,
}

impl Service {
    fn refresh(&mut self) {
        let state = match hid_lock() {
            Ok(_lock) if monitor_paused() => paused_status(),
            Ok(_lock) => status::snapshot(None),
            Err(error) => json!({"connected": false, "error": error.to_string()}),
        };
        self.publish(state);
    }

    fn probe_receiver(&mut self, path: &Path) {
        self.next_refresh = Instant::now() + RECEIVER_WAKE_INTERVAL;
        let state = {
            let Ok(_lock) = lock_hid(libc::LOCK_EX | libc::LOCK_NB) else {
                return;
            };
            if monitor_paused() {
                return;
            }
            let ready = HidRaw::open(path).and_then(|dev| proto::receiver_config_ready(&dev));
            if !matches!(ready, Ok(true)) {
                return;
            }
            status::snapshot(None)
        };
        self.publish(state);
    }

    fn publish(&mut self, mut state: Value) {
        let needs_device = state["connected"] != true || state["config_available"] != true;
        let candidates = if needs_device {
            device::candidates().unwrap_or_default()
        } else {
            Vec::new()
        };
        if state["connected"] != true {
            let present: Vec<_> = candidates.iter().map(|node| node.dev.clone()).collect();
            retain_last_battery(&mut state, &self.cached, &present);
        }
        if state != self.cached {
            self.cached = state;
            if let Ok(data) = CString::new(self.cached.to_string()) {
                unsafe {
                    sd_bus_emit_signal(
                        self.bus,
                        PATH.as_ptr(),
                        INTERFACE.as_ptr(),
                        c"StatusChanged".as_ptr(),
                        c"s".as_ptr(),
                        data.as_ptr(),
                    );
                }
            }
        }
        self.notify();
        let interval = if self.cached["paused"] == true || !needs_device {
            Duration::from_secs(self.preferences.interval_seconds)
        } else if recovery_receiver(&self.cached, &candidates).is_some() {
            RECEIVER_WAKE_INTERVAL
        } else {
            Duration::from_secs(10)
        };
        self.next_refresh = Instant::now() + interval;
    }

    fn notify(&mut self) {
        if let Some(child) = &mut self.notification {
            if child.try_wait().ok().flatten().is_none() {
                return;
            }
            self.notification = None;
        }
        if self.cached["connected"] != true {
            return;
        }
        let Some(battery) = self.cached["battery"].as_u64() else {
            return;
        };
        let device = self.cached["name"].as_str().unwrap_or("MCHOSE mouse");
        if device != self.notification_device || self.cached["charging"] == true || battery > 20 {
            self.notified = 0;
            self.notification_device = device.to_owned();
        }
        if !self.preferences.notifications {
            return;
        }
        let Some(level) =
            battery_warning_level(battery, self.cached["charging"] == true, self.notified)
        else {
            return;
        };
        if let Ok(child) = Command::new("notify-send")
            .args([
                "-a",
                "MCHOSE Mouse",
                "-i",
                "input-mouse",
                "Mouse battery low",
                &format!("{device}: {battery}% remaining"),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.notification = Some(child);
            self.notified = level;
        }
    }

    fn launch(&mut self) -> Result<String, String> {
        let executable = std::env::current_exe().map_err(|e| e.to_string())?;
        let sibling = executable.with_file_name("mchose-gui");
        let mut child = Command::new(if sibling.exists() {
            sibling
        } else {
            PathBuf::from("mchose-gui")
        });
        self.applications
            .push(child.spawn().map_err(|e| e.to_string())?);
        Ok(String::new())
    }

    fn run(&mut self, input: &str) -> Result<String, String> {
        let request: Request = serde_json::from_str(input).map_err(|e| e.to_string())?;
        if monitor_paused() && request.args.first().map(String::as_str) == Some("status-json") {
            if self.cached["paused"] != true {
                self.refresh();
            }
            return serde_json::to_string(&CommandResult {
                code: 0,
                stdout: format!("{}\n", self.cached),
                stderr: String::new(),
            })
            .map_err(|e| e.to_string());
        }
        let mut command = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
        command.arg("--direct").args(&request.args);
        if let Some(cwd) = request.cwd {
            command.current_dir(cwd);
        }
        let output = command.output().map_err(|e| e.to_string())?;
        if !matches!(
            request.args.first().map(String::as_str),
            Some("help" | "--help" | "-h" | "log" | "devices" | "status-json" | "info" | "show")
        ) {
            self.refresh();
        }
        serde_json::to_string(&CommandResult {
            code: output.status.code().unwrap_or(1) as u8,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
        .map_err(|e| e.to_string())
    }
}

unsafe extern "C" fn dispatch(
    message: *mut Message,
    userdata: *mut c_void,
    _: *mut BusError,
) -> c_int {
    let service = &mut *userdata.cast::<Service>();
    let is = |member: &CStr| {
        sd_bus_message_is_method_call(message, INTERFACE.as_ptr(), member.as_ptr()) > 0
    };
    let result = if sd_bus_message_is_method_call(
        message,
        c"org.freedesktop.DBus.Introspectable".as_ptr(),
        c"Introspect".as_ptr(),
    ) > 0
    {
        Ok(INTROSPECTION.to_owned())
    } else if is(c"GetStatus") {
        Ok(service.cached.to_string())
    } else if is(c"Refresh") {
        service.refresh();
        Ok(service.cached.to_string())
    } else if is(c"Run") {
        read_string(message)
            .map_err(|e| e.to_string())
            .and_then(|input| service.run(&input))
    } else if is(c"Launch") {
        service.launch()
    } else if is(c"GetPreferences") {
        serde_json::to_string(&service.preferences).map_err(|e| e.to_string())
    } else if is(c"SetPreferences") {
        read_string(message)
            .map_err(|e| e.to_string())
            .and_then(|input| {
                let preferences: Preferences =
                    serde_json::from_str(&input).map_err(|e| e.to_string())?;
                if !(10..=600).contains(&preferences.interval_seconds) {
                    return Err("Interval must be 10–600 seconds".into());
                }
                preferences.save().map_err(|e| e.to_string())?;
                service.preferences = preferences;
                service.next_refresh = Instant::now();
                serde_json::to_string(&service.preferences).map_err(|e| e.to_string())
            })
    } else {
        return 0;
    };
    match result.and_then(|s| CString::new(s).map_err(|e| e.to_string())) {
        Ok(text) => sd_bus_reply_method_return(message, c"s".as_ptr(), text.as_ptr()),
        Err(error) => {
            let text = CString::new(error.replace('\0', "")).unwrap();
            sd_bus_reply_method_errorf(
                message,
                c"org.mchose.Mouse.Error".as_ptr(),
                c"%s".as_ptr(),
                text.as_ptr(),
            )
        }
    }
}

/// BOOTTIME advances through suspend while MONOTONIC does not.
fn suspended_seconds() -> i64 {
    let mut boot: libc::timespec = unsafe { std::mem::zeroed() };
    let mut mono = boot;
    unsafe {
        libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut boot);
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut mono);
    }
    boot.tv_sec - mono.tv_sec
}

pub fn serve() -> io::Result<()> {
    let bus = Connection::open()?;
    let mut service = Service {
        bus: bus.0,
        cached: json!({"connected": false}),
        preferences: Preferences::load(),
        next_refresh: Instant::now(),
        notified: 0,
        notification_device: String::new(),
        notification: None,
        applications: Vec::new(),
    };
    check(unsafe {
        sd_bus_add_object(
            bus.0,
            ptr::null_mut(),
            PATH.as_ptr(),
            dispatch,
            (&mut service as *mut Service).cast(),
        )
    })?;
    check(unsafe { sd_bus_request_name(bus.0, NAME.as_ptr(), 0) })?;
    let mut known_nodes = Vec::new();
    let mut suspend = suspended_seconds();
    loop {
        service
            .applications
            .retain_mut(|child| child.try_wait().ok().flatten().is_none());
        let candidates = device::candidates().unwrap_or_default();
        let current_nodes: Vec<_> = candidates.iter().map(|node| node.dev.clone()).collect();
        let current_suspend = suspended_seconds();
        if monitor_paused() != (service.cached["paused"] == true)
            || current_nodes != known_nodes
            || (suspend - current_suspend).abs() > 1
        {
            service.refresh();
            known_nodes = current_nodes;
            suspend = current_suspend;
        } else if Instant::now() >= service.next_refresh {
            match recovery_receiver(&service.cached, &candidates) {
                Some(path) => service.probe_receiver(path),
                None => service.refresh(),
            }
        }
        if check(unsafe { sd_bus_process(bus.0, ptr::null_mut()) })? == 0 {
            let wait = service
                .next_refresh
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(2));
            check(unsafe { sd_bus_wait(bus.0, wait.as_micros() as u64) })?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_notifications_trigger_once_at_each_threshold_and_not_while_charging() {
        assert_eq!(battery_warning_level(21, false, 0), None);
        assert_eq!(battery_warning_level(20, false, 0), Some(1));
        assert_eq!(battery_warning_level(19, false, 1), None);
        assert_eq!(battery_warning_level(10, false, 1), Some(2));
        assert_eq!(battery_warning_level(5, false, 2), None);
        assert_eq!(battery_warning_level(10, true, 0), None);
    }

    #[test]
    fn sleeping_receiver_keeps_last_battery_until_receiver_is_removed() {
        let path = PathBuf::from("/dev/hidraw8");
        let live =
            json!({"device": path, "connected": true, "name": "MCHOSE L7 Ultra+", "battery": 85});
        let mut sleeping = json!({"connected": false, "error": "No responding mouse"});
        retain_last_battery(&mut sleeping, &live, &[path.clone()]);
        assert_eq!(sleeping["last_battery"], 85);
        assert_eq!(sleeping["connected"], false);
        assert!(sleeping["battery"].is_null());
        let mut still_sleeping = json!({"connected": false});
        retain_last_battery(&mut still_sleeping, &sleeping, &[path]);
        assert_eq!(still_sleeping["last_name"], "MCHOSE L7 Ultra+");
        assert_eq!(still_sleeping["last_battery"], 85);
        let mut unplugged = json!({"connected": false});
        retain_last_battery(&mut unplugged, &still_sleeping, &[]);
        assert!(unplugged["last_battery"].is_null());
    }

    #[test]
    fn wake_probe_only_targets_a_single_l7_receiver_when_status_is_unavailable() {
        let node = |pid| Node {
            dev: PathBuf::from("/dev/hidraw8"),
            vid: 0x5253,
            pid,
            name: String::new(),
            descriptor: vec![0xb1, 0x02],
        };
        let sleeping = json!({"connected": false, "config_available": false});
        let awake = json!({"connected": true, "config_available": true});
        let pending = json!({"connected": true, "config_available": false});
        let receiver = [node(0x1020)];
        assert_eq!(
            recovery_receiver(&sleeping, &receiver),
            Some(Path::new("/dev/hidraw8"))
        );
        assert!(recovery_receiver(&pending, &receiver).is_some());
        assert!(recovery_receiver(&awake, &receiver).is_none());
        assert!(recovery_receiver(&paused_status(), &receiver).is_none());
        assert!(recovery_receiver(&sleeping, &[node(0x4016)]).is_none());
        assert!(recovery_receiver(&sleeping, &[]).is_none());
        assert!(recovery_receiver(&sleeping, &[node(0x1020), node(0x4016)]).is_none());
    }
}
