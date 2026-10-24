use crate::app::list_units;
use crate::config::FilePinStore;
use crate::desktop::{DesktopCommand, DesktopSender};
use crate::domain::{
    is_pinned, remove_pin, upsert_pin, ExpectedState, PinnedUnit, UnitAction, UnitFilter, UnitName,
    UnitRecord, UnitScope, UnitState,
};
use crate::presentation::{unit_state_presentation, STATUS_CSS};
use crate::systemd::SystemctlUnitSource;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use gtk::{
    Application, ApplicationWindow, Box as GtkBox, Button, ColumnView, ColumnViewColumn,
    ComboBoxText, CustomSorter, Image, Label, NoSelection, Ordering, Orientation, ScrolledWindow,
    SearchEntry, SignalListItemFactory, SortListModel,
};
use std::rc::Rc;

pub struct GuiController {
    window: ApplicationWindow,
    state: Rc<GuiState>,
}

impl GuiController {
    pub fn show(&self) {
        self.refresh();
        self.window.present();
    }

    pub fn refresh(&self) {
        refresh_units(&self.state);
    }

    /// Refreshes an open window that shows the pinned view. Other views list
    /// every service; rebuilding them on each external change would reset the
    /// scroll position while the user browses, so they refresh on demand only.
    pub fn refresh_pinned_view(&self) {
        if should_auto_refresh(self.window.is_visible(), selected_view(&self.state)) {
            self.refresh();
        }
    }
}

fn should_auto_refresh(window_visible: bool, view: ServiceView) -> bool {
    window_visible && view == ServiceView::Pinned
}

#[derive(Clone, Debug)]
struct ServiceRow {
    name: UnitName,
    scope: UnitScope,
    active_state: UnitState,
    description: String,
    pinned: bool,
}

