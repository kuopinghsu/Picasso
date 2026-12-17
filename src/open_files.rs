//! Files the system asks Picasso to open after it has started: from a second
//! launch, such as a photo opened with Picasso in the file manager while
//! Picasso is running, and on macOS from Finder, which sends them to the
//! running app as an Apple Event rather than on the command line.
//!
//! The first Picasso listens on a local port named in `instance.port` in its
//! data folder, beside a secret only processes of the same user can read. A
//! later launch with paths sends them there and quits, so one window opens
//! them all.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// File in the data folder naming the running Picasso's port and secret.
const INSTANCE_FILE: &str = "instance.port";
/// Reply a running Picasso sends once it has the paths.
const ACCEPTED: &str = "ok";
/// How long a later launch waits for the running one to answer.
const ANSWER_WAIT: Duration = Duration::from_secs(2);

/// Paths waiting for the window, in the order they came.
static INBOX: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// Wakes the window when paths arrive.
static WAKE: OnceLock<eframe::egui::Context> = OnceLock::new();
/// The instance file this Picasso wrote, with the port it names.
static LISTENING: OnceLock<(PathBuf, u16)> = OnceLock::new();

/// Lets arriving paths wake the window of `ctx`.
pub fn wake_with(ctx: &eframe::egui::Context) {
    let _ = WAKE.set(ctx.clone());
    if !INBOX.lock().map(|inbox| inbox.is_empty()).unwrap_or(true) {
        ctx.request_repaint();
    }
}

/// The paths that arrived since the last call.
pub fn take() -> Vec<PathBuf> {
    INBOX
        .lock()
        .map(|mut inbox| std::mem::take(&mut *inbox))
        .unwrap_or_default()
}

fn deliver(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    if let Ok(mut inbox) = INBOX.lock() {
        inbox.extend(paths);
    }
    if let Some(ctx) = WAKE.get() {
        ctx.request_repaint();
    }
}

/// Sends `paths` to a Picasso already running on the library in `data_dir`.
/// True when it took them, so this launch has nothing left to do.
pub fn forward(data_dir: &Path, paths: &[PathBuf]) -> bool {
    let Some((port, secret)) = read_instance(data_dir) else {
        return false;
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, ANSWER_WAIT) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(ANSWER_WAIT));
    let _ = stream.set_write_timeout(Some(ANSWER_WAIT));
    let mut message = format!("{secret}\n");
    let mut sent = 0;
    for path in paths {
        // Relative paths mean nothing to the other process.
        let path = std::path::absolute(path).unwrap_or_else(|_| path.clone());
        let Some(text) = path.to_str().filter(|text| !text.contains('\n')) else {
            continue;
        };
        message.push_str(text);
        message.push('\n');
        sent += 1;
    }
    // Paths that can't be sent are opened by this launch instead.
    if sent == 0 {
        return false;
    }
    message.push('\n');
    if stream.write_all(message.as_bytes()).is_err() {
        return false;
    }
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).is_ok() && answer.trim() == ACCEPTED
}

/// Listens for later launches, for as long as Picasso runs. Paths they send
/// are delivered to [`take`].
pub fn listen(data_dir: &Path) {
    listen_with(data_dir, deliver);
}

/// Listens as [`listen`] does, handing the paths that arrive to `deliver`.
fn listen_with(data_dir: &Path, deliver: impl Fn(Vec<PathBuf>) + Send + 'static) {
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) else {
        return;
    };
    let Ok(port) = listener.local_addr().map(|address| address.port()) else {
        return;
    };
    let secret = new_secret();
    if write_instance(data_dir, port, &secret).is_err() {
        return;
    }
    let _ = LISTENING.set((data_dir.to_path_buf(), port));
    let _ = std::thread::Builder::new()
        .name("picasso-open-files".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Some(paths) = receive(stream, &secret) {
                    deliver(paths);
                }
            }
        });
}

/// Takes away the instance file as Picasso quits, unless a later Picasso
/// has written its own since, so no later launch sends its secret and
/// paths to whatever takes the port next.
pub fn stop_listening() {
    let Some((data_dir, port)) = LISTENING.get() else {
        return;
    };
    if read_instance(data_dir).is_some_and(|(named, _)| named == *port) {
        let _ = std::fs::remove_file(data_dir.join(INSTANCE_FILE));
    }
}

/// The paths a later launch sent on `stream`, once its secret matches.
fn receive(stream: TcpStream, secret: &str) -> Option<Vec<PathBuf>> {
    let _ = stream.set_read_timeout(Some(ANSWER_WAIT));
    let mut reply = stream.try_clone().ok()?;
    let mut lines = BufReader::new(stream).lines();
    if !same_secret(&lines.next()?.ok()?, secret) {
        return None;
    }
    let mut paths = Vec::new();
    for line in lines {
        let line = line.ok()?;
        if line.is_empty() {
            break;
        }
        paths.push(PathBuf::from(line));
    }
    let _ = reply.write_all(format!("{ACCEPTED}\n").as_bytes());
    Some(paths)
}

