use std::{
    fs::File,
    path::{Path, PathBuf},
};

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

#[derive(Default)]
pub struct AudioPlayer {
    device: Option<MixerDeviceSink>,
    player: Option<Player>,
    current: Option<PathBuf>,
}

impl AudioPlayer {
    pub fn toggle(&mut self, path: &Path) -> Result<bool, String> {
        if self.is_playing(path) {
            self.stop();
            return Ok(false);
        }
        self.stop();
        if self.device.is_none() {
            let mut device = DeviceSinkBuilder::open_default_sink()
                .map_err(|error| format!("Аудиоустройство недоступно: {error}"))?;
            device.log_on_drop(false);
            self.device = Some(device);
        }
        let file = File::open(path)
            .map_err(|error| format!("Не удалось открыть {}: {error}", path.display()))?;
        let decoder = Decoder::try_from(file)
            .map_err(|error| format!("Не удалось декодировать {}: {error}", path.display()))?;
        let device = self
            .device
            .as_ref()
            .ok_or_else(|| "Аудиоустройство не инициализировано".to_owned())?;
        let player = Player::connect_new(device.mixer());
        player.append(decoder);
        player.play();
        self.player = Some(player);
        self.current = Some(path.to_path_buf());
        Ok(true)
    }

    pub fn is_playing(&self, path: &Path) -> bool {
        self.current.as_deref() == Some(path)
            && self.player.as_ref().is_some_and(|player| !player.empty())
    }

    pub fn is_active(&self) -> bool {
        self.player.as_ref().is_some_and(|player| !player.empty())
    }

    pub fn stop(&mut self) {
        if let Some(player) = self.player.take() {
            player.stop();
        }
        self.current = None;
    }
}
