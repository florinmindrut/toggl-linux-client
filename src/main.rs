#![deny(clippy::all, clippy::pedantic, clippy::nursery)]
#![allow(clippy::unreadable_literal)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::unsafe_derive_deserialize)]
#![allow(clippy::enum_glob_use)]
#![deny(clippy::shadow_unrelated)]
#![deny(clippy::str_to_string)]
#![deny(clippy::unused_trait_names)]
#![deny(clippy::print_stderr)]
#![deny(clippy::print_stdout)]
#![deny(clippy::filter_map_bool_then)]
#![deny(clippy::if_then_some_else_none)]
#![deny(clippy::return_and_then)]

use std::collections::HashSet;
use std::sync::LazyLock;

use clap::{crate_version, Parser as _};
use entities::Preferences;
use iced::futures::StreamExt as _;
use iced::keyboard::key::Named as NamedKey;
use iced::stream::try_channel;
use iced::widget::{
    button, center, column, container, horizontal_rule, row, scrollable, text,
};
use iced::window::settings::PlatformSpecific;
use iced::{keyboard, window, Center, Element, Fill, Task as Command};
use iced_aw::menu;
use iced_fonts::Bootstrap;
use itertools::Itertools as _;
use log::{debug, error, info};
use screens::{LegalInfo, LegalInfoMessage};
use state::{EntryEditAction, EntryEditInfo};
use utils::duration_to_hm;
use widgets::{default_button_text, menu_button, menu_icon};

mod cli;
mod customization;
mod entities;
#[cfg(target_os = "linux")]
mod linux_desktop;
mod run_lock;
mod screens;
mod state;
#[cfg(test)]
mod test;
mod time_entry;
mod updater;
mod utils;
mod widgets;

use crate::cli::CliArgs;
use crate::customization::CustomizationMessage;
use crate::entities::{ExtendedMe, ProjectId, WorkspaceId};
use crate::screens::{
    EditTimeEntry, EditTimeEntryMessage, LoginScreen, LoginScreenMessage,
};
use crate::state::{State, StatePersistenceError};
use crate::time_entry::{TimeEntry, TimeEntryMessage};
use crate::updater::UpdateStep;
use crate::utils::{duration_to_hms, Client, ExactModifiers as _};
use crate::widgets::{
    menu_select_item, menu_text, menu_text_disabled, top_level_menu_text,
    CustomWidget as _, RunningEntry, RunningEntryMessage,
};

pub fn main() -> iced::Result {
    env_logger::init();
    if CliArgs::parse().run().is_some() {
        return Ok(());
    }
    // Check this before launching the UI to prevent a flickering window
    // that will be closed immediately
    match run_lock::ping_other_sync() {
        Ok(run_lock::PingResult::Alive) => {
            log::warn!("Another instance is already running.");
            return Ok(());
        }
        Ok(run_lock::PingResult::Dead) => {
            log::warn!("Found a dead skeleton of a previous instance.");
        }
        Ok(run_lock::PingResult::Hacked) => {
            log::warn!("Check your computer, you might have some strange software around.");
        }
        Ok(run_lock::PingResult::NotFound) => {}
        Err(_) => {
            log::warn!(
                "Failed to ping the existing app for some mysterious reason."
            );
        }
    }
    let settings = iced::Settings {
        default_text_size: 14.into(),
        fonts: vec![
            iced_fonts::BOOTSTRAP_FONT_BYTES.into(),
            iced_fonts::REQUIRED_FONT_BYTES.into(),
        ],
        ..Default::default()
    };

    #[cfg(target_os = "linux")]
    return iced::daemon(
        |app: &App, _| app.title(),
        App::update,
        App::window_view,
    )
    .subscription(App::subscription)
    .theme(|app: &App, _| app.theme())
    .settings(settings)
    .run_with(App::new);

    #[cfg(not(target_os = "linux"))]
    iced::application(App::title, App::update, App::view)
        .subscription(App::subscription)
        .theme(App::theme)
        .settings(settings)
        .window(window_settings())
        .run_with(App::new)
}

