//! The launcher's window on a PlayStation 5 (docs/ps5.md, "Profiles"; `horizon_client::console_launcher`).
//! It opens before the game reads its arguments, and its choice is some of them: the profile's folder and
//! player name. Its window, renderer and event loop are gone before the game makes its own.
#![cfg(target_vendor = "ps5")]
use super::*;
use horizon_assets::resource_source::ResourceSource;
use horizon_client::console_launcher::{
    Goal, Launcher, accounts, ahead,
    game_files::Missing,
    profiles::{self, Profile},
};
use horizon_client::gamepad::Button;
use horizon_client::osk::Output;
use horizon_client::ui_theme::Ui;
use std::ffi::OsString;
use std::path::Path;
use winit::event::MouseButton;

/// The computed tables that come with the title (docs/ps5.md, "Game files").
const TABLES: &str = "/app0/horizon-facts.zip";
/// How often the controllers are read.
const EVERY: Duration = Duration::from_millis(8);

struct Start {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    atlas: HudAtlas,
    launcher: Launcher,
    pads: pad::LauncherPads,
    /// The pointer in physical pixels.
    pointer: (f64, f64),
    chosen: Option<Profile>,
    error: Option<Box<dyn std::error::Error>>,
}

/// The arguments of the profile the player chose, and of the world or server if they chose one. A launcher that can't open doesn't keep the game shut: it
/// starts as its first profile.
pub(crate) fn arguments(given: &[OsString]) -> Vec<OsString> {
    horizon_client::pad_glyph::install();
    let value = |name: &str| {
        let at = given.iter().position(|argument| argument == name)?;
        given.get(at + 1).map(PathBuf::from)
    };
    let (Some(home), Some(resources)) = (value("--home"), value("--resources")) else {
        return Vec::new();
    };
    let chosen = choose(&home, &resources);
    // The game's atlas can be where this one was.
    horizon_client::ui_theme::reset_atlas();
    profiles::share(&home);
    match chosen {
        Ok((profile, goal)) => {
            eprintln!("Profile: {}", profile.folder.display());
            accounts::start(&home, &profile.name);
            horizon_client::console_launcher::wear(&profile);
            let mut arguments: Vec<OsString> = vec![
                "--game-dir".into(),
                profile.folder.into(),
                "--name".into(),
                profile.name.into(),
            ];
            match goal {
                Some(Goal::World(folder)) => {
                    arguments.extend(["--quickPlaySingleplayer".into(), folder.into()]);
                }
                Some(Goal::Server(address)) => {
                    arguments.extend(["--quickPlayMultiplayer".into(), address.into()]);
                }
                None => {}
            }
            arguments
        }
        Err(error) => {
            eprintln!("The launcher did not open: {error}");
            Vec::new()
        }
    }
}

fn choose(home: &Path, resources: &Path) -> Result<(Profile, Option<Goal>)> {
    let all = profiles::list(home).unwrap_or_default();
    let last = profiles::last(home);
    let likely = all.iter().find(|p| Some(&p.name) == last.as_ref());
    let missing = Missing::at(resources, Path::new(TABLES));
    if let Some(profile) = likely.or(all.first())
        && missing.is_none()
    {
        ahead::read(resources.to_path_buf(), profile.folder.clone());
    }
    let source = ResourceSource::directory(resources.to_path_buf());
    let code = profiles::language(home);
    horizon_client::lang::set(horizon_client::lang::Language::load(&[&source], &code));
    let mut start = Start {
        window: None,
        renderer: None,
        atlas: HudAtlas::build(&source)?,
        launcher: Launcher::new(home.to_path_buf(), Some(source))?.without_game(missing),
        pads: pad::LauncherPads::default(),
        pointer: (0.0, 0.0),
        chosen: None,
        error: None,
    };
    EventLoop::new()?.run_app(&mut start)?;
    match (start.chosen.take(), start.error.take()) {
        (Some(profile), _) => Ok((profile, start.launcher.goal().cloned())),
        (None, Some(error)) => Err(error),
        (None, None) => Err("it was closed".into()),
    }
}

impl Start {
    fn size(&self) -> [u32; 2] {
        self.renderer
            .as_ref()
            .map_or([1920, 1080], |r| [r.config.width, r.config.height])
    }

