#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod auth;
mod history;
mod icon;
mod menu;
mod platform;
mod preview;
mod privacy;
mod render;
#[cfg(target_os = "macos")]
mod screen;
mod theme;
mod ui;
mod worker;

use anyhow::{Context, Result};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use history::{Entry, Settings};
use render::Renderer;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, mpsc::Sender},
    thread::JoinHandle,
    time::Instant,
};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent, menu::MenuEvent,
};
use ui::{Action, Popup};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::WindowId,
};
use worker::Command;

enum Event {
    #[cfg(target_os = "macos")]
    Screen(screen::Message),
    #[cfg(target_os = "macos")]
    Verified(Result<()>),
    Open(bool),
    Repaint(Instant),
    Rows(Vec<Arc<Entry>>),
    Preview(i64, Option<egui::ColorImage>),
    ImageAction(i64, &'static str),
    Warning(String),
    Restored(Option<platform::Receipt>),
    MemoryOnly,
    Authenticated(u64, Option<auth::Grant>),
    Revealed(u64, i64, Option<zeroize::Zeroizing<String>>),
    Previews,
    Menu(MenuEvent),
}

/// Screen capture is available on this system.
pub const CAPTURE: bool = cfg!(target_os = "macos");

fn shortcut_label(i: usize) -> &'static str {
    if cfg!(target_os = "macos") {
        ["Ctrl + Maj + Cmd + V", "Ctrl + Option + V", "Maj + Cmd + Y"][i.min(2)]
    } else {
        ["Ctrl + Alt + Maj + V", "Ctrl + Alt + V", "Ctrl + Maj + Y"][i.min(2)]
    }
}
fn shortcut(i: usize) -> HotKey {
    let primary = if cfg!(target_os = "macos") {
        Modifiers::SUPER
    } else {
        Modifiers::ALT
    };
    let (mods, code) = match i {
        1 => (Modifiers::CONTROL | Modifiers::ALT, Code::KeyV),
        2 => (
            Modifiers::SHIFT
                | if cfg!(target_os = "macos") {
                    Modifiers::SUPER
                } else {
                    Modifiers::CONTROL
                },
            Code::KeyY,
        ),
        _ => (Modifiers::CONTROL | Modifiers::SHIFT | primary, Code::KeyV),
    };
    HotKey::new(Some(mods), code)
}

fn tray_icon(menu: &tray_icon::menu::Menu) -> Result<TrayIcon> {
    let icon = icon::tray()?;
    let builder = TrayIconBuilder::new()
        .with_tooltip("CyberCopy")
        .with_menu(Box::new(menu.clone()))
        // Left click opens the history panel, right click the menu.
        .with_menu_on_left_click(false);
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon);
    Ok(builder.build()?)
}

#[derive(Default, PartialEq)]
enum RestoreState {
    #[default]
    Idle,
    Waiting,
    Cancelled,
}