fn window_settings() -> window::Settings {
    window::Settings {
        size: (440.0, 640.0).into(),
        platform_specific: platform_specific(),
        exit_on_close_request: !cfg!(target_os = "linux"),
        ..Default::default()
    }
}

#[cfg(target_os = "linux")]
fn platform_specific() -> PlatformSpecific {
    PlatformSpecific {
        application_id: "toggl-tracker".to_owned(),
        ..Default::default()
    }
}

#[cfg(not(target_os = "linux"))]
fn platform_specific() -> PlatformSpecific {
    Default::default()
}

#[derive(Debug, Default)]
struct TemporaryState {
    running_entry_widget: RunningEntry,
    update_step: UpdateStep,
}

#[derive(Debug, Default)]
struct App {
    state: State,
    screen: Screen,
    window_id: Option<window::Id>,
    error: String,
    timer_busy: bool,
    syncing: bool,
    #[cfg(target_os = "linux")]
    tray_available: bool,
}

// There's one instance of this enum at a time, no need to box
#[expect(clippy::large_enum_variant)]
#[derive(Debug, Default)]
enum Screen {
    #[default]
    Loading,
    Unauthed(LoginScreen),
    Loaded(TemporaryState),
    EditEntry(EditTimeEntry),
    Legal(LegalInfo),
}

#[derive(Debug, Clone)]
enum Message {
    Loaded(Result<Box<State>, StatePersistenceError>),
    DataFetched(ExtendedMe),
    FetchFailed(String),
    LoginProxy(LoginScreenMessage),
    TimeEntryProxy(TimeEntryMessage),
    EditTimeEntryProxy(EditTimeEntryMessage),
    RunningEntryProxy(RunningEntryMessage),
    CustomizationProxy(CustomizationMessage),
    LegalProxy(LegalInfoMessage),
    LoadMore,
    LoadedMore(Vec<TimeEntry>),
    Tick,
    Focus,
    #[cfg(target_os = "linux")]
    Desktop(linux_desktop::Event),
    #[cfg(target_os = "linux")]
    CloseRequested(window::Id),
    TimerFinished {
        result: Result<EntryEditInfo, String>,
        clear_draft: bool,
    },
    Quit,
    Reload,
    Logout(String),
    LogoutDone,
    NewProfile,
    Discarded,
    Error(String),
    #[cfg(not(target_os = "linux"))]
    WindowIdReceived(Option<window::Id>),
    SelectWorkspace(WorkspaceId),
    SelectProject(Option<ProjectId>),
    SelectProfile(String),
    KeyPressed(NamedKey, keyboard::Modifiers),
    SetUpdateStep(UpdateStep),
    OpenLegalScreen,
    OptimisticUpdate(EntryEditInfo),
}

static RUNNING_ICON: LazyLock<window::Icon> = LazyLock::new(|| {
    window::icon::from_file_data(include_bytes!("../assets/icon.png"), None)
        .expect("Icon must parse")
});

static DEFAULT_ICON: LazyLock<window::Icon> = LazyLock::new(|| {
    window::icon::from_file_data(
        include_bytes!("../assets/icon-gray.png"),
        None,
    )
    .expect("Icon must parse")
});

impl App {
    pub fn new() -> (Self, Command<Message>) {
        #[allow(unused_mut)]
        let mut app = Self::default();
        #[cfg(target_os = "linux")]
        let open = app.open_window();
        #[cfg(not(target_os = "linux"))]
        let open = iced::window::get_latest().map(Message::WindowIdReceived);
        (
            app,
            Command::batch(vec![
                Command::perform(State::load(), Message::Loaded),
                open,
            ]),
        )
    }

    #[cfg(target_os = "linux")]
    fn open_window(&mut self) -> Command<Message> {
        let (id, task) = window::open(window::Settings {
            icon: Some(self.icon()),
            ..window_settings()
        });
        self.window_id = Some(id);
        task.map(|_| Message::Discarded)
    }

    #[cfg(target_os = "linux")]
    fn hide_window(&mut self) -> Command<Message> {
        self.window_id
            .take()
            .map_or_else(Command::none, window::close)
    }