impl ServiceRow {
    fn from_unit(unit: UnitRecord, pins: &[PinnedUnit]) -> Self {
        Self {
            pinned: is_pinned(pins, unit.scope, &unit.name),
            name: unit.name,
            scope: unit.scope,
            active_state: unit.active_state,
            description: unit.description,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ServiceView {
    Pinned,
    All,
    Failed,
}

struct GuiState {
    rows: gio::ListStore,
    view: ComboBoxText,
    search: SearchEntry,
    scope: ComboBoxText,
    state: ComboBoxText,
    status: Label,
    store: FilePinStore,
    source: SystemctlUnitSource,
    sender: DesktopSender,
}

pub fn build(app: &Application, sender: DesktopSender) -> GuiController {
    install_css();

    let window = ApplicationWindow::builder()
        .application(app)
        .title("UnitPin")
        .default_width(980)
        .default_height(660)
        .build();

    let root = GtkBox::new(Orientation::Vertical, 12);
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);

    let controls = GtkBox::new(Orientation::Horizontal, 8);
    let view = ComboBoxText::new();
    view.append(Some("pinned"), "Pinned");
    view.append(Some("all"), "All services");
    view.append(Some("failed"), "Failed");
    view.set_active_id(Some("pinned"));
    view.set_tooltip_text(Some("Service view"));

    let search = SearchEntry::new();
    search.set_hexpand(true);
    search.set_placeholder_text(Some("Search services"));

    let scope = ComboBoxText::new();
    scope.append(Some("both"), "Both");
    scope.append(Some("user"), "User");
    scope.append(Some("system"), "System");
    scope.set_active_id(Some("both"));
    scope.set_tooltip_text(Some("Service scope"));

    let state = ComboBoxText::new();
    state.append(Some("all"), "All");
    state.append(Some("active"), "Active");
    state.append(Some("inactive"), "Inactive");
    state.append(Some("failed"), "Failed");
    state.set_active_id(Some("all"));
    state.set_tooltip_text(Some("Service state"));

    let refresh = Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Refresh")
        .build();

    controls.append(&view);
    controls.append(&search);
    controls.append(&scope);
    controls.append(&state);
    controls.append(&refresh);

    let rows = gio::ListStore::new::<glib::BoxedAnyObject>();
    let default_sorter = default_sorter();
    let sorted_rows = SortListModel::new(Some(rows.clone()), Some(default_sorter.clone()));
    let selection = NoSelection::new(Some(sorted_rows.clone()));
    let table = ColumnView::new(Some(selection));
    table.set_vexpand(true);
    table.set_hexpand(true);
    table.set_reorderable(false);
    table.append_column(&service_column());
    table.append_column(&state_column());
    table.append_column(&description_column());

    let scrolled = ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .child(&table)
        .build();

    let status = Label::new(None);
    status.set_xalign(0.0);

    root.append(&controls);
    root.append(&scrolled);
    root.append(&status);
    window.set_child(Some(&root));
    window.connect_close_request(|window| {
        window.hide();
        glib::Propagation::Stop
    });

    let gui = Rc::new(GuiState {
        rows,
        view,
        search,
        scope,
        state,
        status,
        store: FilePinStore::default().unwrap_or_else(|_| FilePinStore::new("pins")),
        source: SystemctlUnitSource::default(),
        sender,
    });

    table.append_column(&action_column(Rc::clone(&gui)));
    table.append_column(&pin_column(Rc::clone(&gui)));

    {
        let default_sorter = default_sorter.clone();
        let sorted_rows = sorted_rows.clone();
        table.connect_sorter_notify(move |table| {
            if let Some(sorter) = table.sorter() {
                sorted_rows.set_sorter(Some(&sorter));
            } else {
                sorted_rows.set_sorter(Some(&default_sorter));
            }
        });
    }

    {
        let view = gui.view.clone();
        let gui = Rc::clone(&gui);
        view.connect_changed(move |_| refresh_units(&gui));
    }

    {
        let gui = Rc::clone(&gui);
        refresh.connect_clicked(move |_| refresh_units(&gui));
    }

    {
        let search = gui.search.clone();
        let gui = Rc::clone(&gui);
        search.connect_search_changed(move |_| refresh_units(&gui));
    }

    {
        let scope = gui.scope.clone();
        let gui = Rc::clone(&gui);
        scope.connect_changed(move |_| refresh_units(&gui));
    }

    {
        let state = gui.state.clone();
        let gui = Rc::clone(&gui);
        state.connect_changed(move |_| refresh_units(&gui));
    }

    refresh_units(&gui);

    GuiController { window, state: gui }
}

fn refresh_units(gui: &Rc<GuiState>) {
    gui.rows.remove_all();

    match load_view(gui) {
        Ok((units, pins)) => {
            gui.status.set_text(&format!(
                "{}: {} services, {} pinned",
                selected_view(gui).label(),
                units.len(),
                pins.len()
            ));

            for unit in units {
                let row = ServiceRow::from_unit(unit, &pins);
                gui.rows.append(&glib::BoxedAnyObject::new(row));
            }
        }
        Err(error) => gui.status.set_text(&error),
    }
}

fn install_css() {
    let provider = gtk::CssProvider::new();

    provider.load_from_data(STATUS_CSS);

    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn load_view(gui: &GuiState) -> Result<(Vec<UnitRecord>, Vec<PinnedUnit>), String> {
    let pins = gui.store.load().map_err(|e| e.to_string())?;
    let filter = selected_filter(gui);
    let scopes = selected_scopes(gui);
    let mut units = list_units(&gui.source, &scopes, &filter).map_err(|e| e.to_string())?;

    match selected_view(gui) {
        ServiceView::Pinned => units.retain(|unit| is_pinned(&pins, unit.scope, &unit.name)),
        ServiceView::All | ServiceView::Failed => {}
    }

    Ok((units, pins))
}

fn service_column() -> ColumnViewColumn {
    let factory = SignalListItemFactory::new();

    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        let cell = GtkBox::new(Orientation::Horizontal, 8);
        let scope = Image::new();
        let name = Label::new(None);
        name.set_xalign(0.0);
        name.set_hexpand(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);

        cell.append(&scope);
        cell.append(&name);
        item.set_child(Some(&cell));
    });

    factory.connect_bind(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        let row = row_data(item);
        let cell = item.child().and_downcast::<GtkBox>().expect("cell box");
        let scope = cell
            .first_child()
            .and_downcast::<Image>()
            .expect("scope icon");
        let name = scope
            .next_sibling()
            .and_downcast::<Label>()
            .expect("name label");

        scope.set_icon_name(Some(scope_icon(row.scope)));
        scope.set_tooltip_text(Some(scope_tooltip(row.scope)));
        name.set_text(row.name.as_str());
        name.set_tooltip_text(None);
    });

