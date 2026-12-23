//! Exports the app's menus to desktops that show them outside of the window, such as the global
//! menu of KDE Plasma.
//!
//! The menus are served on the session bus with the `com.canonical.dbusmenu` interface. Every
//! toplevel tells the desktop their address, through its window properties on X11 or through the
//! compositor on Wayland.

use std::{cell::RefCell, collections::BTreeMap, ops::Range, rc::Rc, sync::Arc};

use anyhow::Context as _;
use ashpd::zbus::{
    self, ObjectPath, OwnedVariant, Structure, Variant, connection, fdo,
    object_server::SignalEmitter, proxy::MethodFlags,
};
use futures::{
    StreamExt as _,
    channel::{mpsc, oneshot},
    stream,
};
use gpui::{
    Action, AnyWindowHandle, ForegroundExecutor, KeyBinding, KeybindingKeystroke, Keymap, Menu,
    MenuCommandState, MenuItem, Task,
};
use gpui_util::collections::{FxHashMap, FxHashSet};
use parking_lot::Mutex;

const MENU_PATH: &str = "/MenuBar";
const REGISTRAR_NAME: &str = "com.canonical.AppMenu.Registrar";
const REGISTRAR_PATH: &str = "/com/canonical/AppMenu/Registrar";

/// The id that the interface gives to the menu bar itself.
const ROOT: i32 = 0;

/// Where a desktop finds the menus on the session bus.
pub(crate) struct AppMenuAddress {
    pub(crate) service: String,
    pub(crate) path: &'static str,
}

/// Tells the desktop the address of a window's menus, or that it has none.
type Publish = Box<dyn Fn(Option<&AppMenuAddress>)>;

/// The app's menus. The session bus is only used once there are menus and a window to show.
#[derive(Clone)]
pub(crate) struct AppMenu(Rc<RefCell<AppMenuState>>);

struct AppMenuState {
    executor: ForegroundExecutor,
    layout: Arc<Mutex<Layout>>,
    commands: BTreeMap<i32, Command>,
    /// The ids of the current items. Later ones weren't used yet.
    ids: Range<i32>,
    windows: FxHashMap<AnyWindowHandle, Window>,
    /// The window that had the focus last. A panel can take the focus away to show its menu.
    last_focused: Option<AnyWindowHandle>,
    /// The window whose menu the app is handling.
    target: Option<AnyWindowHandle>,
    server: Option<Server>,
    callbacks: Callbacks,
}

#[derive(Default)]
struct Callbacks {
    will_open: Option<Box<dyn FnMut()>>,
    validate: Option<Box<dyn FnMut(&dyn Action) -> Option<MenuCommandState>>>,
    action: Option<Box<dyn FnMut(&dyn Action)>>,
}

struct Command {
    action: Box<dyn Action>,
    disabled: bool,
}

struct Window {
    publish: Publish,
    is_published: bool,
    x_window: Option<u32>,
}

/// The connection to the session bus. The tasks end when it is dropped.
struct Server {
    updates: mpsc::UnboundedSender<Update>,
    address: Option<AppMenuAddress>,
    _connection: Task<()>,
    _requests: Task<()>,
}

/// What the desktop asks the app.
enum Request {
    Connected(AppMenuAddress),
    AboutToShow { id: i32, done: oneshot::Sender<()> },
    Opened,
    Clicked(i32),
}

/// What the app tells the desktop.
enum Update {
    Layout,
    Properties(PropertyChanges),
    /// Answers [`Request::AboutToShow`]. The changes that it caused were sent before.
    ReadyToShow(oneshot::Sender<()>),
    AddWindow(u32),
    RemoveWindow(u32),
    RegistrarChanged {
        is_running: bool,
    },
}

type Properties = BTreeMap<&'static str, Variant<'static>>;