struct CyberCopy {
    proxy: EventLoopProxy<Event>,
    renderer: Option<Renderer>,
    tray: Option<TrayIcon>,
    menu: menu::TrayMenu,
    hotkeys: Option<GlobalHotKeyManager>,
    registered: Option<HotKey>,
    worker: Option<(Sender<Command>, JoinHandle<()>)>,
    dir: Option<PathBuf>,
    settings: Settings,
    popup: Popup,
    #[cfg(target_os = "macos")]
    screen: screen::Session,
    visible: bool,
    focused: bool,
    restoring: RestoreState,
    prompt: Option<auth::Prompt>,
    pending_grant: Option<auth::Grant>,
    serial: u64,
    #[cfg(target_os = "macos")]
    paste: platform::paste::Paste,
    next_frame: Option<Instant>,
    failed: Option<anyhow::Error>,
    /// A file dialog is open: losing focus must not hide the popup.
    dialog: bool,
    /// Where the popup was before a screen capture, to reopen it there.
    #[cfg(target_os = "macos")]
    screen_origin: Option<(f64, f64)>,
}
impl CyberCopy {
    fn start(&mut self, el: &ActiveEventLoop) -> Result<()> {
        let renderer = Renderer::new(el)?;
        let p = self.proxy.clone();
        renderer
            .gui
            .egui_ctx
            .set_request_repaint_callback(move |info| {
                if let Some(t) = Instant::now().checked_add(info.delay) {
                    let _ = p.send_event(Event::Repaint(t));
                }
            });
        self.renderer = Some(renderer);
        let p = self.proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                let _ = p.send_event(Event::Open(true));
            }
        }));
        let p = self.proxy.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            let _ = p.send_event(Event::Menu(e));
        })));
        self.tray = Some(tray_icon(&self.menu.menu)?);
        let p = self.proxy.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state == HotKeyState::Pressed {
                #[cfg(target_os = "macos")]
                if e.id == screen::shortcut().id() {
                    let _ = p.send_event(Event::Screen(screen::Message::Begin));
                    return;
                }
                let _ = p.send_event(Event::Open(false));
            }
        }));
        self.hotkeys = GlobalHotKeyManager::new().ok();
        self.bind();
        #[cfg(target_os = "macos")]
        if !self.popup.demo
            && !self
                .hotkeys
                .as_ref()
                .is_some_and(|mgr| mgr.register(screen::shortcut()).is_ok())
        {
            self.popup.warning =
                Some("Raccourci de capture indisponible. Utilise le bouton appareil photo.".into());
        }
        if self.settings.enabled {
            self.start_worker();
        }
        if !self.settings.enabled
            || self.popup.demo
            || self.popup.warning.is_some()
            || std::env::args().any(|a| a == "--show")
        {
            self.open(false);
        }
        Ok(())
    }
    fn start_worker(&mut self) {
        self.worker = Some(worker::start(
            self.dir.clone(),
            self.settings.clone(),
            self.proxy.clone(),
        ));
    }
    fn bind(&mut self) -> bool {
        let hk = shortcut(self.settings.shortcut);
        if let Some(mgr) = &self.hotkeys
            && mgr.register(hk).is_ok()
        {
            if let Some(old) = self.registered.replace(hk) {
                let _ = mgr.unregister(old);
            }
            true
        } else {
            self.popup.warning =
                Some("Raccourci indisponible. Choisis-en un autre dans les réglages.".into());
            false
        }
    }
    fn open(&mut self, from_tray: bool) {
        if let Some(r) = &self.renderer {
            self.visible = true;
            self.focused = false;
            self.popup.reset();
            #[cfg(target_os = "macos")]
            {
                self.paste.remember(self.popup.demo);
                self.popup.needs_permission = self.paste.needs_permission();
            }
            #[cfg(target_os = "macos")]
            platform::show_at(&r.window, from_tray, self.screen_origin.take());
            #[cfg(not(target_os = "macos"))]
            platform::show(
                &r.window,
                self.tray
                    .as_ref()
                    .and_then(TrayIcon::rect)
                    .filter(|_| from_tray),
            );
            r.window.request_redraw();
        }
    }
    fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            self.serial = self.serial.wrapping_add(1);
            self.prompt = None;
            self.pending_grant = None;
            self.renderer
                .as_ref()
                .unwrap()
                .window
                .set_window_level(winit::window::WindowLevel::AlwaysOnTop);
            if self.restoring == RestoreState::Waiting {
                self.restoring = RestoreState::Cancelled;
            }
            self.next_frame = None;
            let renderer = self.renderer.as_mut().unwrap();
            if self.popup.is_revealing() {
                // Replace the last presented frame before AppKit can reuse it on reopen.
                renderer.draw(|ctx| {
                    egui::CentralPanel::default().show(ctx, |_| {});
                });
            }
            platform::hide(&renderer.window);
            self.popup.reset();
        }
    }
    fn send(&mut self, cmd: Command) {
        if let Some((tx, _)) = &self.worker
            && tx.send(cmd).is_err()
        {
            self.popup.warning = Some("Capture arrêtée. Relance CyberCopy.".into());
        }
    }
    fn login(&mut self, on: bool) {
        if let Err(e) = platform::set_login(on) {
            self.popup.warning = Some(e.to_string());
        }
        self.popup.login = platform::login();
    }
    fn authenticate(&mut self, id: i64, purpose: auth::Purpose) {
        if self.prompt.is_some()
            || self.restoring != RestoreState::Idle
            || !self.settings.show_masked
        {
            return;
        }
        if self.popup.demo {
            self.popup.warning = Some("La démo ne demande jamais ton mot de passe.".into());
            return;
        }
        self.serial = self.serial.wrapping_add(1);
        self.prompt = auth::request(
            self.serial,
            id,
            purpose,
            self.proxy.clone(),
            &self.renderer.as_ref().unwrap().window,
        );
        self.popup.authenticating = self.prompt.is_some();
        if self.prompt.is_none() {
            self.popup.warning =
                Some("Authentification système indisponible. Copie verrouillée.".into());
        } else {
            self.renderer
                .as_ref()
                .unwrap()
                .window
                .set_window_level(winit::window::WindowLevel::Normal);
        }
    }

    fn authenticated(&mut self, serial: u64, grant: Option<auth::Grant>) {
        if !self.visible || self.prompt.as_ref().map(|p| p.serial) != Some(serial) {
            return;
        }
        self.prompt = None;
        let window = &self.renderer.as_ref().unwrap().window;
        window.set_window_level(winit::window::WindowLevel::AlwaysOnTop);
        window.focus_window();
        self.pending_grant = grant;
        if self.pending_grant.is_none() {
            self.popup.authenticating = false;
            self.popup.warning =
                Some("Authentification annulée ou refusée. Copie verrouillée.".into());
        }
    }

    /// Runs a file dialog without the popup hiding itself or covering it.
    fn dialog<T>(&mut self, run: impl FnOnce() -> T) -> T {
        let window = &self.renderer.as_ref().unwrap().window;
        window.set_window_level(winit::window::WindowLevel::Normal);
        self.dialog = true;
        let result = run();
        self.dialog = false;
        let window = &self.renderer.as_ref().unwrap().window;
        window.set_window_level(winit::window::WindowLevel::AlwaysOnTop);
        self.focused = false;
        window.focus_window();
        window.request_redraw();
        result
    }

    fn import_theme(&mut self) {
        let Some(path) = self.dialog(|| {
            rfd::FileDialog::new()
                .set_title("Importer un thème")
                .add_filter("Thème CyberCopy", &["json"])
                .pick_file()
        }) else {
            return;
        };
        match fs::read(&path)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| theme::Theme::import(&bytes))
        {
            Ok(mut imported) => {
                if theme::is_builtin(&imported.name) {
                    imported.name.push_str(" (importé)");
                }
                self.settings.themes.retain(|t| t.name != imported.name);
                self.settings.theme = Some(imported.name.clone());
                self.settings.dark = None;
                self.settings.themes.push(imported);
                self.save_settings();
            }
            Err(e) => self.popup.warning = Some(format!("Thème illisible : {e}")),
        }
    }

    fn export_theme(&mut self, theme: theme::Theme) {
        let name = format!("{}.json", theme.name);
        let Some(path) = self.dialog(|| {
            rfd::FileDialog::new()
                .set_title("Exporter le thème")
                .set_file_name(&name)
                .add_filter("Thème CyberCopy", &["json"])
                .save_file()
        }) else {
            return;
        };
        if fs::write(path, theme.export()).is_err() {
            self.popup.warning = Some("Impossible d’enregistrer le thème.".into());
        }
    }

    fn save_settings(&mut self) {
        if let Some(dir) = &self.dir {
            let tmp = dir.join("settings.tmp");
            if fs::write(&tmp, serde_json::to_vec_pretty(&self.settings).unwrap())
                .and_then(|_| fs::rename(tmp, dir.join("settings.json")))
                .is_err()
            {
                self.popup.warning = Some("Impossible d’enregistrer les réglages.".into());
            }
        }
        self.send(Command::Configure(self.settings.clone()));
    }
    fn draw(&mut self, el: &ActiveEventLoop) {
        #[cfg(target_os = "macos")]
        if self.screen.busy() {
            self.draw_screen();
            return;
        }
        // The system sheet may release focus after its reply arrives. Wait for
        // our own window to be key before asking the worker for a secret.
        let focused = self.renderer.as_ref().unwrap().window.has_focus();
        if self.popup.is_revealing() && !focused {
            self.hide();
            return;
        }
        if let Some(grant) = &self.pending_grant {
            if !grant.valid()
                || !self.settings.show_masked
                || !self
                    .popup
                    .entries
                    .iter()
                    .any(|e| e.id == grant.id() && e.secret.is_some())
            {
                self.hide();
                return;
            }
            if focused {
                let grant = self.pending_grant.take().unwrap();
                if grant.purpose() == auth::Purpose::Paste {
                    self.restoring = RestoreState::Waiting;
                }
                self.send(Command::Authorized(self.serial, grant));
            }
        }
        let before = self.settings.clone();
        let mut action = None;
        self.renderer.as_mut().unwrap().draw(|ctx| {
            if let Some(a) = self.popup.draw(ctx, &mut self.settings) {
                action = Some(a);
            }
        });
        if self.settings.shortcut != before.shortcut && !self.bind() {
            self.settings.shortcut = before.shortcut;
        }
        if self.settings != before {
            if !before.recognize_secrets && self.settings.recognize_secrets {
                self.popup.rows(vec![]);
            }
            self.save_settings();
        }
        match action {
            #[cfg(target_os = "macos")]
            Some(Action::Screen) => self.screen_event(screen::Message::Begin),
            Some(Action::Hide) => self.hide(),
            Some(Action::Quit) => el.exit(),
            Some(Action::Authenticate(id, purpose)) => self.authenticate(id, purpose),
            Some(Action::Send(cmd @ Command::Restore(_))) => {
                if self.restoring == RestoreState::Idle {
                    self.restoring = RestoreState::Waiting;
                    self.send(cmd);
                }
            }
            Some(Action::Send(cmd)) => self.send(cmd),
            Some(Action::Login(on)) => self.login(on),
            Some(Action::Permission(kind)) => {
                // Hide first: the system prompt must not open behind the popup.
                self.hide();
                platform::open_privacy(kind);
            }
            Some(Action::Relaunch) => {
                if platform::relaunch() {
                    el.exit();
                } else {
                    self.popup.warning = Some("Relance CyberCopy manuellement.".into());
                }
            }
            Some(Action::ImportTheme) => self.import_theme(),
            Some(Action::ExportTheme(theme)) => self.export_theme(theme),
            Some(Action::Start) => {
                self.start_worker();
                if self.popup.login == Some(true) && platform::login() != Some(true) {
                    self.login(true);
                }
            }
            None => {}
        }
    }
}
impl ApplicationHandler<Event> for CyberCopy {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.renderer.is_none()
            && let Err(e) = self.start(el)
        {
            self.failed = Some(e);
            el.exit();
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(r) = &mut self.renderer else { return };
        let response = r.gui.on_window_event(&r.window, &e);
        if self.visible && response.repaint {
            r.window.request_redraw();
        }
        match e {
            #[cfg(target_os = "macos")]
            WindowEvent::CloseRequested if self.screen.busy() => self.stop_screen(false),
            WindowEvent::CloseRequested => self.hide(),
            WindowEvent::Focused(focus) if self.visible => {
                #[cfg(target_os = "macos")]
                if self.screen.busy() {
                    if matches!(self.screen, screen::Session::Edit(..))
                        && self.focused
                        && !focus
                        && !r.window.has_focus()
                    {
                        self.stop_screen(false);
                    } else if focus {
                        self.focused = true;
                    }
                    return;
                }
                // winit may report an initial loss of focus before the window becomes key.
                if focus {
                    self.focused = true;
                } else if self.focused
                    && self.prompt.is_none()
                    && !self.dialog
                    && !r.window.has_focus()
                {
                    self.hide();
                }
            }
            WindowEvent::Resized(_) => r.resize(),
            WindowEvent::RedrawRequested if self.visible => self.draw(el),
            _ => {}
        }
    }
    fn user_event(&mut self, el: &ActiveEventLoop, event: Event) {
        match event {
            #[cfg(target_os = "macos")]
            Event::Screen(msg) => self.screen_event(msg),
            #[cfg(target_os = "macos")]
            Event::Open(_) if self.screen.busy() => self.stop_screen(true),
            Event::Open(tray) => {
                if self.visible {
                    self.hide()
                } else {
                    self.open(tray)
                }
            }
            Event::Authenticated(serial, grant) => self.authenticated(serial, grant),
            Event::Revealed(serial, id, text) => {
                if self.visible && serial == self.serial && self.popup.authenticating {
                    self.popup.authenticating = false;
                    if let Some(text) = text.filter(|_| self.settings.show_masked) {
                        self.popup.reveal(id, text);
                    } else {
                        self.popup.warning = Some("Impossible d’afficher cette copie.".into());
                    }
                }
            }
            Event::Restored(result) => {
                if std::mem::take(&mut self.restoring) != RestoreState::Waiting {
                    return;
                }
                self.popup.authenticating = false;
                if let Some(_receipt) = result {
                    #[cfg(target_os = "macos")]
                    let focused = self.renderer.as_ref().is_some_and(|r| r.window.has_focus());
                    #[cfg(target_os = "macos")]
                    if focused && !self.popup.demo && self.settings.direct_paste {
                        self.paste.return_focus();
                    }
                    self.hide();
                    #[cfg(target_os = "macos")]
                    if focused
                        && !self.popup.demo
                        && self.settings.direct_paste
                        && let Err(msg) = self.paste.begin(_receipt)
                    {
                        self.popup.warning = Some(msg.into());
                    }
                } else {
                    self.popup.warning = Some("Impossible de restaurer cette copie.".into());
                }
            }
            Event::Preview(id, image) => {
                let ctx = &self.renderer.as_ref().unwrap().gui.egui_ctx;
                self.popup.receive_preview(ctx, id, image);
            }
            Event::ImageAction(id, msg) => self.popup.image_status(id, msg),
            Event::Warning(msg) => self.popup.warning = Some(msg),
            Event::MemoryOnly => self.popup.memory = true,
            Event::Rows(rows) => {
                if self.menu.update(&rows)
                    && let Some(tray) = &self.tray
                {
                    tray.set_menu(Some(Box::new(self.menu.menu.clone())));
                }
                self.popup.rows(rows);
                #[cfg(target_os = "macos")]
                if self.popup.demo && std::env::args().any(|a| a == "--verify-stream") {
                    screen::verify(&self.renderer.as_ref().unwrap().window, self.proxy.clone());
                    return;
                }
                if self.popup.demo && std::env::args().any(|a| a == "--previews") {
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        // Exercise the same hide and reopen paths as the tray and shortcut.
                        for event in [Event::Open(false), Event::Open(true)] {
                            std::thread::sleep(std::time::Duration::from_millis(350));
                            let _ = proxy.send_event(event);
                        }
                        std::thread::sleep(std::time::Duration::from_millis(450));
                        let _ = proxy.send_event(Event::Previews);
                    });
                }
            }
            #[cfg(target_os = "macos")]
            Event::Verified(result) => {
                self.failed = result.err();
                el.exit();
            }
            Event::Previews => {
                let renderer = self.renderer.as_mut().unwrap();
                eprintln!(
                    "focus={} visible={} shortcut={} tray={}",
                    renderer.window.has_focus(),
                    self.visible,
                    self.registered.is_some(),
                    self.tray.as_ref().and_then(TrayIcon::rect).is_some()
                );
                if let Err(e) = renderer.previews(&mut self.popup).and_then(|_| {
                    #[cfg(target_os = "macos")]
                    screen::previews(renderer)?;
                    icon::artwork(2).save("target/previews/tray.png")?;
                    Ok(())
                }) {
                    self.failed = Some(e);
                }
                el.exit();
            }
            Event::Menu(e) => match self.menu.choice(&e) {
                Some(menu::Choice::Restore(id)) => {
                    if self.restoring == RestoreState::Idle {
                        self.restoring = RestoreState::Waiting;
                        self.send(Command::Restore(id));
                    }
                }
                Some(menu::Choice::Open) => {
                    if !self.visible {
                        self.open(false);
                    }
                }
                #[cfg(target_os = "macos")]
                Some(menu::Choice::Capture) => {
                    self.hide();
                    self.screen_event(screen::Message::Begin);
                }
                #[cfg(not(target_os = "macos"))]
                Some(menu::Choice::Capture) => {}
                Some(menu::Choice::Quit) => el.exit(),
                None => {}
            },
            Event::Repaint(at) => {
                if self.visible {
                    self.next_frame = Some(self.next_frame.map_or(at, |n| n.min(at)));
                }
                return;
            }
        }
        if self.visible
            && let Some(r) = &self.renderer
        {
            r.window.request_redraw();
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        #[cfg(target_os = "macos")]
        if !self.visible {
            match self.paste.tick() {
                Ok(Some(t)) => {
                    el.set_control_flow(ControlFlow::WaitUntil(t));
                    return;
                }
                Err(msg) => self.popup.warning = Some(msg.into()),
                Ok(None) => {}
            }
        }
        if self.visible
            && let Some(t) = self.next_frame
        {
            if t > Instant::now() {
                el.set_control_flow(ControlFlow::WaitUntil(t));
                return;
            }
            self.next_frame = None;
            self.renderer.as_ref().unwrap().window.request_redraw();
        }
        el.set_control_flow(ControlFlow::Wait);
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some((tx, worker)) = self.worker.take() {
            let _ = tx.send(Command::Stop);
            let _ = worker.join();
        }
        self.tray.take();
        self.renderer.take();
    }
}