    let column = ColumnViewColumn::new(Some("Service"), Some(factory));
    column.set_resizable(true);
    column.set_expand(true);
    column.set_sorter(Some(&row_sorter(|left, right| {
        left.name.as_str().cmp(right.name.as_str())
    })));
    column
}

fn state_column() -> ColumnViewColumn {
    let factory = SignalListItemFactory::new();

    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        let state = Label::new(Some("●"));
        state.add_css_class("status-dot");
        state.set_width_chars(2);
        state.set_xalign(0.5);
        item.set_child(Some(&state));
    });

    factory.connect_bind(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        let row = row_data(item);
        let state = item.child().and_downcast::<Label>().expect("state label");

        let presentation = unit_state_presentation(&row.active_state);

        set_state_class(&state, presentation.css_class);
        state.set_tooltip_text(Some(presentation.tooltip));
    });

    let column = ColumnViewColumn::new(Some("State"), Some(factory));
    column.set_resizable(false);
    column.set_fixed_width(64);
    column.set_sorter(Some(&row_sorter(|left, right| {
        state_rank(&left.active_state)
            .cmp(&state_rank(&right.active_state))
            .then_with(|| left.name.as_str().cmp(right.name.as_str()))
    })));
    column
}

fn description_column() -> ColumnViewColumn {
    let factory = SignalListItemFactory::new();

    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        let description = Label::new(None);
        description.set_xalign(0.0);
        description.set_hexpand(true);
        description.set_ellipsize(gtk::pango::EllipsizeMode::End);
        item.set_child(Some(&description));
    });

    factory.connect_bind(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        let row = row_data(item);
        let description = item
            .child()
            .and_downcast::<Label>()
            .expect("description label");

        description.set_text(&row.description);
        description.set_tooltip_text(None);
    });

    let column = ColumnViewColumn::new(Some("Description"), Some(factory));
    column.set_resizable(true);
    column.set_expand(true);
    column.set_sorter(Some(&row_sorter(|left, right| {
        left.description
            .cmp(&right.description)
            .then_with(|| left.name.as_str().cmp(right.name.as_str()))
    })));
    column
}

fn pin_column(gui: Rc<GuiState>) -> ColumnViewColumn {
    let factory = SignalListItemFactory::new();

    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        let row = row_data(item);
        let row_object = item
            .item()
            .and_downcast::<glib::BoxedAnyObject>()
            .expect("row object");
        let button = Button::builder()
            .icon_name(pin_icon(row.pinned))
            .tooltip_text(pin_tooltip(row.pinned))
            .build();
        let button_for_click = button.clone();
        let scope = row.scope;
        let name = row.name.clone();
        let gui = Rc::clone(&gui);

        button.connect_clicked(move |_| {
            let pinned = match toggle_pin(&gui.store, scope, &name) {
                Ok(pinned) => pinned,
                Err(error) => {
                    gui.status.set_text(&error);
                    return;
                }
            };

            row_object.borrow_mut::<ServiceRow>().pinned = pinned;
            button_for_click.set_icon_name(pin_icon(pinned));
            button_for_click.set_tooltip_text(Some(pin_tooltip(pinned)));
            refresh_pin_count(&gui);
            gui.sender.send(DesktopCommand::PinsChanged);
        });

        item.set_child(Some(&button));
    });

    factory.connect_unbind(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        item.set_child(None::<&gtk::Widget>);
    });

    let column = ColumnViewColumn::new(Some("Pin"), Some(factory));
    column.set_resizable(false);
    column.set_fixed_width(74);
    column.set_sorter(Some(&row_sorter(|left, right| {
        right
            .pinned
            .cmp(&left.pinned)
            .then_with(|| left.name.as_str().cmp(right.name.as_str()))
    })));
    column
}

fn action_column(gui: Rc<GuiState>) -> ColumnViewColumn {
    let factory = SignalListItemFactory::new();

    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        let row = row_data(item);
        let actions = GtkBox::new(Orientation::Horizontal, 4);

        if row.pinned {
            for action in [primary_action(&row), UnitAction::Stop] {
                actions.append(&service_action_button(
                    Rc::clone(&gui),
                    row.scope,
                    row.name.clone(),
                    action,
                ));
            }
        }

        item.set_child(Some(&actions));
    });

    factory.connect_unbind(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
        item.set_child(None::<&gtk::Widget>);
    });

    let column = ColumnViewColumn::new(Some("Actions"), Some(factory));
    column.set_resizable(false);
    column.set_fixed_width(96);
    column
}