/// An item with its descendants, as the interface defines it.
type LayoutNode = (i32, Properties, Vec<Variant<'static>>);

#[derive(Default)]
struct PropertyChanges {
    updated: Vec<(i32, Properties)>,
    removed: Vec<(i32, Vec<&'static str>)>,
}

#[derive(Default)]
struct Layout {
    revision: u32,
    /// The items by id. The menu bar itself is [`ROOT`].
    items: BTreeMap<i32, Item>,
}

struct Item {
    kind: ItemKind,
    label: String,
    checked: bool,
    enabled: bool,
    /// The keystrokes, each with its modifiers first.
    shortcut: Vec<Vec<String>>,
    children: Vec<i32>,
}

#[derive(Clone, Copy, PartialEq)]
enum ItemKind {
    Separator,
    Action,
    Submenu,
}

/// Shows the menus for a window until it is dropped.
pub(crate) struct AppMenuWindow {
    menu: AppMenu,
    handle: AnyWindowHandle,
}

impl AppMenu {
    pub(crate) fn new(executor: ForegroundExecutor) -> Self {
        Self(Rc::new(RefCell::new(AppMenuState {
            executor,
            layout: Arc::default(),
            commands: BTreeMap::new(),
            ids: ROOT + 1..ROOT + 1,
            windows: FxHashMap::default(),
            last_focused: None,
            target: None,
            server: None,
            callbacks: Callbacks::default(),
        })))
    }

    pub(crate) fn on_will_open(&self, callback: Box<dyn FnMut()>) {
        self.0.borrow_mut().callbacks.will_open = Some(callback);
    }

    pub(crate) fn on_validate(
        &self,
        callback: Box<dyn FnMut(&dyn Action) -> Option<MenuCommandState>>,
    ) {
        self.0.borrow_mut().callbacks.validate = Some(callback);
    }

    pub(crate) fn on_action(&self, callback: Box<dyn FnMut(&dyn Action)>) {
        self.0.borrow_mut().callbacks.action = Some(callback);
    }

    /// The window that a menu belongs to, while the app handles that menu.
    pub(crate) fn target(&self) -> Option<AnyWindowHandle> {
        self.0.borrow().target
    }

    #[cfg(all(test, feature = "wayland"))]
    pub(crate) fn last_focused(&self) -> Option<AnyWindowHandle> {
        self.0.borrow().last_focused
    }

    /// Replaces the menus.
    pub(crate) fn install(&self, menus: &[Menu], keymap: &Keymap) {
        self.0.borrow_mut().install(menus, keymap);
        self.connect_if_needed();
    }

    /// Shows the menus for a toplevel, also if they are installed later. `x_window` is its X11
    /// window, if it has one.
    pub(crate) fn add_window(
        &self,
        handle: AnyWindowHandle,
        x_window: Option<u32>,
        publish: Publish,
    ) -> AppMenuWindow {
        let mut state = self.0.borrow_mut();
        state.windows.insert(
            handle,
            Window {
                publish,
                is_published: false,
                x_window,
            },
        );
        state.publish();
        drop(state);
        self.connect_if_needed();
        AppMenuWindow {
            menu: self.clone(),
            handle,
        }
    }

    fn connect_if_needed(&self) {
        let state = self.0.borrow();
        if state.server.is_none() && !state.windows.is_empty() && !state.layout.lock().is_empty() {
            drop(state);
            self.connect(connection::Builder::session());
        }
    }

    /// Serves the menus on the bus of `builder`.
    pub(crate) fn connect(&self, builder: connection::Builder<'static>) {
        let (requests, mut received) = mpsc::unbounded();
        let (updates, sent) = mpsc::unbounded();
        let mut state = self.0.borrow_mut();
        let server = MenuServer {
            layout: state.layout.clone(),
            requests,
        };
        let connection = state.executor.background_executor().spawn(async move {
            if let Err(error) = serve(builder, server, sent).await {
                log::debug!("failed to show the app's menus on the desktop: {error:?}");
            }
        });
        let menu = Rc::downgrade(&self.0);
        let requests = state.executor.spawn(async move {
            while let Some(request) = received.next().await {
                let Some(state) = menu.upgrade() else {
                    return;
                };
                Self(state).handle(request);
            }
        });
        state.server = Some(Server {
            updates,
            address: None,
            _connection: connection,
            _requests: requests,
        });
    }

    fn handle(&self, request: Request) {
        match request {
            Request::Connected(address) => {
                let mut state = self.0.borrow_mut();
                if let Some(server) = &mut state.server {
                    server.address = Some(address);
                }
                state.publish();
            }
            Request::AboutToShow { id, done } => {
                self.validate(id);
                self.0.borrow().send(Update::ReadyToShow(done));
            }
            Request::Opened => {
                self.call(
                    |callbacks| &mut callbacks.will_open,
                    |will_open| will_open(),
                );
            }
            Request::Clicked(id) => {
                let action = match self.0.borrow().commands.get(&id) {
                    Some(command) if !command.disabled => command.action.boxed_clone(),
                    _ => return,
                };
                self.call(
                    |callbacks| &mut callbacks.action,
                    |run| run(action.as_ref()),
                );
            }
        }
    }

    /// Updates which items of a menu are enabled and their shortcuts, which depend on the focus.
    fn validate(&self, id: i32) {
        let actions = self.0.borrow().actions_in(id);
        let states = self.call(
            |callbacks| &mut callbacks.validate,
            |validate| {
                actions
                    .into_iter()
                    .filter_map(|(id, action)| Some((id, validate(action.as_ref())?)))
                    .collect::<Vec<_>>()
            },
        );
        self.0.borrow().apply(states.unwrap_or_default());
    }

    /// Runs a callback of the app without a borrow, since it can call back into the platform.
    fn call<F: ?Sized, R>(
        &self,
        slot: impl Fn(&mut Callbacks) -> &mut Option<Box<F>>,
        run: impl FnOnce(&mut F) -> R,
    ) -> Option<R> {
        let mut state = self.0.borrow_mut();
        let mut callback = slot(&mut state.callbacks).take()?;
        state.target = state.last_focused;
        drop(state);
        let result = run(&mut callback);
        let mut state = self.0.borrow_mut();
        state.target = None;
        // The callback may have replaced itself.
        slot(&mut state.callbacks).get_or_insert(callback);
        Some(result)
    }
}

impl AppMenuState {
    fn send(&self, update: Update) {
        if let Some(server) = &self.server {
            server.updates.unbounded_send(update).ok();
        }
    }

    fn install(&mut self, menus: &[Menu], keymap: &Keymap) {
        let mut layout = self.layout.lock();
        // Apps often install the same menus again.
        let mut new = Items::new(self.ids.start, menus, keymap);
        if new.is_same(&layout.items, &self.commands) {
            let changes = layout.replace(new.items);
            drop(layout);
            self.send(Update::Properties(changes));
        } else {
            // The desktop can still report a click on an item that was just replaced. Its id must
            // not run the action of another one, so ids aren't used again.
            new = Items::new(self.ids.end, menus, keymap);
            self.ids = self.ids.end..new.next_id;
            layout.items = new.items;
            layout.revision = layout.revision.wrapping_add(1);
            drop(layout);
            self.send(Update::Layout);
        }
        self.commands = new.commands;
        self.publish();
    }

    /// Tells the desktop where the menus of the windows are, or that there are none any more.
    fn publish(&mut self) {
        let Some(server) = &self.server else {
            return;
        };
        let address = (server.address.as_ref()).filter(|_| !self.layout.lock().is_empty());
        for window in self.windows.values_mut() {
            if window.is_published == address.is_some() {
                continue;
            }
            window.is_published = address.is_some();
            (window.publish)(address);
            if let Some(x_window) = window.x_window {
                let update = match address {
                    Some(_) => Update::AddWindow(x_window),
                    None => Update::RemoveWindow(x_window),
                };
                server.updates.unbounded_send(update).ok();
            }
        }
    }

    /// The actions directly in the submenu `id`.
    fn actions_in(&self, id: i32) -> Vec<(i32, Box<dyn Action>)> {
        let layout = self.layout.lock();
        let children = layout.items.get(&id).map_or(&[][..], |item| &item.children);
        children
            .iter()
            .filter_map(|id| Some((*id, self.commands.get(id)?.action.boxed_clone())))
            .collect()
    }

    /// Applies what the app says about its actions to their items.
    fn apply(&self, states: Vec<(i32, MenuCommandState)>) {
        let mut changes = PropertyChanges::default();
        let mut layout = self.layout.lock();
        for (id, state) in states {
            // The app can replace the menus while it is asked.
            let (Some(item), Some(command)) = (layout.items.get_mut(&id), self.commands.get(&id))
            else {
                continue;
            };
            let previous = item.properties();
            item.enabled = state.enabled && !command.disabled;
            item.shortcut = shortcut(state.binding.as_ref());
            changes.add(id, previous, item.properties());
        }
        drop(layout);
        self.send(Update::Properties(changes));
    }
}

impl AppMenuWindow {
    /// The window got the focus, so a menu that opens from now on is about it.
    pub(crate) fn focused(&self) {
        self.menu.0.borrow_mut().last_focused = Some(self.handle);
    }
}

impl Drop for AppMenuWindow {
    fn drop(&mut self) {
        let mut state = self.menu.0.borrow_mut();
        let window = state.windows.remove(&self.handle);
        if let Some(x_window) = window.and_then(|window| window.x_window) {
            state.send(Update::RemoveWindow(x_window));
        }
        if state.last_focused == Some(self.handle) {
            state.last_focused = None;
        }
    }
}

/// Menus on their way into a [`Layout`].
struct Items {
    items: BTreeMap<i32, Item>,
    commands: BTreeMap<i32, Command>,
    next_id: i32,
}

impl Items {
    fn new(first_id: i32, menus: &[Menu], keymap: &Keymap) -> Self {
        let mut items = Self {
            items: BTreeMap::new(),
            commands: BTreeMap::new(),
            next_id: first_id,
        };
        let children = menus
            .iter()
            .map(|menu| items.add_menu(menu, keymap))
            .collect();
        items.items.insert(ROOT, Item::submenu("", children, true));
        items
    }

    fn insert(&mut self, item: Item) -> i32 {
        let id = self.next_id;
        self.next_id += 1;
        self.items.insert(id, item);
        id
    }

    fn add_menu(&mut self, menu: &Menu, keymap: &Keymap) -> i32 {
        let children = (menu.items.iter())
            .filter_map(|item| self.add_item(item, keymap))
            .collect();
        self.insert(Item::submenu(&menu.name, children, !menu.disabled))
    }

    /// Adds an item unless it only exists on another platform.
    fn add_item(&mut self, item: &MenuItem, keymap: &Keymap) -> Option<i32> {
        let id = match item {
            MenuItem::Separator => self.insert(Item::new(ItemKind::Separator, "")),
            MenuItem::Submenu(menu) => self.add_menu(menu, keymap),
            MenuItem::SystemMenu(_) => return None,
            MenuItem::Action {
                name,
                action,
                checked,
                disabled,
                ..
            } => {
                let binding = keymap
                    .bindings_for_action_in_context(action.as_ref(), &[])
                    .next_back();
                let id = self.insert(Item {
                    checked: *checked,
                    enabled: !disabled,
                    shortcut: shortcut(binding),
                    ..Item::new(ItemKind::Action, name)
                });
                let command = Command {
                    action: action.boxed_clone(),
                    disabled: *disabled,
                };
                self.commands.insert(id, command);
                id
            }
        };
        Some(id)
    }

    /// Whether these only differ from `items` in properties that the desktop can update.
    fn is_same(&self, items: &BTreeMap<i32, Item>, commands: &BTreeMap<i32, Command>) -> bool {
        self.items.len() == items.len()
            && (self.items.iter().zip(items))
                .all(|((id, item), (other_id, other))| id == other_id && item.is_same(other))
            && (self.commands.values().zip(commands.values()))
                .all(|(command, other)| command.action.partial_eq(other.action.as_ref()))
    }
}

impl Item {
    fn new(kind: ItemKind, label: &str) -> Self {
        Self {
            kind,
            label: label.to_owned(),
            checked: false,
            enabled: true,
            shortcut: Vec::new(),
            children: Vec::new(),
        }
    }

    fn submenu(label: &str, children: Vec<i32>, enabled: bool) -> Self {
        Self {
            enabled,
            children,
            ..Self::new(ItemKind::Submenu, label)
        }
    }

    /// Whether the desktop can turn one into the other by updating properties. It can't make an
    /// existing item checkable.
    fn is_same(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.label == other.label
            && self.checked == other.checked
            && self.children == other.children
    }

    /// The properties in `names`, or all of them if it is empty.
    fn properties_named(&self, names: &[String]) -> Properties {
        let mut properties = self.properties();
        if !names.is_empty() {
            properties.retain(|name, _| names.iter().any(|wanted| wanted == name));
        }
        properties
    }

    fn properties(&self) -> Properties {
        let mut properties = Properties::new();
        match self.kind {
            ItemKind::Separator => {
                properties.insert("type", "separator".into());
                return properties;
            }
            ItemKind::Submenu => {
                properties.insert("children-display", "submenu".into());
            }
            ItemKind::Action => {}
        }
        // A single underscore marks the access key.
        properties.insert("label", self.label.replace('_', "__").into());
        properties.insert("enabled", self.enabled.into());
        if self.checked {
            properties.insert("toggle-type", "checkmark".into());
            properties.insert("toggle-state", 1i32.into());
        }
        if !self.shortcut.is_empty() {
            properties.insert("shortcut", self.shortcut.clone().into());
        }
        properties
    }
}

impl PropertyChanges {
    fn add(&mut self, id: i32, mut previous: Properties, current: Properties) {
        let updated: Properties = current
            .into_iter()
            .filter(|(name, value)| previous.remove(name).as_ref() != Some(value))
            .collect();
        if !updated.is_empty() {
            self.updated.push((id, updated));
        }
        if !previous.is_empty() {
            self.removed.push((id, previous.into_keys().collect()));
        }
    }
}

impl Layout {
    fn is_empty(&self) -> bool {
        self.items
            .get(&ROOT)
            .is_none_or(|root| root.children.is_empty())
    }

    /// Replaces the items by ones with the same ids.
    fn replace(&mut self, items: BTreeMap<i32, Item>) -> PropertyChanges {
        let mut changes = PropertyChanges::default();
        for ((id, previous), item) in self.items.iter().zip(items.values()) {
            changes.add(*id, previous.properties(), item.properties());
        }
        self.items = items;
        changes
    }

    /// Describes an item and its descendants down to `depth` levels, or all if it is negative.
    fn node(&self, id: i32, depth: i32, names: &[String]) -> Option<LayoutNode> {
        let item = self.items.get(&id)?;
        let mut children = Vec::new();
        if depth != 0 {
            let nodes = (item.children.iter()).filter_map(|id| self.node(*id, depth - 1, names));
            children.extend(nodes.map(|node| Variant::from(Structure::from(node))));
        }
        Some((id, item.properties_named(names), children))
    }
}

/// The keystrokes of `binding` with the key names of Qt, since Plasma is the main reader.
fn shortcut(binding: Option<&KeyBinding>) -> Vec<Vec<String>> {
    let keystrokes = binding.map_or(&[][..], KeyBinding::keystrokes);
    // The interface has no name for this modifier.
    if (keystrokes.iter()).any(|keystroke| keystroke.modifiers().function) {
        return Vec::new();
    }
    let keys = |keystroke: &KeybindingKeystroke| {
        let modifiers = keystroke.modifiers();
        [
            (modifiers.control, "Control"),
            (modifiers.alt, "Alt"),
            (modifiers.shift, "Shift"),
            (modifiers.platform, "Super"),
        ]
        .into_iter()
        .filter_map(|(is_held, name)| is_held.then(|| name.to_owned()))
        .chain([key_name(keystroke.key())])
        .collect()
    };
    keystrokes.iter().map(keys).collect()
}

fn key_name(key: &str) -> String {
    match key {
        "+" => "plus".to_owned(),
        "-" => "minus".to_owned(),
        "enter" => "Return".to_owned(),
        "backspace" => "BackSpace".to_owned(),
        "pageup" => "PgUp".to_owned(),
        "pagedown" => "PgDown".to_owned(),
        _ => {
            let mut characters = key.chars();
            let first = characters.next();
            (first.into_iter().flat_map(char::to_uppercase))
                .chain(characters)
                .collect()
        }
    }
}

/// Serves the menus on the session bus until `updates` ends.
async fn serve(
    builder: connection::Builder<'static>,
    menu: MenuServer,
    updates: mpsc::UnboundedReceiver<Update>,
) -> anyhow::Result<()> {
    let requests = menu.requests.clone();
    let layout = menu.layout.clone();
    let connection = builder.serve_at(MENU_PATH, menu).build().await?;
    let service = connection.unique_name().context("the bus gave no name")?;
    requests.unbounded_send(Request::Connected(AppMenuAddress {
        service: service.to_string(),
        path: MENU_PATH,
    }))?;

    let emitter = SignalEmitter::new(&connection, MENU_PATH)?;
    let registrar =
        zbus::Proxy::new(&connection, REGISTRAR_NAME, REGISTRAR_PATH, REGISTRAR_NAME).await?;
    let owner_changes = registrar.receive_owner_changed().await?;
    let bus = fdo::DBusProxy::new(&connection).await?;
    let mut is_registrar_running = bus.name_has_owner(REGISTRAR_NAME.try_into()?).await?;
    let mut x_windows = FxHashSet::default();

    let mut updates = stream::select(
        updates,
        owner_changes.map(|owner| Update::RegistrarChanged {
            is_running: owner.is_some(),
        }),
    );
    while let Some(update) = updates.next().await {
        match update {
            Update::Layout => {
                let revision = layout.lock().revision;
                MenuServer::layout_updated(&emitter, revision, ROOT).await?;
            }
            Update::Properties(PropertyChanges { updated, removed }) => {
                if !updated.is_empty() || !removed.is_empty() {
                    MenuServer::items_properties_updated(&emitter, updated, removed).await?;
                }
            }
            Update::ReadyToShow(done) => {
                done.send(()).ok();
            }
            Update::AddWindow(x_window) => {
                x_windows.insert(x_window);
                if is_registrar_running {
                    register(&registrar, x_window).await;
                }
            }
            Update::RemoveWindow(x_window) => {
                if x_windows.remove(&x_window) && is_registrar_running {
                    call_registrar(&registrar, "UnregisterWindow", (x_window,).into()).await;
                }
            }
            Update::RegistrarChanged { is_running } => {
                is_registrar_running = is_running;
                if is_running {
                    for x_window in &x_windows {
                        register(&registrar, *x_window).await;
                    }
                }
            }
        }
    }
    Ok(())
}

async fn register(registrar: &zbus::Proxy<'_>, x_window: u32) {
    let body = (x_window, ObjectPath::from_static_str_unchecked(MENU_PATH));
    call_registrar(registrar, "RegisterWindow", body.into()).await;
}

/// Calls the registrar without starting one.
async fn call_registrar(registrar: &zbus::Proxy<'_>, method: &str, body: Structure<'_>) {
    let flags = MethodFlags::NO_REPLY_EXPECTED | MethodFlags::NO_AUTO_START;
    let result = registrar
        .call_with_flags::<_, _, ()>(method, flags, &body)
        .await;
    if let Err(error) = result {
        log::debug!("failed to call {method} of the menu registrar: {error:?}");
    }
}

/// The menus as the desktop reads them.
struct MenuServer {
    layout: Arc<Mutex<Layout>>,
    requests: mpsc::UnboundedSender<Request>,
}

impl MenuServer {
    fn request(&self, request: Request) {
        // The app no longer listens while it quits.
        self.requests.unbounded_send(request).ok();
    }

    fn has_item(&self, id: i32) -> bool {
        self.layout.lock().items.contains_key(&id)
    }

    fn handle_event(&self, id: i32, event: &str) {
        match event {
            "clicked" => self.request(Request::Clicked(id)),
            "opened" => self.request(Request::Opened),
            _ => {}
        }
    }

    /// Waits until the app has updated the items of a menu.
    async fn prepare_to_show(&self, id: i32) {
        let (done, wait) = oneshot::channel();
        self.request(Request::AboutToShow { id, done });
        wait.await.ok();
    }
}

fn unknown_item(id: i32) -> fdo::Error {
    fdo::Error::InvalidArgs(format!("there is no menu item {id}"))
}

/// <https://github.com/AyatanaIndicators/libdbusmenu/blob/master/libdbusmenu-glib/dbus-menu.xml>
#[zbus::interface(name = "com.canonical.dbusmenu", crate = "ashpd::zbus")]
impl MenuServer {
    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        property_names: Vec<String>,
    ) -> fdo::Result<(u32, LayoutNode)> {
        let layout = self.layout.lock();
        let node = layout.node(parent_id, recursion_depth, &property_names);
        Ok((
            layout.revision,
            node.ok_or_else(|| unknown_item(parent_id))?,
        ))
    }

    /// Returns the properties of all items if `ids` is empty.
    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        property_names: Vec<String>,
    ) -> Vec<(i32, Properties)> {
        let layout = self.layout.lock();
        (layout.items.iter())
            .filter(|(id, _)| ids.is_empty() || ids.contains(id))
            .map(|(id, item)| (*id, item.properties_named(&property_names)))
            .collect()
    }

    fn get_property(&self, id: i32, name: &str) -> fdo::Result<Variant<'static>> {
        let layout = self.layout.lock();
        let item = layout.items.get(&id).ok_or_else(|| unknown_item(id))?;
        (item.properties().remove(name))
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("item {id} has no property {name}")))
    }

    fn event(&self, id: i32, event_id: &str, _data: OwnedVariant, _timestamp: u32) {
        self.handle_event(id, event_id);
    }

    /// Returns the ids that don't exist.
    fn event_group(&self, events: Vec<(i32, String, OwnedVariant, u32)>) -> Vec<i32> {
        let mut unknown = Vec::new();
        for (id, event_id, _, _) in events {
            if self.has_item(id) {
                self.handle_event(id, &event_id);
            } else {
                unknown.push(id);
            }
        }
        unknown
    }

    /// Returns whether the desktop has to read the menu again. The app only updates properties
    /// here, and those are sent before this returns.
    async fn about_to_show(&self, id: i32) -> bool {
        self.prepare_to_show(id).await;
        false
    }

    /// Returns the ids that have to be read again, and those that don't exist.
    async fn about_to_show_group(&self, ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        let (known, unknown) = ids
            .into_iter()
            .partition::<Vec<_>, _>(|id| self.has_item(*id));
        for id in known {
            self.prepare_to_show(id).await;
        }
        (Vec::new(), unknown)
    }

    #[zbus(signal)]
    async fn items_properties_updated(
        emitter: &SignalEmitter<'_>,
        updated_props: Vec<(i32, Properties)>,
        removed_props: Vec<(i32, Vec<&str>)>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn layout_updated(
        emitter: &SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::{LinuxPlatform, test_bus::TestBus};
    use futures::{
        FutureExt as _,
        future::{Either, select},
    };
    use gpui::{KeyBinding, Platform as _, WindowHandle, WindowingModes};
    use std::{cell::Cell, time::Duration};

    gpui::actions!(app_menu_tests, [Open, Save, Wrap, Hidden]);

    /// The id of the first menu. Submenus come after their items.
    const FILE: i32 = 6;

    fn keymap() -> Keymap {
        Keymap::new(vec![
            KeyBinding::new("ctrl-o", Open, None),
            KeyBinding::new("ctrl-k ctrl-shift-pageup", Save, None),
            KeyBinding::new("fn-w", Wrap, None),
        ])
    }

    fn menus(is_wrapping: bool) -> [Menu; 2] {
        [
            Menu::new("File").items([
                MenuItem::action("Open snake_case", Open),
                MenuItem::separator(),
                MenuItem::submenu(Menu::new("More").items([MenuItem::action("Save", Save)])),
                MenuItem::action("Hidden", Hidden).disabled(true),
            ]),
            Menu::new("View").items([MenuItem::action("Wrap", Wrap).checked(is_wrapping)]),
        ]
    }

    type OwnedProperties = BTreeMap<String, OwnedVariant>;
    type OwnedNode = (i32, OwnedProperties, Vec<OwnedVariant>);

    /// Reads the menus like a desktop does.
    struct Desktop(zbus::Proxy<'static>);

    impl Desktop {
        async fn layout(&self, parent: i32, depth: i32) -> (u32, OwnedNode) {
            let names: &[&str] = &[];
            self.0
                .call("GetLayout", &(parent, depth, names))
                .await
                .unwrap()
        }

        async fn send(&self, id: i32, event: &str) {
            let body = (id, event, Variant::from(0i32), 0u32);
            self.0.call::<_, _, ()>("Event", &body).await.unwrap();
        }

        async fn about_to_show(&self, id: i32) -> bool {
            self.0.call("AboutToShow", &id).await.unwrap()
        }

        async fn signals(&self, name: &'static str) -> zbus::proxy::SignalStream<'static> {
            self.0.receive_signal(name).await.unwrap()
        }
    }

    fn describe((id, properties, children): OwnedNode) -> String {
        let properties: Vec<_> = (properties.iter())
            .map(|(name, value)| format!("{name}={}", **value))
            .collect();
        let mut lines = format!("{id} {}\n", properties.join(" "));
        for child in children {
            let node = OwnedNode::try_from(Structure::try_from(child).unwrap()).unwrap();
            for line in describe(node).lines() {
                lines += &format!("  {line}\n");
            }
        }
        lines
    }

    fn describe_update(update: &zbus::Message) -> String {
        type Updated = Vec<(i32, OwnedProperties)>;
        let (updated, removed): (Updated, Vec<(i32, Vec<String>)>) =
            update.body().deserialize().unwrap();
        let updated = updated
            .into_iter()
            .map(|(id, properties)| describe((id, properties, vec![])));
        let removed = removed
            .into_iter()
            .map(|(id, names)| format!("{id} -{}\n", names.join(" -")));
        updated.chain(removed).collect()
    }

    struct Registrar(mpsc::UnboundedSender<(&'static str, u32)>);

    #[zbus::interface(name = "com.canonical.AppMenu.Registrar", crate = "ashpd::zbus")]
    impl Registrar {
        fn register_window(&self, window: u32, menu: ObjectPath<'_>) {
            assert_eq!(menu.as_str(), MENU_PATH);
            self.0.unbounded_send(("register", window)).unwrap();
        }

        fn unregister_window(&self, window: u32) {
            self.0.unbounded_send(("unregister", window)).unwrap();
        }
    }

    /// Runs `scenario` with the menus of a headless app that serves them on a bus of its own.
    #[expect(
        clippy::disallowed_methods,
        reason = "real D-Bus I/O requires a wall-clock timeout, not a GPUI scheduler timer"
    )]
    fn run<F: Future<Output = ()> + 'static>(scenario: impl FnOnce(AppMenu, String) -> F) {
        let (_bus, address) = TestBus::start().unwrap();
        let platform = Rc::new(LinuxPlatform::new(WindowingModes::HEADLESS));
        let menu = AppMenu::new(platform.foreground_executor());
        menu.connect(connection::Builder::address(address.as_str()));
        let scenario = Box::pin(scenario(menu, address));
        let completed = Rc::new(Cell::new(false));
        platform.run(Box::new({
            let (platform, completed) = (platform.clone(), completed.clone());
            move || {
                let timeout = async_io::Timer::after(Duration::from_secs(15));
                let executor = platform.foreground_executor();
                let run = async move {
                    let result = select(scenario, timeout).await;
                    completed.set(matches!(result, Either::Left(_)));
                    platform.quit();
                };
                executor.spawn(run).detach();
            }
        }));
        assert!(completed.get(), "timed out");
    }

    async fn connect(address: &str) -> zbus::Connection {
        let bus = connection::Builder::address(address).build();
        bus.await.unwrap()
    }

    /// Adds a window that reports the address of its menus.
    fn add_window(
        menu: &AppMenu,
        id: u64,
        x_window: Option<u32>,
    ) -> (AppMenuWindow, mpsc::UnboundedReceiver<Option<String>>) {
        let (published, addresses) = mpsc::unbounded();
        let handle = WindowHandle::<gpui::Empty>::new(id.into()).into();
        let publish = Box::new(move |address: Option<&AppMenuAddress>| {
            let address = address.map(|address| format!("{}{}", address.service, address.path));
            published.unbounded_send(address).ok();
        });
        (menu.add_window(handle, x_window, publish), addresses)
    }

    async fn desktop(address: &str, published: Option<String>) -> Desktop {
        let published = published.expect("an address");
        let (service, _) = published.split_at(published.find('/').unwrap());
        let connection = connect(address).await;
        let interface = "com.canonical.dbusmenu";
        let proxy = zbus::Proxy::new_owned(connection, service.to_owned(), MENU_PATH, interface);
        Desktop(proxy.await.unwrap())
    }

    #[test]
    fn the_desktop_reads_the_menus_and_runs_their_actions() {
        run(|menu, address| async move {
            let (ran, mut actions) = mpsc::unbounded();
            menu.on_action(Box::new({
                let menu = menu.clone();
                move |action| {
                    let ran = ran.unbounded_send((action.name(), menu.target()));
                    ran.unwrap();
                }
            }));
            let (window, mut addresses) = add_window(&menu, 1, None);
            let (_other_window, _) = add_window(&menu, 2, None);
            menu.install(&menus(false), &keymap());
            let desktop = desktop(&address, addresses.next().await.unwrap()).await;

            let (revision, layout) = desktop.layout(ROOT, -1).await;
            assert_eq!(
                describe(layout),
                r#"
0 children-display="submenu" enabled=true label=""
  6 children-display="submenu" enabled=true label="File"
    1 enabled=true label="Open snake__case" shortcut=[["Control", "O"]]
    2 type="separator"
    4 children-display="submenu" enabled=true label="More"
      3 enabled=true label="Save" shortcut=[["Control", "K"], ["Control", "Shift", "PgUp"]]
    5 enabled=false label="Hidden"
  8 children-display="submenu" enabled=true label="View"
    7 enabled=true label="Wrap"
"#
                .trim_start()
            );
            window.focused();
            desktop.send(1, "clicked").await;
            assert_eq!(
                actions.next().await,
                Some((Open.name(), Some(window.handle)))
            );
            assert_eq!(menu.target(), None);

            // The menus are replaced while the desktop still shows the old ones.
            let mut layout_updates = desktop.signals("LayoutUpdated").await;
            menu.install(&menus(true), &keymap());
            let update = layout_updates.next().await.unwrap();
            let update: (u32, i32) = update.body().deserialize().unwrap();
            assert_eq!(update, (revision + 1, ROOT));
            desktop.send(1, "clicked").await;
            // This one is disabled, and the last one can be run.
            desktop.send(13, "clicked").await;
            desktop.send(15, "clicked").await;
            assert_eq!(
                actions.next().await,
                Some((Wrap.name(), Some(window.handle)))
            );
            assert_eq!(
                describe(desktop.layout(16, 1).await.1),
                r#"
16 children-display="submenu" enabled=true label="View"
  15 enabled=true label="Wrap" toggle-state=1 toggle-type="checkmark"
"#
                .trim_start()
            );
        });
    }

    #[test]
    fn groups_report_unknown_items() {
        run(|menu, address| async move {
            let (_window, mut addresses) = add_window(&menu, 1, None);
            menu.install(&menus(false), &keymap());
            let desktop = desktop(&address, addresses.next().await.unwrap()).await;
            let proxy = &desktop.0;

            let events = [1, 100]
                .map(|id| (id, "hovered", Variant::from(0i32), 0u32))
                .to_vec();
            let unknown: Vec<i32> = proxy.call("EventGroup", &(events,)).await.unwrap();
            assert_eq!(unknown, [100]);
            let ids = vec![FILE, 100];
            let shown: (Vec<i32>, Vec<i32>) =
                proxy.call("AboutToShowGroup", &(&ids,)).await.unwrap();
            assert_eq!(shown, (vec![], vec![100]));
            let request = (&ids, vec!["label", "type"]);
            let properties: Vec<(i32, OwnedProperties)> =
                proxy.call("GetGroupProperties", &request).await.unwrap();
            let properties = properties.into_iter();
            let properties: String = properties
                .map(|(id, it)| describe((id, it, vec![])))
                .collect();
            assert_eq!(properties, "6 label=\"File\"\n");
            let label: OwnedVariant = proxy.call("GetProperty", &(FILE, "label")).await.unwrap();
            assert_eq!(*label, Variant::from("File"));
            for (id, name) in [(FILE, "shortcut"), (100, "label")] {
                let result = proxy
                    .call::<_, _, OwnedVariant>("GetProperty", &(id, name))
                    .await;
                assert!(result.is_err(), "{name} of {id}");
            }
        });
    }

    #[test]
    fn opening_a_menu_updates_its_items() {
        run(|menu, address| async move {
            let is_available = Rc::new(Cell::new(true));
            menu.on_validate(Box::new({
                let is_available = is_available.clone();
                move |action| {
                    let binding = KeyBinding::new("ctrl-shift-o", Open, None);
                    Some(MenuCommandState {
                        enabled: is_available.get(),
                        binding: (is_available.get() && action.partial_eq(&Open))
                            .then_some(binding),
                    })
                }
            }));
            let opened = Rc::new(Cell::new(0));
            menu.on_will_open(Box::new({
                let opened = opened.clone();
                move || opened.set(opened.get() + 1)
            }));
            let (_window, mut addresses) = add_window(&menu, 1, None);
            menu.install(&menus(false), &keymap());
            let desktop = desktop(&address, addresses.next().await.unwrap()).await;
            let mut updates = desktop.signals("ItemsPropertiesUpdated").await;

            // The disabled item stays as it is, and so does the item of the submenu.
            for (is_handled, expected) in [
                (true, "1 shortcut=[[\"Control\", \"Shift\", \"O\"]]\n"),
                (false, "1 enabled=false\n1 -shortcut\n"),
            ] {
                is_available.set(is_handled);
                assert!(!desktop.about_to_show(FILE).await);
                let update = updates.next().await.unwrap();
                assert_eq!(describe_update(&update), expected);
            }
            // Nothing changed since.
            desktop.about_to_show(FILE).await;
            assert!(updates.next().now_or_never().is_none());

            desktop.send(FILE, "opened").await;
            desktop.about_to_show(ROOT).await;
            assert_eq!(opened.get(), 1);
        });
    }

    #[test]
    fn windows_only_have_menus_while_there_are_some() {
        run(|menu, address| async move {
            let (calls, mut registered) = mpsc::unbounded();
            let (window, mut addresses) = add_window(&menu, 1, Some(10));
            let (_other_window, _) = add_window(&menu, 2, Some(20));
            menu.install(&menus(false), &keymap());
            let published = addresses.next().await.unwrap();
            assert!(published.is_some());

            // The desktop's registrar starts after the app.
            let registrar = connect(&address).await;
            let server = registrar.object_server();
            server.at(REGISTRAR_PATH, Registrar(calls)).await.unwrap();
            registrar.request_name(REGISTRAR_NAME).await.unwrap();
            let mut calls = [registered.next().await, registered.next().await];
            calls.sort();
            assert_eq!(calls, [Some(("register", 10)), Some(("register", 20))]);

            menu.install(&[], &keymap());
            assert_eq!(addresses.next().await, Some(None));
            let mut calls = [registered.next().await, registered.next().await];
            calls.sort();
            assert_eq!(calls, [Some(("unregister", 10)), Some(("unregister", 20))]);

            menu.install(&menus(false), &keymap());
            assert_eq!(addresses.next().await, Some(published));
            let mut calls = [registered.next().await, registered.next().await];
            calls.sort();
            assert_eq!(calls, [Some(("register", 10)), Some(("register", 20))]);

            drop(window);
            assert_eq!(registered.next().await, Some(("unregister", 10)));
            assert_eq!(addresses.next().await, None);
        });
    }
}
