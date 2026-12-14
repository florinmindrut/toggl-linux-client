use iced::widget::{button, column, container, row, text, text_input};
use iced::{Element, Fill, Task as Command};

use crate::state::{EntryEditAction, EntryEditInfo, State};
use crate::time_entry::TimeEntry;
use crate::utils::Client;

#[derive(Clone, Debug, Default)]
pub struct RunningEntry {
    draft_description: String,
}

#[derive(Clone, Debug)]
pub enum RunningEntryMessage {
    Create,
    EditDraft(String),
    Stop,
    StartEditing(Box<TimeEntry>),
}

impl RunningEntry {
    pub fn view(
        &self,
        state: &State,
        busy: bool,
    ) -> Element<'_, RunningEntryMessage> {
        let profile = state.current_profile();
        let card = profile.running_entry.clone().map_or_else(
            || {
                let mut description = text_input(
                    "What are you working on?",
                    &self.draft_description,
                )
                .id("running-entry-input")
                .padding([9, 10]);
                if !busy {
                    description = description
                        .on_input(RunningEntryMessage::EditDraft)
                        .on_submit(RunningEntryMessage::Create);
                }
                column![
                    text("Timer").size(13),
                    text("00:00:00").font(iced::Font::MONOSPACE).size(34),
                    row![
                        description,
                        button(if busy {
                            "Please wait…"
                        } else {
                            "Start timer"
                        })
                        .padding([9, 14])
                        .on_press_maybe(
                            (!busy).then_some(RunningEntryMessage::Create)
                        ),
                    ]
                    .align_y(iced::Center)
                    .spacing(8),
                ]
            },
            |entry| {
                let duration = entry.duration_string();
                let project = entry.project(&profile.projects);
                column![
                    row![
                        text("Timer running").size(13),
                        container(project.project_badge())
                            .width(Fill)
                            .align_right(Fill),
                    ]
                    .align_y(iced::Center)
                    .spacing(8),
                    text(duration).font(iced::Font::MONOSPACE).size(34),
                    row![
                        button(
                            text(entry.description_text())
                                .wrapping(text::Wrapping::None)
                        )
                        .width(Fill)
                        .clip(true)
                        .style(button::text)
                        .on_press_maybe(
                            (!busy).then_some(
                                RunningEntryMessage::StartEditing(Box::new(
                                    entry
                                ))
                            )
                        ),
                        button("Stop timer")
                            .style(button::danger)
                            .padding([9, 14])
                            .on_press_maybe(
                                (!busy).then_some(RunningEntryMessage::Stop)
                            ),
                    ]
                    .align_y(iced::Center)
                    .spacing(8),
                ]
            },
        );

        container(card.spacing(8))
            .padding(16)
            .width(Fill)
            .style(container::rounded_box)
            .into()
    }

    pub fn set_draft(&mut self, draft: String) {
        self.draft_description = draft;
    }

    pub fn clear_draft(&mut self) {
        self.draft_description.clear();
    }

    pub fn change_timer(
        &self,
        message: &RunningEntryMessage,
        state: &State,
    ) -> Command<Result<EntryEditInfo, String>> {
        let profile = state.current_profile();
        let token = state.api_token();
        match message {
            RunningEntryMessage::Create => {
                let Some(workspace_id) = profile.default_workspace else {
                    return Command::done(Err(
                        "Select a workspace before starting the timer."
                            .to_owned(),
                    ));
                };
                let description = self.draft_description.clone();
                let project_id = profile.default_project;
                Command::future(async move {
                    let client = Client::from_api_token(&token);
                    TimeEntry::create_running(
                        Some(description),
                        workspace_id,
                        project_id,
                        &client,
                    )
                    .await
                    .map(|entry| EntryEditInfo {
                        action: EntryEditAction::Create,
                        entry,
                    })
                    .map_err(|error| error.to_string())
                })
            }
            RunningEntryMessage::Stop => {
                let Some(entry) = profile.running_entry.clone() else {
                    return Command::done(Err(
                        "There is no running timer.".to_owned()
                    ));
                };
                Command::future(async move {
                    let client = Client::from_api_token(&token);
                    entry
                        .stop(&client)
                        .await
                        .map(|entry| EntryEditInfo {
                            action: EntryEditAction::Update,
                            entry,
                        })
                        .map_err(|error| error.to_string())
                })
            }
            _ => unreachable!("only timer actions change the timer"),
        }
    }
}