fn main() -> Result<()> {
    let demo = std::env::args().any(|a| a == "--demo");
    let mut settings = Settings::default();
    let mut dir = None;
    let mut _lock = None;
    if demo {
        settings.enabled = true;
    } else {
        let path = dirs::data_local_dir()
            .context("Dossier d’application introuvable")?
            .join("CyberCopy");
        fs::create_dir_all(&path)?;
        let lock = fs::File::create(path.join("instance.lock"))?;
        if let Err(e) = lock.try_lock() {
            match e {
                fs::TryLockError::WouldBlock => return Ok(()),
                fs::TryLockError::Error(err) => return Err(err.into()),
            }
        }
        _lock = Some(lock);
        let file = path.join("settings.json");
        if file.exists() {
            settings = serde_json::from_slice(&fs::read(file)?)?;
        }
        dir = Some(path);
    }
    let mut builder = EventLoop::<Event>::with_user_event();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_default_menu(false)
            .with_activate_ignoring_other_apps(false);
    }
    let event_loop = builder.build()?;
    let mut popup = Popup::default();
    popup.memory = !cfg!(target_os = "macos");
    popup.demo = demo;
    if !demo {
        popup.login = platform::login().map(|on| on || !settings.enabled);
    }
    let mut app = CyberCopy {
        proxy: event_loop.create_proxy(),
        renderer: None,
        tray: None,
        menu: menu::TrayMenu::new(),
        hotkeys: None,
        registered: None,
        worker: None,
        settings,
        dir,
        popup,
        #[cfg(target_os = "macos")]
        screen: Default::default(),
        visible: false,
        focused: false,
        restoring: RestoreState::Idle,
        prompt: None,
        pending_grant: None,
        serial: 0,
        #[cfg(target_os = "macos")]
        paste: Default::default(),
        next_frame: None,
        failed: None,
        dialog: false,
        #[cfg(target_os = "macos")]
        screen_origin: None,
    };
    event_loop.run_app(&mut app)?;
    if let Some(e) = app.failed {
        return Err(e);
    }
    Ok(())
}