fn service_action_button(
    gui: Rc<GuiState>,
    scope: UnitScope,
    name: UnitName,
    action: UnitAction,
) -> Button {
    let button = Button::builder()
        .icon_name(action_icon(action))
        .tooltip_text(action.label())
        .build();

    button.connect_clicked(move |_| match gui.source.run_action(scope, &name, action) {
        Ok(()) => {
            gui.status
                .set_text(&format!("{} {} {}", action.as_str(), scope, name));
            gui.sender.send(DesktopCommand::UnitsChanged);
        }
        Err(error) => gui.status.set_text(&error.to_string()),
    });

    button
}

fn row_data(item: &gtk::ListItem) -> ServiceRow {
    item.item()
        .and_downcast::<glib::BoxedAnyObject>()
        .expect("row object")
        .borrow::<ServiceRow>()
        .clone()
}

fn object_row_data(object: &glib::Object) -> ServiceRow {
    object
        .clone()
        .downcast::<glib::BoxedAnyObject>()
        .expect("row object")
        .borrow::<ServiceRow>()
        .clone()
}

fn row_sorter(
    compare: impl Fn(&ServiceRow, &ServiceRow) -> std::cmp::Ordering + 'static,
) -> CustomSorter {
    CustomSorter::new(move |left, right| {
        let left = object_row_data(left);
        let right = object_row_data(right);

        gtk_ordering(compare(&left, &right))
    })
}

fn default_sorter() -> CustomSorter {
    row_sorter(|left, right| default_row_order(left, right))
}

fn default_row_order(left: &ServiceRow, right: &ServiceRow) -> std::cmp::Ordering {
    right
        .pinned
        .cmp(&left.pinned)
        .then_with(|| left.name.as_str().cmp(right.name.as_str()))
}

fn gtk_ordering(ordering: std::cmp::Ordering) -> Ordering {
    match ordering {
        std::cmp::Ordering::Less => Ordering::Smaller,
        std::cmp::Ordering::Equal => Ordering::Equal,
        std::cmp::Ordering::Greater => Ordering::Larger,
    }
}

fn state_rank(state: &UnitState) -> u8 {
    match state {
        UnitState::Failed => 0,
        UnitState::Activating | UnitState::Deactivating | UnitState::Reloading => 1,
        UnitState::Inactive => 2,
        UnitState::Unknown(_) => 3,
        UnitState::Active => 4,
    }
}

fn toggle_pin(store: &FilePinStore, scope: UnitScope, name: &UnitName) -> Result<bool, String> {
    let pins = store.load().map_err(|e| e.to_string())?;
    let pinned = !is_pinned(&pins, scope, name);
    let pins = if pinned {
        upsert_pin(
            pins,
            PinnedUnit::new(name.clone(), scope, ExpectedState::Active),
        )
    } else {
        remove_pin(pins, scope, name)
    };

    store.save(&pins).map_err(|e| e.to_string())?;

    Ok(pinned)
}

fn refresh_pin_count(gui: &Rc<GuiState>) {
    let pins = match gui.store.load() {
        Ok(pins) => pins,
        Err(error) => {
            gui.status.set_text(&error.to_string());
            return;
        }
    };

    gui.status.set_text(&format!(
        "{} services, {} pinned",
        gui.rows.n_items(),
        pins.len()
    ));
}

fn selected_filter(gui: &GuiState) -> UnitFilter {
    let query = gui.search.text().trim().to_owned();
    let state = match selected_view(gui) {
        ServiceView::Failed => Some(UnitState::Failed),
        ServiceView::Pinned | ServiceView::All => selected_state(&gui.state),
    };

    UnitFilter {
        query: (!query.is_empty()).then_some(query),
        state,
        services_only: true,
        ..UnitFilter::default()
    }
}

fn selected_view(gui: &GuiState) -> ServiceView {
    match gui.view.active_id().as_deref() {
        Some("all") => ServiceView::All,
        Some("failed") => ServiceView::Failed,
        _ => ServiceView::Pinned,
    }
}

