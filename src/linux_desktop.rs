use std::time::Duration;

use iced::futures::{channel::mpsc::Sender, SinkExt as _};
use iced::{stream, Subscription};
use ksni::menu::StandardItem;
use ksni::{Icon, MenuItem, TrayMethods as _};

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Available(bool),
    ToggleWindow,
    ToggleTimer,
    Quit,
}

struct Tray {
    events: Sender<Event>,
    icon: Icon,
}

impl Tray {
    fn send(&mut self, event: Event) {
        if let Err(error) = self.events.try_send(event) {
            log::warn!("Could not deliver a tray action: {error}");
        }
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "toggl-tracker".to_owned()
    }

    fn title(&self) -> String {
        "Toggl Tracker".to_owned()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        vec![self.icon.clone()]
    }

    fn activate(&mut self, _: i32, _: i32) {
        self.send(Event::ToggleWindow);
    }

    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        false
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        [
            ("Show / Hide Toggl Tracker", Event::ToggleWindow),
            ("Start / Stop Timer", Event::ToggleTimer),
            ("Quit Toggl Tracker", Event::Quit),
        ]
        .into_iter()
        .map(|(label, event)| {
            StandardItem {
                label: label.to_owned(),
                activate: Box::new(move |tray: &mut Self| tray.send(event)),
                ..Default::default()
            }
            .into()
        })
        .collect()
    }
}

pub fn subscription() -> Subscription<Event> {
    Subscription::run(tray_events)
}

fn tray_events() -> impl iced::futures::Stream<Item = Event> {
    stream::channel(16, |mut output: Sender<Event>| async move {
        let image =
            image::load_from_memory(include_bytes!("../assets/icon.png"))
                .expect("Tray icon must parse")
                .thumbnail(32, 32)
                .into_rgba8();
        let (width, height) = image.dimensions();
        let pixels = image
            .pixels()
            .flat_map(|pixel| {
                let [red, green, blue, alpha] = pixel.0;
                [alpha, red, green, blue]
            })
            .collect();
        let icon = Icon {
            width: i32::try_from(width).expect("Tray icon fits in i32"),
            height: i32::try_from(height).expect("Tray icon fits in i32"),
            data: pixels,
        };

        loop {
            let tray = Tray {
                events: output.clone(),
                icon: icon.clone(),
            };
            match tray.spawn().await {
                Ok(handle) => {
                    if output.send(Event::Available(true)).await.is_err() {
                        return;
                    }
                    while !handle.is_closed() {
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                    if output.send(Event::Available(false)).await.is_err() {
                        return;
                    }
                }
                Err(error) => log::debug!("Desktop tray unavailable: {error}"),
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    })
}