    #[cfg(target_os = "linux")]
    fn desktop_event(
        &mut self,
        event: linux_desktop::Event,
    ) -> Command<Message> {
        use linux_desktop::Event;
        match event {
            Event::Available(available) => {
                let lost_tray = self.tray_available && !available;
                self.tray_available = available;
                if lost_tray && self.window_id.is_none() {
                    return self.open_window();
                }
            }
            Event::ToggleWindow => {
                return if self.window_id.is_some() {
                    self.hide_window()
                } else {
                    self.open_window()
                };
            }
            Event::ToggleTimer => {
                if !matches!(self.screen, Screen::Loaded(_)) {
                    return self.update(Message::Focus);
                }
                let action =
                    if self.state.current_profile().running_entry.is_some() {
                        RunningEntryMessage::Stop
                    } else {
                        RunningEntryMessage::Create
                    };
                return self.update(Message::RunningEntryProxy(action));
            }
            Event::Quit => return iced::exit(),
        }
        Command::none()
    }

    pub fn title(&self) -> String {
        if self.state.current_profile().running_entry.is_some() {
            "* Toggl Tracker".to_owned()
        } else {
            "Toggl Tracker".to_owned()
        }
    }

    pub fn icon(&self) -> window::Icon {
        if self.state.current_profile().running_entry.is_some() {
            RUNNING_ICON.clone()
        } else {
            DEFAULT_ICON.clone()
        }
    }

    fn update_icon(&self) -> Command<Message> {
        self.window_id.map_or_else(Command::none, |id| {
            window::change_icon(id, self.icon())
        })
    }