fn selected_scopes(gui: &GuiState) -> Vec<UnitScope> {
    match gui.scope.active_id().as_deref() {
        Some("user") => vec![UnitScope::User],
        Some("system") => vec![UnitScope::System],
        _ => vec![UnitScope::User, UnitScope::System],
    }
}

fn selected_state(state: &ComboBoxText) -> Option<UnitState> {
    match state.active_id().as_deref() {
        Some("active") => Some(UnitState::Active),
        Some("inactive") => Some(UnitState::Inactive),
        Some("failed") => Some(UnitState::Failed),
        _ => None,
    }
}

fn scope_icon(scope: UnitScope) -> &'static str {
    match scope {
        UnitScope::User => "avatar-default-symbolic",
        UnitScope::System => "computer-symbolic",
    }
}

fn scope_tooltip(scope: UnitScope) -> &'static str {
    match scope {
        UnitScope::User => "User service",
        UnitScope::System => "System service",
    }
}

fn set_state_class(label: &Label, css_class: &str) {
    for class in [
        "status-active",
        "status-inactive",
        "status-failed",
        "status-transition",
        "status-unknown",
    ] {
        label.remove_css_class(class);
    }

    label.add_css_class(css_class);
}

fn pin_icon(pinned: bool) -> &'static str {
    if pinned {
        "view-pin-symbolic"
    } else {
        "list-add-symbolic"
    }
}

fn pin_tooltip(pinned: bool) -> &'static str {
    if pinned {
        "Unpin service"
    } else {
        "Pin service"
    }
}

fn action_icon(action: UnitAction) -> &'static str {
    match action {
        UnitAction::Start => "media-playback-start-symbolic",
        UnitAction::Stop => "media-playback-stop-symbolic",
        UnitAction::Restart => "view-refresh-symbolic",
    }
}

fn primary_action(row: &ServiceRow) -> UnitAction {
    match row.active_state {
        UnitState::Active => UnitAction::Restart,
        _ => UnitAction::Start,
    }
}

impl ServiceView {
    fn label(self) -> &'static str {
        match self {
            Self::Pinned => "Pinned",
            Self::All => "All services",
            Self::Failed => "Failed",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{default_row_order, primary_action, should_auto_refresh, ServiceRow, ServiceView};
    use crate::domain::{UnitAction, UnitName, UnitScope, UnitState};
    use std::str::FromStr;

    #[test]
    fn auto_refresh_only_updates_a_visible_pinned_view() {
        assert!(should_auto_refresh(true, ServiceView::Pinned));
        assert!(!should_auto_refresh(false, ServiceView::Pinned));
        assert!(!should_auto_refresh(true, ServiceView::All));
        assert!(!should_auto_refresh(true, ServiceView::Failed));
    }

    #[test]
    fn default_order_puts_pinned_rows_first() {
        let pinned = row("b.service", true);
        let unpinned = row("a.service", false);

        assert_eq!(
            default_row_order(&pinned, &unpinned),
            std::cmp::Ordering::Less
        );
    }

    #[test]
    fn default_order_sorts_names_within_pin_groups() {
        let left = row("a.service", true);
        let right = row("b.service", true);

        assert_eq!(default_row_order(&left, &right), std::cmp::Ordering::Less);
    }

    #[test]
    fn active_row_primary_action_restarts() {
        let row = row_with_state("a.service", UnitState::Active);

        assert_eq!(primary_action(&row), UnitAction::Restart);
    }

    #[test]
    fn inactive_row_primary_action_starts() {
        let row = row_with_state("a.service", UnitState::Inactive);

        assert_eq!(primary_action(&row), UnitAction::Start);
    }

    #[test]
    fn service_view_labels_match_product_scope() {
        assert_eq!(ServiceView::Pinned.label(), "Pinned");
        assert_eq!(ServiceView::All.label(), "All services");
        assert_eq!(ServiceView::Failed.label(), "Failed");
    }

    fn row(name: &str, pinned: bool) -> ServiceRow {
        row_with(name, pinned, UnitState::Active)
    }

    fn row_with_state(name: &str, active_state: UnitState) -> ServiceRow {
        row_with(name, false, active_state)
    }

    fn row_with(name: &str, pinned: bool, active_state: UnitState) -> ServiceRow {
        ServiceRow {
            name: UnitName::from_str(name).unwrap(),
            scope: UnitScope::User,
            active_state,
            description: String::new(),
            pinned,
        }
    }
}
