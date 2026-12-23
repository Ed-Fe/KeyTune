//! Os controles de mídia do Windows: teclas de mídia, fones, relógio e o painel
//! "tocando agora".

use std::cell::RefCell;
use std::time::{Duration, Instant};

use keytune_audio::{DeviceChange, OutputDevice};
use keytune_core::tr;
use wxdragon::prelude::WxWidget;

use crate::app::{App, Notice};

/// De quanto em quanto o KeyTune se declara de novo: o Windows às vezes esquece.
const KEEP_ALIVE: Duration = Duration::from_secs(5);
/// Um fone que acabou de voltar manda um "pausar" que ninguém pediu.
const PAUSE_GRACE: Duration = Duration::from_secs(10);

/// O que o Windows mostra.
#[derive(Debug, Clone, Default, PartialEq)]
struct Shown {
    title: String,
    artist: String,
    /// `None`: nada carregado.
    playing: Option<bool>,
}

#[derive(Default)]
pub struct MediaKeys {
    controls: RefCell<Option<platform::Controls>>,
    shown: RefCell<Shown>,
    refreshed: RefCell<Option<Instant>>,
    ignore_pause_until: RefCell<Option<Instant>>,
    devices: RefCell<Option<Vec<OutputDevice>>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Button {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
}

impl App {
    pub fn start_media_keys(&self) {
        *self.media_keys.controls.borrow_mut() = platform::Controls::start(self.ui.frame.get_handle() as _);
    }

    pub fn stop_media_keys(&self) {
        self.media_keys.controls.take();
    }

    /// Mostra ao Windows o que toca, se mudou.
    pub fn refresh_media_keys(&self) {
        if self.media_keys.controls.borrow().is_none() {
            return;
        }
        let shown = {
            let state = self.state.borrow();
            let player = state.player();
            let playlist = state.playing();
            match player.path {
                None => Shown::default(),
                Some(_) => Shown {
                    title: playlist.current_label().unwrap_or_default().to_owned(),
                    artist: playlist.title.clone(),
                    playing: Some(!player.paused && !player.ended),
                },
            }
        };
        let now = Instant::now();
        let late = self.media_keys.refreshed.borrow().is_none_or(|last| now - last >= KEEP_ALIVE);
        if *self.media_keys.shown.borrow() == shown && !(late && shown.playing.is_some()) {
            return;
        }
        if let Some(controls) = &*self.media_keys.controls.borrow() {
            controls.show(&shown.title, &shown.artist, shown.playing);
        }
        self.media_keys.shown.replace(shown);
        self.media_keys.refreshed.replace(Some(now));
    }