    fn draw(&mut self) {
        let size = self.size();
        let mut batch = HudBatch::new(size, Settings::default().gui_scale_inputs());
        let mut ui = Ui::new(&self.atlas, &mut batch, (0.0, 0.0));
        self.launcher.draw(&mut ui);
        ui.finish();
        pointer_ps5::draw(self.window.as_deref(), &mut batch, &self.atlas);
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        match renderer.render(&loading_frame(&batch)) {
            Ok(true) => return,
            Ok(false) => {}
            Err(e) => eprintln!("The launcher's frame failed: {e}"),
        }
        // As in `no_resources`: a frame not shown took its glyphs with it.
        horizon_client::ui_theme::reset_atlas();
        self.redraw();
    }

    fn redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn press(&mut self, event_loop: &ActiveEventLoop, button: Button) {
        let chosen = self.launcher.button(button);
        self.done(event_loop, chosen);
    }

    fn click(&mut self, event_loop: &ActiveEventLoop) {
        let inputs = Settings::default().gui_scale_inputs();
        let mut batch = HudBatch::new(self.size(), inputs);
        let cursor = Game::gui_metrics(self.size(), inputs).project(self.pointer.into());
        let ui = Ui::new(&self.atlas, &mut batch, cursor.input());
        let chosen = self.launcher.click(&ui);
        ui.finish();
        self.done(event_loop, chosen);
    }

    fn done(&mut self, event_loop: &ActiveEventLoop, chosen: Option<Profile>) {
        if let Some((feel, strength)) = self.launcher.felt() {
            self.pads.feel(feel, strength);
        }
        if chosen.is_some() {
            self.pads.still();
            self.chosen = chosen;
            event_loop.exit();
        }
        self.redraw();
    }

    fn key(&mut self, event_loop: &ActiveEventLoop, event: &winit::event::KeyEvent) {
        let PhysicalKey::Code(code) = event.physical_key else {
            return;
        };
        if self.launcher.typing() {
            let output = match code {
                KeyCode::Enter | KeyCode::NumpadEnter => Output::Done,
                KeyCode::Escape => Output::Close,
                KeyCode::Backspace => Output::Backspace,
                _ => match &event.text {
                    Some(text) => Output::Text(text.to_string()),
                    None => return,
                },
            };
            let chosen = self.launcher.typed(output);
            self.done(event_loop, chosen);
            return;
        }
        let button = match code {
            KeyCode::ArrowUp => Button::DPadUp,
            KeyCode::ArrowDown => Button::DPadDown,
            KeyCode::ArrowLeft => Button::DPadLeft,
            KeyCode::ArrowRight => Button::DPadRight,
            KeyCode::Enter | KeyCode::NumpadEnter => Button::South,
            KeyCode::Escape => Button::East,
            KeyCode::KeyQ => Button::LeftBumper,
            KeyCode::KeyE => Button::RightBumper,
            KeyCode::KeyF => Button::West,
            _ => return,
        };
        self.press(event_loop, button);
    }
}

impl ApplicationHandler for Start {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let made = || -> Result<Renderer> {
            let window = Arc::new(event_loop.create_window(Window::default_attributes())?);
            loading_renderer(
                window.into(),
                false,
                Some(&self.atlas),
                None,
                None,
                Settings::default().horizon.effective_api(),
                false,
                horizon_client::graphics::RayTracingMode::Auto,
            )
        };
        match made() {
            Ok(renderer) => {
                self.window = Some(renderer.surface_window().clone());
                self.renderer = Some(renderer);
                self.redraw();
            }
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = (position.x, position.y);
                self.redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => self.click(event_loop),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(event_loop, &event);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let pressed = self.pads.pressed();
        let glyphs = horizon_client::pad_glyph::Glyphs::of(&Default::default(), self.pads.style());
        if glyphs != std::mem::replace(&mut self.launcher.glyphs, glyphs) {
            self.redraw();
        }
        let (changed, chosen) = self.launcher.tick();
        if changed {
            self.done(event_loop, chosen);
        }
        for button in pressed {
            // Nothing after the choice: the rest is the game's.
            if self.chosen.is_none() {
                self.press(event_loop, button);
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + EVERY));
    }
}