    #[expect(clippy::too_many_lines)]
    pub fn update(&mut self, message: Message) -> Command<Message> {
        if self.timer_busy
            && matches!(
                &message,
                Message::TimeEntryProxy(
                    TimeEntryMessage::Edit(_) | TimeEntryMessage::Duplicate(_)
                ) | Message::RunningEntryProxy(
                    RunningEntryMessage::StartEditing(_)
                ) | Message::Reload
                    | Message::SelectWorkspace(_)
                    | Message::SelectProfile(_)
                    | Message::Logout(_)
                    | Message::NewProfile
                    | Message::OpenLegalScreen
            )
        {
            return Command::none();
        }

        match message {
            #[cfg(not(target_os = "linux"))]
            Message::WindowIdReceived(id) => {
                debug!("Setting window id to {id:?}");
                self.window_id = id;
                if let Some(id) = id {
                    return window::change_icon(id, self.icon());
                }
            }
            Message::Focus => {
                if let Some(id) = self.window_id {
                    return window::minimize::<Message>(id, false)
                        .chain(window::gain_focus(id));
                }
                #[cfg(target_os = "linux")]
                return self.open_window();
                #[cfg(not(target_os = "linux"))]
                {
                    log::warn!("Ignored a focus request: no window id yet.");
                    // Retry a bit later
                    return Command::future(async {
                        tokio::time::sleep(std::time::Duration::from_millis(
                            100,
                        ))
                        .await;
                        Message::Focus
                    });
                }
            }
            #[cfg(target_os = "linux")]
            Message::Desktop(event) => return self.desktop_event(event),
            #[cfg(target_os = "linux")]
            Message::CloseRequested(id) => {
                if self.window_id == Some(id) {
                    return if self.tray_available {
                        self.hide_window()
                    } else {
                        iced::exit()
                    };
                }
            }
            Message::Quit => return iced::exit(),
            Message::TimerFinished {
                result,
                clear_draft,
            } => {
                self.timer_busy = false;
                match result {
                    Ok(change) => {
                        if clear_draft {
                            if let Screen::Loaded(state) = &mut self.screen {
                                state.running_entry_widget.clear_draft();
                            }
                        }
                        return self.update(Message::OptimisticUpdate(change));
                    }
                    Err(error) => {
                        #[cfg(target_os = "linux")]
                        if self.window_id.is_none() {
                            self.error = error;
                            return self.open_window();
                        }
                        return self.update(Message::Error(error));
                    }
                }
            }
            Message::DataFetched(context) => {
                self.syncing = false;
                info!("Loaded initial data.");
                if !matches!(&self.screen, Screen::Loaded(_)) {
                    self.screen = Screen::Loaded(TemporaryState::default());
                }
                self.state.update_from_context(context);
                let mut steps = vec![self.save_state(), self.update_icon()];
                if !self.state.current_profile().has_whole_last_week() {
                    steps.push(Command::done(Message::LoadMore));
                }
                return Command::batch(steps);
            }
            Message::Logout(profile) => {
                info!("Logging out...");
                let state = self.state.clone();
                return Command::future(async move {
                    state.remove_profile(&profile).await
                })
                .map(|res| match res {
                    Ok(Some(new_state)) => {
                        Message::Loaded(Ok(new_state.into()))
                    }
                    Ok(None) | Err(_) => Message::LogoutDone,
                });
            }
            Message::LogoutDone | Message::NewProfile => {
                self.screen = Screen::Unauthed(LoginScreen::new());
            }
            Message::FetchFailed(error) => {
                self.syncing = false;
                return self.update(Message::Error(error));
            }
            Message::Error(e) => {
                error!("Received generic error: {e}");
                self.error = e;
                return Command::none();
            }
            Message::KeyPressed(NamedKey::Tab, m) => {
                return if m.is_empty() {
                    iced::widget::focus_next()
                } else if m.shift() && m.is_exact() {
                    iced::widget::focus_previous()
                } else {
                    Command::none()
                }
            }
            Message::OpenLegalScreen => {
                self.screen = Screen::Legal(LegalInfo::new());
            }
            Message::OptimisticUpdate(change) => {
                return if self.state.apply_change(&change).is_err() {
                    Command::done(Message::Reload)
                } else {
                    Command::batch(vec![self.update_icon(), self.save_state()])
                }
            }
            Message::Loaded(Ok(state)) => {
                info!("Loaded state file.");
                if !matches!(self.screen, Screen::Loaded(_)) {
                    self.screen = Screen::Loaded(TemporaryState::default());
                }
                let api_token = state.api_token();
                self.state = *state;
                self.syncing = true;
                return Command::future(Self::load_everything(api_token));
            }
            Message::Loaded(Err(ref e)) => {
                error!("Failed to load state file: {e}");
                self.screen = Screen::Unauthed(LoginScreen::new());
            }
            _ => {}
        }

        match &mut self.screen {
            Screen::Loading => {}
            Screen::Unauthed(screen) => match message {
                Message::LoginProxy(LoginScreenMessage::Completed {
                    email,
                    api_token,
                }) => {
                    info!("Authenticated successfully.");
                    self.screen = Screen::Loading;
                    self.state.ensure_profile(email.clone(), api_token);
                    self.state.select_profile(email);
                    return self.save_state().chain(self.load_entries());
                }
                Message::LoginProxy(msg) => {
                    return screen
                        .update(msg, &self.state)
                        .map(Message::LoginProxy)
                }
                _ => {}
            },
            Screen::Loaded(temp_state) => match message {
                Message::TimeEntryProxy(TimeEntryMessage::Edit(e)) => {
                    self.begin_edit(e);
                }
                Message::TimeEntryProxy(TimeEntryMessage::Duplicate(e)) => {
                    if self.syncing {
                        return Command::none();
                    }
                    self.timer_busy = true;
                    let token = self.state.api_token();
                    return Command::perform(
                        async move {
                            let client = Client::from_api_token(&token);
                            e.duplicate(&client)
                                .await
                                .map(|entry| EntryEditInfo {
                                    action: EntryEditAction::Create,
                                    entry,
                                })
                                .map_err(|error| error.to_string())
                        },
                        |result| Message::TimerFinished {
                            result,
                            clear_draft: false,
                        },
                    );
                }

                Message::RunningEntryProxy(inner) => {
                    return match inner {
                        RunningEntryMessage::StartEditing(entry) => {
                            self.begin_edit(*entry);
                            Command::none()
                        }
                        RunningEntryMessage::Create
                        | RunningEntryMessage::Stop
                            if self.timer_busy || self.syncing =>
                        {
                            Command::none()
                        }
                        RunningEntryMessage::Create
                            if self
                                .state
                                .current_profile()
                                .running_entry
                                .is_some() =>
                        {
                            Command::none()
                        }
                        RunningEntryMessage::Stop
                            if self
                                .state
                                .current_profile()
                                .running_entry
                                .is_none() =>
                        {
                            Command::none()
                        }
                        RunningEntryMessage::Create
                        | RunningEntryMessage::Stop => {
                            self.timer_busy = true;
                            let clear_draft =
                                matches!(inner, RunningEntryMessage::Create);
                            temp_state
                                .running_entry_widget
                                .change_timer(&inner, &self.state)
                                .map(move |result| Message::TimerFinished {
                                    result,
                                    clear_draft,
                                })
                        }
                        RunningEntryMessage::EditDraft(text) => {
                            temp_state.running_entry_widget.set_draft(text);
                            Command::none()
                        }
                    };
                }

                Message::CustomizationProxy(inner) => match inner {
                    CustomizationMessage::Save => {
                        return Command::batch(vec![
                            self.save_state(),
                            self.save_customization(),
                        ]);
                    }
                    other => {
                        return self
                            .state
                            .customization_mut()
                            .update(other)
                            .map(Message::CustomizationProxy);
                    }
                },

                Message::LoadMore => {
                    info!("Loading older entries...");
                    let token = self.state.api_token();
                    let first_start =
                        self.state.current_profile().earliest_entry_time;
                    return Command::future(async move {
                        let client = Client::from_api_token(&token);
                        match TimeEntry::load(first_start, &client).await {
                            Ok(res) => Message::LoadedMore(res),
                            Err(e) => Message::Error(e.to_string()),
                        }
                    });
                }
                Message::LoadedMore(mut entries) => {
                    let already_fetched: HashSet<_> = self
                        .state
                        .current_profile()
                        .time_entries
                        .iter()
                        .map(|e| e.id)
                        .collect();
                    entries.retain(|e| !already_fetched.contains(&e.id));
                    if entries.is_empty() {
                        info!("No older entries found.");
                    } else {
                        info!("Loaded older entries.");
                    }
                    let profile = self.state.current_profile_mut();
                    profile.add_entries(entries.into_iter());
                    let mut steps = vec![self.save_state(), self.update_icon()];
                    if !self.state.current_profile().has_whole_last_week() {
                        steps.push(Command::done(Message::LoadMore));
                    }
                    return Command::batch(steps);
                }
                Message::Reload => {
                    debug!("Syncing with remote...");
                    self.error.clear();
                    *temp_state = TemporaryState::default();
                    return self.load_entries();
                }
                Message::SelectWorkspace(ws_id) => {
                    self.state.current_profile_mut().default_workspace =
                        Some(ws_id);
                    return Command::batch(vec![
                        self.save_state(),
                        self.save_customization(),
                    ])
                    .chain(self.load_entries());
                }
                Message::SelectProject(project_id) => {
                    self.state.current_profile_mut().default_project =
                        project_id;
                    return self.save_state();
                }
                Message::SelectProfile(name) => {
                    self.state.select_profile(name);
                    self.error.clear();
                    return self.save_state().chain(self.update_icon());
                }
                Message::SetUpdateStep(step) => {
                    temp_state.update_step = step;
                    return temp_state
                        .update_step
                        .transition()
                        .map(Message::SetUpdateStep);
                }
                _ => {}
            },
            Screen::EditEntry(screen) => match message {
                Message::EditTimeEntryProxy(
                    EditTimeEntryMessage::Completed(change),
                ) => {
                    self.screen = Screen::Loaded(TemporaryState::default());
                    return Command::done(Message::OptimisticUpdate(change));
                }
                Message::EditTimeEntryProxy(EditTimeEntryMessage::Abort) => {
                    self.screen = Screen::Loaded(TemporaryState::default());
                }
                Message::EditTimeEntryProxy(msg) => {
                    return screen
                        .update(msg, &self.state)
                        .map(Message::EditTimeEntryProxy)
                }
                Message::KeyPressed(key, m) => {
                    return screen
                        .handle_key(key, m)
                        .map_or_else(Command::none, |t| {
                            t.map(Message::EditTimeEntryProxy)
                        })
                }
                _ => {}
            },
            Screen::Legal(screen) => match message {
                Message::LegalProxy(LegalInfoMessage::Close) => {
                    return self.load_entries();
                }
                Message::LegalProxy(msg) => {
                    return screen
                        .update(msg, &self.state)
                        .map(Message::LegalProxy)
                }
                Message::KeyPressed(key, m) => {
                    return screen
                        .handle_key(key, m)
                        .map_or_else(Command::none, |t| {
                            t.map(Message::LegalProxy)
                        })
                }
                _ => {}
            },
        }
        Command::none()
    }