    /// A lista de saídas mudou: um fone saiu ou voltou, talvez.
    pub fn note_devices(&self) {
        let (devices, preferred, change) = {
            let mut state = self.state.borrow_mut();
            let preferred = state.settings.text("audio_output_device_id").to_owned();
            let Some(deck) = &mut state.deck else { return };
            // Lida do player: `State::player` não a tem enquanto uma mídia é localizada.
            let devices = deck.active().state().devices;
            (devices, preferred.clone(), deck.follow_devices(&preferred))
        };
        let before = self.media_keys.devices.replace(Some(devices.clone()));
        let is_new = |device: &OutputDevice, known: &[OutputDevice]| !known.iter().any(|old| old.id == device.id);
        let appeared = before.as_ref().is_some_and(|known| devices.iter().any(|device| is_new(device, known)));
        // Na abertura o nome ainda não é conhecido, e a música já sai pelo padrão.
        if let Some(before) = &before {
            let label = before.iter().chain(&devices).find(|device| device.id == preferred);
            let label = label.map_or(preferred.as_str(), |device| device.name.as_str());
            let text = match change {
                DeviceChange::Same => None,
                DeviceChange::Lost => {
                    Some(tr!("Dispositivo de áudio '{label}' indisponível. Usando o padrão do sistema.", label = label))
                }
                DeviceChange::Restored => Some(tr!("Dispositivo de áudio '{label}' restaurado.", label = label)),
            };
            if let Some(text) = text {
                self.announce(text, Notice::Playback);
            }
        }
        if change != DeviceChange::Same {
            self.refresh_monitor();
        }
        if appeared {
            self.media_keys.ignore_pause_until.replace(Some(Instant::now() + PAUSE_GRACE));
            // Depois de reconectar, o registro antigo deixa de receber os botões.
            self.stop_media_keys();
            self.start_media_keys();
            self.media_keys.refreshed.take();
            self.refresh_media_keys();
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn on_media_button(self: &std::rc::Rc<Self>, button: Button) {
        let player = self.state.borrow().player();
        let playing = player.path.is_some() && !player.paused && !player.ended;
        let ignored = self.media_keys.ignore_pause_until.borrow().is_some_and(|until| Instant::now() < until);
        match button {
            Button::Play if !playing => self.run("play_pause"),
            Button::Pause if playing && !ignored => self.run("play_pause"),
            Button::Play | Button::Pause => {}
            Button::Stop => self.run("stop"),
            Button::Next => self.run("next_track"),
            Button::Previous => self.run("previous_track"),
        }
    }
}

#[cfg(windows)]
mod platform {
    use windows::Foundation::TypedEventHandler;
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton,
        SystemMediaTransportControlsButtonPressedEventArgs,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
    use windows::core::{HSTRING, Result, factory};

    use super::Button;
    use crate::app::post;

    pub struct Controls {
        controls: SystemMediaTransportControls,
        token: i64,
    }

    impl Controls {
        pub fn start(window: isize) -> Option<Self> {
            Self::open(window).ok()
        }

        fn open(window: isize) -> Result<Self> {
            let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
            // SAFETY: a janela principal existe enquanto o programa roda.
            let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(window as *mut _))? };
            controls.SetIsPlayEnabled(true)?;
            controls.SetIsPauseEnabled(true)?;
            controls.SetIsStopEnabled(true)?;
            controls.SetIsNextEnabled(true)?;
            controls.SetIsPreviousEnabled(true)?;
            type Args = SystemMediaTransportControlsButtonPressedEventArgs;
            let pressed = TypedEventHandler::<SystemMediaTransportControls, Args>::new(|_, args| {
                let Some(args) = args.as_ref() else { return Ok(()) };
                let button = match args.Button()? {
                    SystemMediaTransportControlsButton::Play => Button::Play,
                    SystemMediaTransportControlsButton::Pause => Button::Pause,
                    SystemMediaTransportControlsButton::Stop => Button::Stop,
                    SystemMediaTransportControlsButton::Next => Button::Next,
                    SystemMediaTransportControlsButton::Previous => Button::Previous,
                    _ => return Ok(()),
                };
                post(move |app| app.on_media_button(button));
                Ok(())
            });
            let token = controls.ButtonPressed(&pressed)?;
            Ok(Self { controls, token })
        }

        pub fn show(&self, title: &str, artist: &str, playing: Option<bool>) {
            let _ = self.try_show(title, artist, playing);
        }

        fn try_show(&self, title: &str, artist: &str, playing: Option<bool>) -> Result<()> {
            let updater = self.controls.DisplayUpdater()?;
            let status = match playing {
                None => {
                    self.controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
                    updater.ClearAll()?;
                    updater.Update()?;
                    return self.controls.SetIsEnabled(false);
                }
                Some(true) => MediaPlaybackStatus::Playing,
                Some(false) => MediaPlaybackStatus::Paused,
            };
            self.controls.SetIsEnabled(true)?;
            self.controls.SetPlaybackStatus(status)?;
            updater.SetType(MediaPlaybackType::Music)?;
            let music = updater.MusicProperties()?;
            music.SetTitle(&HSTRING::from(title))?;
            music.SetArtist(&HSTRING::from(artist))?;
            updater.Update()
        }
    }

    impl Drop for Controls {
        fn drop(&mut self) {
            let _ = self.controls.RemoveButtonPressed(self.token);
            let _ = self.controls.SetIsEnabled(false);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub struct Controls;

    impl Controls {
        pub fn start(_window: isize) -> Option<Self> {
            None
        }

        pub fn show(&self, _title: &str, _artist: &str, _playing: Option<bool>) {}
    }
}