/// Whether `given` is `secret`, taking as long whichever byte differs, so
/// the time taken tells nothing of how much of it was right.
fn same_secret(given: &str, secret: &str) -> bool {
    let (given, secret) = (given.as_bytes(), secret.as_bytes());
    given.len() == secret.len()
        && given
            .iter()
            .zip(secret)
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

fn read_instance(data_dir: &Path) -> Option<(u16, String)> {
    let text = std::fs::read_to_string(data_dir.join(INSTANCE_FILE)).ok()?;
    let (port, secret) = text.trim().split_once(' ')?;
    Some((port.parse().ok()?, secret.to_string()))
}

fn write_instance(data_dir: &Path, port: u16, secret: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let path = data_dir.join(INSTANCE_FILE);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path)?;
    #[cfg(unix)]
    {
        // A file left from before keeps its old permissions otherwise.
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(format!("{port} {secret}\n").as_bytes())
}

fn new_secret() -> String {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 16];
    if ring::rand::SystemRandom::new().fill(&mut bytes).is_err() {
        // Without a secret no other launch can reach this one, which is no
        // worse than not listening.
        return String::from("-");
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Has Finder's requests to open files reach [`take`]. Called before the
/// window opens: the handler is installed as the app finishes launching,
/// after AppKit's own, which would otherwise take the files first.
#[cfg(target_os = "macos")]
pub fn handle_finder_opens() {
    macos::install();
}

#[cfg(not(target_os = "macos"))]
pub fn handle_finder_opens() {}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{define_class, msg_send, sel, AnyThread};
    use objc2_foundation::{
        NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSString,
    };

    /// `kCoreEventClass` and `kAEOpenDocuments`.
    const CORE_EVENTS: u32 = u32::from_be_bytes(*b"aevt");
    const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
    /// `keyDirectObject`, the list of files.
    const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "PicassoOpenFiles"]
        struct OpenFiles;

        impl OpenFiles {
            #[unsafe(method(willFinishLaunching:))]
            fn will_finish_launching(&self, _note: &NSNotification) {
                let manager = NSAppleEventManager::sharedAppleEventManager();
                // SAFETY: `self` lives for the rest of the process (see
                // `install`), and the selector names a method of this class
                // that takes the event and its reply.
                unsafe {
                    let _: () = msg_send![
                        &*manager,
                        setEventHandler: self as &AnyObject,
                        andSelector: sel!(openDocuments:withReply:),
                        forEventClass: CORE_EVENTS,
                        andEventID: OPEN_DOCUMENTS
                    ];
                }
            }

            #[unsafe(method(openDocuments:withReply:))]
            fn open_documents(
                &self,
                event: &NSAppleEventDescriptor,
                _reply: &NSAppleEventDescriptor,
            ) {
                // SAFETY: the keyword is a four-character code, as the method takes.
                let list: Option<Retained<NSAppleEventDescriptor>> =
                    unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT] };
                let Some(list) = list else {
                    return;
                };
                let mut paths = Vec::new();
                // The list counts from 1; a single file may come as itself.
                let count = list.numberOfItems();
                let items: Vec<Retained<NSAppleEventDescriptor>> = if count > 0 {
                    (1..=count)
                        .filter_map(|index| list.descriptorAtIndex(index))
                        .collect()
                } else {
                    vec![list]
                };
                for item in items {
                    if let Some(path) = item.fileURLValue().and_then(|url| url.path()) {
                        paths.push(std::path::PathBuf::from(path.to_string()));
                    }
                }
                super::deliver(paths);
            }
        }
    );

    pub fn install() {
        // SAFETY: a plain NSObject subclass with no instance variables.
        let handler: Retained<OpenFiles> = unsafe { msg_send![OpenFiles::alloc(), init] };
        let center = NSNotificationCenter::defaultCenter();
        let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
        // SAFETY: the selector names a method of the handler that takes the
        // notification; the handler is kept for the life of the process, so
        // the center never calls a freed object.
        unsafe {
            center.addObserver_selector_name_object(
                &handler,
                sel!(willFinishLaunching:),
                Some(&name),
                None,
            );
        }
        std::mem::forget(handler);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_launch_hands_its_paths_to_the_first() {
        let dir = std::env::temp_dir().join(format!("picasso-instance-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(
            !forward(&dir, &[PathBuf::from("/a.jpg")]),
            "nothing running"
        );
        // A channel of its own rather than the shared inbox, which the app's
        // tests running beside this one take from.
        let (sent, arrived) = std::sync::mpsc::channel();
        listen_with(&dir, move |paths| {
            let _ = sent.send(paths);
        });
        let photo = std::env::temp_dir().join("beach.jpg");
        assert!(forward(&dir, std::slice::from_ref(&photo)));
        let got = arrived.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(got, [photo]);

        // A launch that doesn't know the secret is turned away.
        let (port, _) = read_instance(&dir).unwrap();
        std::fs::write(dir.join(INSTANCE_FILE), format!("{port} wrong\n")).unwrap();
        assert!(!forward(&dir, &[PathBuf::from("/b.jpg")]));
        assert!(arrived.recv_timeout(Duration::from_millis(100)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
