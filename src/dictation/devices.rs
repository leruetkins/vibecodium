#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
}

/// Connected microphones and playback outputs for the settings dropdowns.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AudioDevices {
    pub inputs: Vec<AudioDevice>,
    pub outputs: Vec<AudioDevice>,
}

#[cfg(not(target_os = "android"))]
mod desktop {
    use super::{AudioDevice, AudioDevices};
    use crate::dictation::threads;
    use cpal::traits::{DeviceTrait, HostTrait};
    use std::sync::mpsc::{self, RecvTimeoutError, Sender};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;
    use std::time::Duration;

    const EVERY: Duration = Duration::from_secs(2);

    fn described(devices: impl Iterator<Item = cpal::Device>) -> Vec<AudioDevice> {
        let found: Vec<(String, cpal::DeviceDescription)> = devices
            .filter_map(|device| Some((device.id().ok()?.to_string(), device.description().ok()?)))
            .collect();
        let shared = |name: &str| found.iter().filter(|(_, description)| description.name() == name).count() > 1;
        let named = |(id, description): &(String, cpal::DeviceDescription)| {
            let name = description.name();
            let detail = description.extended().next().or(description.driver()).filter(|_| shared(name));
            AudioDevice {
                id: id.clone(),
                name: detail.map_or_else(|| name.to_owned(), |detail| format!("{name} — {detail}")),
            }
        };
        found.iter().map(named).collect()
    }

    fn present() -> AudioDevices {
        crate::dictation::capture::with_host(|host| {
            let inputs = host.input_devices().map(described).unwrap_or_default();
            let outputs = if crate::dictation::Source::PICKS_OUTPUT {
                host.output_devices().map(described).unwrap_or_default()
            } else {
                Vec::new()
            };
            AudioDevices { inputs, outputs }
        })
    }

    type Running = Option<(Sender<()>, JoinHandle<()>)>;

    fn halt(running: &mut Running) {
        if let Some((stop, thread)) = running.take() {
            drop(stop);
            let _ = thread.join();
        }
    }

    #[derive(Default)]
    pub(in crate::dictation) struct Watch {
        list: Arc<Mutex<AudioDevices>>,
        running: Mutex<Running>,
    }

    impl Watch {
        pub(in crate::dictation) fn list(&self) -> AudioDevices {
            self.list.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }

        pub(in crate::dictation) fn set(&self, on: bool) {
            let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
            if on == running.as_ref().is_some_and(|(_, thread)| !thread.is_finished()) {
                return;
            }
            halt(&mut running);
            if on {
                let (stop, wait) = mpsc::channel::<()>();
                let list = Arc::clone(&self.list);
                let poll = move || loop {
                    let fresh = present();
                    {
                        let mut known = list.lock().unwrap_or_else(|e| e.into_inner());
                        if *known != fresh {
                            *known = fresh;
                        }
                    }
                    if !matches!(wait.recv_timeout(EVERY), Err(RecvTimeoutError::Timeout)) {
                        return;
                    }
                };
                *running = threads::background("audio-device-list", poll).ok().map(|thread| (stop, thread));
            }
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            halt(self.running.get_mut().unwrap_or_else(|e| e.into_inner()));
        }
    }
}

#[cfg(target_os = "android")]
mod android {
    use super::AudioDevices;

    #[derive(Default)]
    pub(in crate::dictation) struct Watch;

    impl Watch {
        pub(in crate::dictation) fn list(&self) -> AudioDevices {
            AudioDevices::default()
        }

        pub(in crate::dictation) fn set(&self, _: bool) {}
    }
}

#[cfg(target_os = "android")]
pub(super) use android::Watch;
#[cfg(not(target_os = "android"))]
pub(super) use desktop::Watch;
