use iced::widget::{button, column, container, scrollable, text, text_input};
use iced::{Element, Fill, Task as Command};
use serde::{Deserialize, Serialize};

use crate::state::State;
use crate::utils::{Client, NetResult};
use crate::widgets::CustomWidget;

#[derive(Clone, Debug, Default)]
pub struct LoginScreen {
    email: String,
    password: String,
    profile_name: Option<String>,
    error: String,
}

#[derive(Clone, Debug)]
pub enum LoginScreenMessage {
    EmailEdited(String),
    PasswordEdited(String),
    ProfileNameEdited(String),
    Submit,
    Completed { email: String, api_token: String },
    Error(String),
}

impl CustomWidget<LoginScreenMessage> for LoginScreen {
    fn view(&self, _state: &State) -> Element<'_, LoginScreenMessage> {
        use LoginScreenMessage::*;

        let fields = column![
            column![
                text("Email").size(13),
                text_input("you@example.com", &self.email)
                    .padding([9, 10])
                    .id("email-input")
                    .on_submit(Submit)
                    .on_input(EmailEdited),
            ]
            .spacing(4),
            column![
                text("Password").size(13),
                text_input("Enter your password", &self.password)
                    .padding([9, 10])
                    .id("password-input")
                    .secure(true)
                    .on_submit(Submit)
                    .on_input(PasswordEdited),
            ]
            .spacing(4),
            column![
                text("Profile name (optional)").size(13),
                text_input(
                    "Use your email",
                    self.profile_name.as_ref().unwrap_or(&self.email)
                )
                .padding([9, 10])
                .id("profile-name-input")
                .on_submit(Submit)
                .on_input(ProfileNameEdited),
            ]
            .spacing(4),
            button(container(text("Sign in")).center_x(Fill))
                .padding([10, 14])
                .width(Fill)
                .on_press(Submit),
        ]
        .push_maybe(
            (!self.error.is_empty())
                .then(|| text(&self.error).style(text::danger)),
        )
        .spacing(14);

        let content = column![
            text("Toggl Tracker").size(28),
            text("Sign in to your Toggl Track account.").size(14),
            container(fields).style(container::rounded_box).padding(18),
        ]
        .spacing(14)
        .max_width(360);

        scrollable(container(content).center_x(Fill).padding([40, 20])).into()
    }

    fn update(
        &mut self,
        message: LoginScreenMessage,
        _state: &State,
    ) -> Command<LoginScreenMessage> {
        use LoginScreenMessage::*;

        match message {
            EmailEdited(email) => self.email = email,
            PasswordEdited(password) => {
                self.password = password;
            }
            ProfileNameEdited(profile_name) => {
                self.profile_name = Some(profile_name);
            }
            Error(err) => self.error = err,
            Submit => {
                return Command::future(self.clone().submit());
            }
            Completed { .. } => {}
        }
        Command::none()
    }
}

impl LoginScreen {
    pub fn new() -> Self {
        Self::default()
    }

    async fn submit(self) -> LoginScreenMessage {
        if self.email.is_empty() {
            return LoginScreenMessage::Error(
                "Email must not be empty".to_owned(),
            );
        }
        if self.password.is_empty() {
            return LoginScreenMessage::Error(
                "Password must not be empty".to_owned(),
            );
        }
        let profile_name = self
            .profile_name
            .clone()
            .unwrap_or_else(|| self.email.clone());
        if self.profile_name.is_some_and(|p| p.is_empty()) {
            return LoginScreenMessage::Error(
                "Profile name must not be empty".to_owned(),
            );
        }
        match Self::call_submit(&self.email, &self.password).await {
            Ok(token) => LoginScreenMessage::Completed {
                email: profile_name,
                api_token: token,
            },
            Err(e) => LoginScreenMessage::Error(e.to_string()),
        }
    }

    async fn call_submit(email: &str, password: &str) -> NetResult<String> {
        let client = Client::from_email_password(email, password);
        let rsp: LoginResponse = client
            .get(format!("{}/api/v9/me", Client::BASE_URL))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(rsp.api_token)
    }
}

#[derive(Serialize, Deserialize)]
struct LoginResponse {
    api_token: String,
}

#[cfg(test)]
mod test {
    use super::LoginScreen;
    use crate::test;

    #[tokio::test]
    async fn test_load() {
        let token = LoginScreen::call_submit(
            &test::test_email(),
            &test::test_password(),
        )
        .await
        .expect("Must not fail");
        assert_ne!(token.len(), 0);
    }
}