    fn save_state(&self) -> Command<Message> {
        Command::future(self.state.clone().save()).map(|_| Message::Discarded)
    }

    fn save_customization(&self) -> Command<Message> {
        let state = self.state.clone();
        Command::future(async move {
            match state.current_profile().save_customization().await {
                Ok(()) => Message::Discarded,
                Err(e) => Message::Error(e.to_string()),
            }
        })
    }

    fn load_entries(&mut self) -> Command<Message> {
        self.syncing = true;
        Command::future(Self::load_everything(self.state.api_token()))
    }

    fn begin_edit(&mut self, entry: TimeEntry) {
        self.screen = Screen::EditEntry(EditTimeEntry::new(entry, &self.state));
    }

    #[cfg(target_os = "linux")]
    fn window_view(&self, _: window::Id) -> Element<'_, Message> {
        self.view()
    }

    pub fn view(&self) -> Element<'_, Message> {
        match &self.screen {
            Screen::Loading => loading_message(
                &self.error,
                Message::Logout(self.state.active_profile.clone()),
            ),
            Screen::Unauthed(screen) => {
                screen.view(&self.state).map(Message::LoginProxy)
            }
            Screen::Loaded(temp_state) => {
                let content = column(
                    self.state
                        .current_profile()
                        .time_entries
                        .iter()
                        .chunk_by(|e| e.start.date_naive())
                        .into_iter()
                        .map(|(start, tasks)| self.day_group(start, tasks)),
                )
                .push(
                    row![button("Load more")
                        .on_press_maybe(
                            self.state
                                .current_profile()
                                .has_more_entries
                                .then_some(Message::LoadMore)
                        )
                        .style(button::secondary)]
                    .padding([10, 0]),
                );
                let error_repr = if self.error.is_empty() {
                    None
                } else {
                    Some(
                        row![text(&self.error).style(text::danger)]
                            .padding([4, 8]),
                    )
                };

                let total =
                    duration_to_hm(&self.state.current_profile().week_total());
                let header = row![
                    text("Toggl Tracker").size(22),
                    container(text(format!("This week  {total}")).size(13))
                        .align_right(Fill),
                ]
                .align_y(iced::Center)
                .spacing(8);
                #[allow(unused_mut)]
                let mut toolbar = row![self.menu()].align_y(iced::Center);
                #[cfg(target_os = "linux")]
                if self.tray_available {
                    toolbar = toolbar.push(
                        button("Minimize to tray")
                            .style(button::secondary)
                            .on_press(Message::Desktop(
                                linux_desktop::Event::ToggleWindow,
                            )),
                    );
                }
                container(
                    column![header, toolbar]
                        .push(
                            temp_state
                                .running_entry_widget
                                .view(
                                    &self.state,
                                    self.timer_busy || self.syncing,
                                )
                                .map(Message::RunningEntryProxy),
                        )
                        .push_maybe(error_repr)
                        .push(text("Activity").size(16))
                        .push(scrollable(content.spacing(6))),
                )
                .padding(16)
                .center_x(Fill)
                .into()
            }
            Screen::EditEntry(screen) => {
                screen.view(&self.state).map(Message::EditTimeEntryProxy)
            }
            Screen::Legal(screen) => {
                screen.view(&self.state).map(Message::LegalProxy)
            }
        }
    }

    fn menu(&self) -> Element<'_, Message> {
        let profile = self.state.current_profile();
        let selected_ws = profile.default_workspace;
        let ws_menu = menu::Menu::new(
            profile
                .workspaces
                .iter()
                .map(|ws| {
                    menu_select_item(
                        &ws.name.clone(),
                        selected_ws == Some(ws.id),
                        Message::SelectWorkspace(ws.id),
                    )
                })
                .collect(),
        )
        .max_width(200.0);

        let selected_project = profile.default_project;
        let project_menu = menu::Menu::new(
            std::iter::once(menu_select_item(
                &"None",
                selected_project.is_none(),
                Message::SelectProject(None),
            ))
            .chain(profile.projects.iter().map(|p| {
                menu_select_item(
                    &p.name,
                    selected_project == Some(p.id),
                    Message::SelectProject(Some(p.id)),
                )
            }))
            .collect(),
        )
        .max_width(200.0);

        menu::MenuBar::new(vec![
            menu::Item::with_menu(
                top_level_menu_text(&"Info", Message::Discarded),
                menu::Menu::new(vec![
                    menu::Item::new(menu_text(&"Reload", Message::Reload)),
                    #[cfg(target_os = "linux")]
                    menu::Item::new(menu_text(&"Quit", Message::Quit)),
                    menu::Item::with_menu(
                        menu_text(&"Workspaces", Message::Discarded),
                        ws_menu,
                    ),
                    menu::Item::with_menu(
                        menu_text(&"Projects", Message::Discarded),
                        project_menu,
                    ),
                    menu::Item::new(menu_text(
                        &"Legal info",
                        Message::OpenLegalScreen,
                    )),
                    menu::Item::with_menu(
                        menu_text(
                            &format!("Profile: {}", self.state.active_profile),
                            Message::Discarded,
                        ),
                        self.profile_menu(),
                    ),
                    menu::Item::new(
                        menu_text_disabled(&format!(
                            "Version: {}",
                            crate_version!()
                        ))
                        .padding(iced::Padding {
                            left: 4.0,
                            right: 4.0,
                            top: 6.0,
                            bottom: 4.0,
                        }),
                    ),
                    menu::Item::new(
                        if let Screen::Loaded(state) = &self.screen {
                            iced::Element::from(state.update_step.view())
                                .map(Message::SetUpdateStep)
                        } else {
                            unreachable!(
                                "menu is only present at the loaded screen"
                            )
                        },
                    ),
                ])
                .max_width(120.0),
            ),
            self.state
                .customization()
                .view(&Message::CustomizationProxy),
        ])
        .width(iced::Length::Fill)
        .style(|theme: &iced::Theme, status: iced_aw::style::Status| {
            menu::Style {
                path_border: iced::Border {
                    radius: 6.0.into(),
                    ..iced::Border::default()
                },
                ..iced_aw::menu::primary(theme, status)
            }
        })
        .into()
    }

    fn profile_menu(
        &self,
    ) -> menu::Menu<'_, Message, iced::Theme, iced::Renderer> {
        let mut items: Vec<_> = self
            .state
            .profile_names()
            .map(|name| {
                menu::Item::new(
                    row![
                        menu_button(
                            default_button_text(&name),
                            (self.state.active_profile != name)
                                .then(|| Message::SelectProfile(name.clone())),
                        ),
                        menu_icon(Bootstrap::Trash)
                            .style(button::danger)
                            .on_press_with(move || Message::Logout(
                                name.clone()
                            ))
                    ]
                    .spacing(4.0)
                    .align_y(iced::alignment::Vertical::Center),
                )
            })
            .collect();
        items.push(menu::Item::new(
            menu_text(&"Add new profile", Message::NewProfile).padding(
                iced::Padding {
                    left: 4.0,
                    right: 4.0,
                    top: 6.0,
                    bottom: 4.0,
                },
            ),
        ));

        menu::Menu::new(items).max_width(200.0)
    }

    fn day_group<'a>(
        &self,
        start: chrono::NaiveDate,
        tasks: impl Iterator<Item = &'a TimeEntry>,
    ) -> Element<'a, Message> {
        let mut total = 0i64;
        let tasks_rendered: Vec<_> = tasks
            .inspect(|task| total += task.duration)
            .flat_map(|task| {
                vec![
                    task.view(&self.state.current_profile().projects)
                        .map(Message::TimeEntryProxy),
                    horizontal_rule(0.5).into(),
                ]
            })
            .collect();
        column(
            std::iter::once(
                container(
                    row![
                        text(self.state.customization().format_date(start))
                            .size(13),
                        container(
                            text(duration_to_hms(&chrono::Duration::seconds(
                                total
                            )))
                            .size(13)
                        )
                        .align_right(Fill),
                    ]
                    .spacing(8),
                )
                .padding([8, 10])
                .width(Fill)
                .style(container::rounded_box)
                .into(),
            )
            .chain(tasks_rendered),
        )
        .into()
    }

    async fn load_everything(api_token: String) -> Message {
        let client = Client::from_api_token(&api_token);
        match tokio::try_join!(
            Preferences::load(&client),
            ExtendedMe::load(&client),
        ) {
            Ok((prefs, mut me)) => {
                me.preferences = prefs;
                Message::DataFetched(me)
            }
            Err(e) => Message::FetchFailed(e.to_string()),
        }
    }

    pub fn subscription(_self: &Self) -> iced::Subscription<Message> {
        use iced::keyboard::{on_key_press, Key};
        let subscriptions = vec![
            #[cfg(target_os = "linux")]
            linux_desktop::subscription().map(Message::Desktop),
            #[cfg(target_os = "linux")]
            window::close_requests().map(Message::CloseRequested),
            iced::time::every(std::time::Duration::from_secs(1))
                .map(|_| Message::Tick),
            on_key_press(|key, modifiers| {
                let Key::Named(key) = key else {
                    return None;
                };
                match (key, modifiers) {
                    (NamedKey::Enter | NamedKey::Tab, m) => {
                        Some(Message::KeyPressed(key, m))
                    }
                    (NamedKey::Escape, m) if m.is_empty() => {
                        Some(Message::KeyPressed(key, m))
                    }
                    _ => None,
                }
            }),
            iced::Subscription::run_with_id(
                0,
                try_channel(1, run_lock::listener).map(|r| match r {
                    Ok(run_lock::Request::Focus) => {
                        // Prevented launching another window, bring this to front
                        Message::Focus
                    }
                    #[cfg(target_os = "linux")]
                    Ok(run_lock::Request::ToggleTimer) => {
                        Message::Desktop(linux_desktop::Event::ToggleTimer)
                    }
                    #[cfg(target_os = "linux")]
                    Ok(run_lock::Request::ToggleWindow) => {
                        Message::Desktop(linux_desktop::Event::ToggleWindow)
                    }
                    Err(run_lock::ListenerStartError::AlreadyExists) => {
                        // Another instance has started after our initial ping
                        Message::Quit
                    }
                    _ => Message::Discarded,
                }),
            ),
        ];
        iced::Subscription::batch(subscriptions)
    }

    pub fn theme(&self) -> iced::Theme {
        static LIGHT: LazyLock<iced::Theme> = LazyLock::new(|| {
            let mut palette = iced::Theme::Light.palette();
            palette.primary = iced::color!(0x5842b5);
            palette.background = iced::color!(0xf8f7fc);
            palette.text = iced::color!(0x221b36);
            iced::Theme::custom("Toggl Tracker Light".to_owned(), palette)
        });
        static DARK: LazyLock<iced::Theme> = LazyLock::new(|| {
            let mut palette = iced::Theme::Dark.palette();
            palette.primary = iced::color!(0xb6a4ff);
            iced::Theme::custom("Toggl Tracker Dark".to_owned(), palette)
        });

        if self.state.customization().dark_mode {
            DARK.clone()
        } else {
            LIGHT.clone()
        }
    }
}

fn loading_message(error: &str, on_logout: Message) -> Element<'_, Message> {
    if error.is_empty() {
        center(text("Loading...").width(Fill).align_x(Center).size(48)).into()
    } else {
        center(
            column![
                text(format!("Error: {error}"))
                    .width(Fill)
                    .align_x(Center)
                    .size(24),
                button("Log Out")
                    .on_press(on_logout)
                    .style(button::secondary),
            ]
            .align_x(iced::Center)
            .spacing(16.0),
        )
        .into()
    }
}
