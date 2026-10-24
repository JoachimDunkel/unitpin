use gtk::glib;
use gtk::glib::{ControlFlow, IOCondition};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DesktopCommand {
    ShowWindow,
    /// The pin list changed, either from within UnitPin or on disk.
    PinsChanged,
    /// UnitPin itself ran a unit action.
    UnitsChanged,
    /// Units may have changed outside UnitPin (systemd signal or periodic check).
    ExternalUnitsChanged,
    Quit,
}

#[derive(Clone, Debug)]
pub struct DesktopSender {
    commands: mpsc::Sender<DesktopCommand>,
    wake: Arc<Mutex<UnixStream>>,
}

pub struct DesktopReceiver {
    commands: mpsc::Receiver<DesktopCommand>,
    wake: UnixStream,
}

pub fn command_bus() -> Result<(DesktopSender, DesktopReceiver), std::io::Error> {
    let (read_wake, write_wake) = UnixStream::pair()?;
    read_wake.set_nonblocking(true)?;
    write_wake.set_nonblocking(true)?;

    let (commands, receiver) = mpsc::channel();

    Ok((
        DesktopSender {
            commands,
            wake: Arc::new(Mutex::new(write_wake)),
        },
        DesktopReceiver {
            commands: receiver,
            wake: read_wake,
        },
    ))
}

impl DesktopSender {
    pub fn send(&self, command: DesktopCommand) {
        if self.commands.send(command).is_err() {
            return;
        }

        if let Ok(mut wake) = self.wake.lock() {
            let _ = wake.write_all(&[1]);
        }
    }
}

impl DesktopReceiver {
    pub fn attach<F>(self, mut handle_command: F)
    where
        F: FnMut(DesktopCommand) + 'static,
    {
        let fd = self.wake.as_raw_fd();
        let mut wake = self.wake;
        let commands = self.commands;

        glib::source::unix_fd_add_local(fd, IOCondition::IN, move |_, _| {
            drain_wake(&mut wake);

            while let Ok(command) = commands.try_recv() {
                handle_command(command);
            }

            ControlFlow::Continue
        });
    }
}

fn drain_wake(wake: &mut UnixStream) {
    let mut buffer = [0; 64];

    loop {
        match wake.read(&mut buffer) {
            Ok(0) => return,
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return,
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{command_bus, DesktopCommand};

    #[test]
    fn sender_accepts_commands_after_receiver_creation() {
        let (sender, _receiver) = command_bus().unwrap();

        sender.send(DesktopCommand::PinsChanged);
    }
}
