//! The quick menu of a player without a keyboard: pressing the radial menu's opener and letting go without aiming at
//! a slot opens commands to pick rather than type, and the keys mods registered. It is drawn and steered as a dialog
//! (`dialogs.rs`), but one of the game's own: its commands run unasked, and its clicks never reach the server.
use super::Game;
use horizon_client::dialog::{
    Action, AfterAction, Body, Button, Click, Control, Dialog, Input, Kind,
};
use horizon_client::lang;
use horizon_client::text::Text;
use horizon_core::nbt::Tag;
use winit::keyboard::KeyCode;

/// Whether the opener opens it: on a console, whose players mostly have no keyboard.
pub(super) const OFFERED: bool = cfg!(target_vendor = "ps5");

const PAGE: &str = "page";
const TYPE_COMMAND: &str = "type_command";
const TAP_KEY: &str = "tap_key";
const HOLD_KEY: &str = "hold_key";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Main,
    Mode,
    Teleport,
    Coordinates,
    Time,
    Weather,
    Difficulty,
    ModKeys,
}

impl Page {
    const ALL: [Self; 8] = [
        Self::Main,
        Self::Mode,
        Self::Teleport,
        Self::Coordinates,
        Self::Time,
        Self::Weather,
        Self::Difficulty,
        Self::ModKeys,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Main => "horizon.quick_menu",
            Self::Mode => "horizon.quick_menu.mode",
            Self::Teleport => "horizon.quick_menu.teleport",
            Self::Coordinates => "horizon.quick_menu.coordinates",
            Self::Time => "horizon.quick_menu.time",
            Self::Weather => "horizon.quick_menu.weather",
            Self::Difficulty => "options.difficulty",
            Self::ModKeys => "horizon.quick_menu.mod_keys",
        }
    }

    fn open(self) -> Action {
        let at = Self::ALL.iter().position(|page| *page == self);
        custom(PAGE, Some(Tag::Int(at.unwrap_or(0) as i32)))
    }
}

/// What the pages are made from.
#[derive(Default)]
struct View {
    /// The player may run the commands.
    commands: bool,
    /// The dimension has a ceiling, as the Nether.
    ceiling: bool,
    /// The block the player is in.
    at: [i32; 3],
    /// The others online.
    players: Vec<String>,
    /// Each mod key's owner, id and label.
    keys: Vec<(String, String, String)>,
}

fn custom(id: &str, payload: Option<Tag>) -> Action {
    Action::Static(Click::Custom {
        id: id.to_owned(),
        payload,
    })
}

fn button(label: Text, action: Option<Action>) -> Button {
    Button {
        label,
        tooltip: None,
        width: 150,
        action,
    }
}

fn command(label: &str, command: &str) -> Button {
    let run = Action::Static(Click::RunCommand(command.to_owned()));
    button(Text::translate(label, &[]), Some(run))
}

fn message(key: &str) -> Body {
    Body::Message {
        contents: Text::translate(key, &[]),
        width: 300,
    }
}

fn dialog(page: Page, view: &View) -> Dialog {
    let to = |page: Page| button(Text::translate(page.title(), &[]), Some(page.open()));
    let (mut body, mut inputs) = (Vec::new(), Vec::new());
    let mut back = Some(Page::Main);
    let actions = match page {
        Page::Main => {
            back = None;
            let mut actions = Vec::new();
            if view.commands {
                actions.extend(
                    [
                        Page::Mode,
                        Page::Teleport,
                        Page::Time,
                        Page::Weather,
                        Page::Difficulty,
                    ]
                    .map(to),
                );
            } else {
                body.push(message("horizon.quick_menu.no_commands"));
            }
            if !view.keys.is_empty() {
                actions.push(to(Page::ModKeys));
            }
            actions.push(button(
                Text::translate("horizon.quick_menu.type", &[]),
                Some(custom(TYPE_COMMAND, None)),
            ));
            actions
        }
        Page::Mode => ["survival", "creative", "adventure", "spectator"]
            .map(|mode| command(&format!("gameMode.{mode}"), &format!("gamemode {mode}")))
            .into(),
        Page::Teleport => {
            // Always onto the ground: no fall and no wall. Under a ceiling that would be on top of it.
            let ground = "positioned over motion_blocking run tp @s ~ ~ ~";
            let mut actions = if view.ceiling {
                Vec::new()
            } else {
                vec![
                    command(
                        "horizon.quick_menu.ahead",
                        &format!("execute positioned ^ ^ ^50 {ground}"),
                    ),
                    command("horizon.quick_menu.surface", &format!("execute {ground}")),
                ]
            };
            actions.push(to(Page::Coordinates));
            actions.extend(view.players.iter().map(|name| {
                let run = Click::RunCommand(format!("tp @s {name}"));
                button(Text::literal(name.clone()), Some(Action::Static(run)))
            }));
            actions
        }
        Page::Coordinates => {
            back = Some(Page::Teleport);
            inputs.extend(
                ["x", "y", "z"]
                    .into_iter()
                    .zip(view.at)
                    .map(|(key, at)| Input {
                        key: key.to_owned(),
                        control: Control::Text {
                            width: 150,
                            label: Text::literal(key.to_uppercase()),
                            label_visible: true,
                            initial: at.to_string(),
                            max_length: 12,
                            multiline: None,
                        },
                    }),
            );
            let go = Action::RunCommand("tp @s $(x) $(y) $(z)".to_owned());
            vec![button(
                Text::translate("horizon.quick_menu.go", &[]),
                Some(go),
            )]
        }
        Page::Time => ["day", "noon", "night", "midnight"]
            .map(|time| {
                let label = format!("horizon.quick_menu.time.{time}");
                command(&label, &format!("time set {time}"))
            })
            .into(),
        Page::Weather => ["clear", "rain", "thunder"]
            .map(|weather| {
                let label = format!("horizon.quick_menu.weather.{weather}");
                command(&label, &format!("weather {weather}"))
            })
            .into(),
        Page::Difficulty => ["peaceful", "easy", "normal", "hard"]
            .map(|level| {
                let label = format!("options.difficulty.{level}");
                command(&label, &format!("difficulty {level}"))
            })
            .into(),
        Page::ModKeys => {
            body.push(message("horizon.quick_menu.mod_keys.about"));
            let press = |(owner, id, label): &(String, String, String), text: &str, job: &str| {
                let key = Tag::List(vec![
                    Tag::String(owner.as_str().into()),
                    Tag::String(id.as_str().into()),
                ]);
                let text = Text::literal(lang::tr(text, &[label]));
                button(text, Some(custom(job, Some(key))))
            };
            view.keys
                .iter()
                .flat_map(|key| {
                    [
                        press(key, "horizon.quick_menu.tap", TAP_KEY),
                        press(key, "horizon.quick_menu.hold", HOLD_KEY),
                    ]
                })
                .collect()
        }
    };
    Dialog {
        kind: Kind::MultiAction {
            actions,
            exit: Some(match back {
                Some(page) => button(Text::translate("gui.back", &[]), Some(page.open())),
                None => button(Text::translate("gui.done", &[]), None),
            }),
            columns: 2,
        },
        title: Text::translate(page.title(), &[]),
        external_title: None,
        can_close_with_escape: true,
        pause: true,
        after_action: AfterAction::Close,
        body,
        inputs,
    }
}

