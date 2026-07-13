mod command_bus;

pub use command_bus::{command_bus, DesktopCommand, DesktopSender};

use crate::gui;
use crate::indicator;
use gtk::prelude::*;
use gtk::Application;
use std::cell::RefCell;
use std::rc::Rc;

const APP_ID: &str = "io.github.joachimdunkel.UnitPin";

pub fn run() -> Result<(), String> {
    let (sender, receiver) = command_bus().map_err(|error| error.to_string())?;
    let indicator = indicator::spawn(sender.clone())?;
    let app = Application::builder().application_id(APP_ID).build();
    let indicator = Rc::new(indicator);
    let receiver = Rc::new(RefCell::new(Some(receiver)));

    app.connect_activate(move |app| {
        let gui = Rc::new(gui::build(app, sender.clone()));
        let indicator = Rc::clone(&indicator);

        if let Some(receiver) = receiver.borrow_mut().take() {
            let app = app.clone();
            let gui = Rc::clone(&gui);

            receiver.attach(move |command| match command {
                DesktopCommand::ShowWindow => gui.show(),
                DesktopCommand::PinsChanged | DesktopCommand::UnitsChanged => indicator.refresh(),
                DesktopCommand::Quit => app.quit(),
            });
        }
    });

    app.run_with_args(&["unitpin"]);

    Ok(())
}