impl Game<'_> {
    pub(super) fn open_quick_menu(&mut self) {
        self.open_quick_page(Page::Main);
    }

    fn open_quick_page(&mut self, page: Page) {
        let own = self.options.player_name();
        let mut players = self.remote_online_names().unwrap_or_default();
        players.retain(|name| *name != own);
        players.sort_unstable();
        let keys = super::mods::collect_key_mappings(
            self.options.execution_role,
            mod_api::__private::key_mappings(),
        );
        let view = View {
            commands: self.gamemaster(),
            ceiling: self.world.shape.has_ceiling,
            at: self.player.as_ref().map_or([0; 3], |player| {
                [player.position.x, player.position.y, player.position.z]
                    .map(|at| at.floor() as i32)
            }),
            players,
            keys: keys
                .iter()
                .map(|(owner, key)| ((*owner).to_owned(), key.id.clone(), lang::get(&key.label)))
                .collect(),
        };
        self.open_own_dialog(dialog(page, &view));
    }

    /// A click in one of its pages, which has closed.
    pub(super) fn quick_menu_click(&mut self, click: Click) {
        match click {
            Click::RunCommand(command) => self.send_command(&command),
            Click::Custom { id, payload } => match (id.as_str(), payload) {
                (PAGE, Some(Tag::Int(at))) => {
                    let page = usize::try_from(at).ok().and_then(|at| Page::ALL.get(at));
                    self.open_quick_page(page.copied().unwrap_or(Page::Main));
                }
                (TYPE_COMMAND, _) => {
                    if let Err(error) = self.key_pressed(KeyCode::Slash, KeyCode::Slash) {
                        log::warn!("Horizon: opening the command line: {error}");
                    }
                }
                (TAP_KEY | HOLD_KEY, Some(Tag::List(key))) => {
                    if let [Tag::String(owner), Tag::String(name)] = key.as_slice() {
                        self.native_input.mappings.press(
                            &owner.to_string_lossy(),
                            &name.to_string_lossy(),
                            id == HOLD_KEY,
                        );
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(page: Page, view: &View) -> usize {
        dialog(page, view).buttons().len()
    }

    #[test]
    fn a_player_who_may_not_run_commands_is_offered_none() {
        let mut view = View::default();
        view.keys
            .push(("zoom".into(), "zoom".into(), "Zoom".into()));
        let shown = dialog(Page::Main, &view);
        // The mod keys, the command line and Done.
        assert_eq!((shown.buttons().len(), shown.body.len()), (3, 1));
        view.commands = true;
        view.keys.clear();
        assert_eq!(labels(Page::Main, &view), 7);
    }

    #[test]
    fn the_coordinates_start_where_the_player_is() {
        let view = View {
            at: [12, -3, 400],
            ..View::default()
        };
        let shown = dialog(Page::Coordinates, &view);
        let values: Vec<_> = shown.inputs.iter().map(|i| i.control.initial()).collect();
        let click = shown.buttons()[0].action.as_ref().unwrap();
        assert_eq!(
            click.click(&shown.inputs, &values),
            Some(Click::RunCommand("tp @s 12 -3 400".into()))
        );
    }
}
