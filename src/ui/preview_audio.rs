//! Аудио карты для реального предпросмотра (режимы «Карта» и «Реплей»).
//!
//! Файл читается в фоновом потоке, поэтому UI-поток не выполняет файловый ввод-вывод
//! при старте воспроизведения. Позиция и скорость синхронизируются с таймлайном
//! сессии: `map_time = time * rate`, `скорость = демо-скорость * rate`.

use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

/// Допустимое расхождение между часами сессии и позицией аудио, после которого
/// выполняется догоняющая перемотка. Ниже порога аудио не дёргается каждый кадр.
const SEEK_THRESHOLD_MS: f64 = 120.0;
/// При первичной установке дека перематываем, только если старт не с нуля.
const START_SEEK_THRESHOLD_MS: f64 = 5.0;

pub fn seek_needed(actual_ms: f64, target_ms: f64) -> bool {
    actual_ms.is_finite()
        && target_ms.is_finite()
        && (actual_ms - target_ms).abs() > SEEK_THRESHOLD_MS
}

struct LoadMessage {
    token: u64,
    path: PathBuf,
    result: Result<Vec<u8>, String>,
}

pub struct PreviewAudio {
    device: Option<MixerDeviceSink>,
    player: Option<Player>,
    loaded_path: Option<PathBuf>,
    loading: Option<(u64, PathBuf)>,
    ready: Option<(PathBuf, Result<Vec<u8>, String>)>,
    failed_path: Option<PathBuf>,
    error: Option<String>,
    speed: f32,
    volume: f32,
    last_position_ms: f64,
    sender: Sender<LoadMessage>,
    receiver: Receiver<LoadMessage>,
    next_token: u64,
}

impl Default for PreviewAudio {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            device: None,
            player: None,
            loaded_path: None,
            loading: None,
            ready: None,
            failed_path: None,
            error: None,
            speed: 1.0,
            volume: 0.35,
            last_position_ms: 0.0,
            sender,
            receiver,
            next_token: 0,
        }
    }
}

impl PreviewAudio {
    /// Последняя ошибка аудио (устройство, декодирование, перемотка).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn set_volume(&mut self, volume: f32) {
        let volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.35
        };
        if (self.volume - volume).abs() > 0.001 {
            self.volume = volume;
            if let Some(player) = &self.player {
                player.set_volume(volume);
            }
        }
    }

    /// Немедленно ставит трек на паузу (например, когда запущен звук элемента скина).
    pub fn pause(&mut self) {
        if let Some(player) = &self.player
            && !player.is_paused()
        {
            player.pause();
        }
    }

    /// Текущая позиция дека в миллисекундах (для диагностики синхронизации).
    pub fn position_ms(&self) -> Option<f64> {
        self.player
            .as_ref()
            .map(|player| player.get_pos().as_secs_f64() * 1000.0)
    }

    /// Загружен ли файл для текущего трека.
    pub fn is_loaded(&self) -> bool {
        self.player.is_some()
    }

    /// Закончилось ли воспроизведение текущего трека.
    pub fn is_empty(&self) -> bool {
        self.player.as_ref().is_none_or(Player::empty)
    }

    /// Синхронизирует аудио с таймлайном сессии.
    ///
    /// `path = None` означает «звук карты сейчас не нужен» (макет или другая
    /// вкладка предпросмотра): текущий трек ставится на паузу.
    /// Возвращает `true`, если идёт фоновая загрузка и нужен ещё один кадр.
    pub fn sync(
        &mut self,
        path: Option<&Path>,
        position_ms: f64,
        speed: f32,
        should_play: bool,
    ) -> bool {
        let position_ms = if position_ms.is_finite() {
            position_ms.max(0.0)
        } else {
            0.0
        };
        let speed = if speed.is_finite() {
            speed.clamp(0.1, 4.0)
        } else {
            1.0
        };

        self.poll_results();
        if let Some((ready_path, result)) = self.ready.take()
            && path == Some(ready_path.as_path())
        {
            match result {
                Ok(bytes) => self.install(&ready_path, bytes, position_ms, speed, should_play),
                Err(error) => {
                    self.failed_path = Some(ready_path);
                    self.error = Some(error);
                }
            }
        }

        let Some(path) = path else {
            if let Some(player) = &self.player
                && !player.is_paused()
            {
                player.pause();
            }
            return false;
        };

        if self.loaded_path.as_deref() != Some(path) {
            if self.failed_path.as_deref() == Some(path) {
                if let Some(player) = &self.player
                    && !player.is_paused()
                {
                    player.pause();
                }
                return false;
            }
            if self
                .loading
                .as_ref()
                .is_none_or(|(_, loading)| loading != path)
            {
                self.loading = None;
                self.start_load(path);
            }
            self.last_position_ms = position_ms;
            return true;
        }

        // Трек自然 доиграл до конца: не перематываем его каждый кадр, пока
        // таймлайн идёт дальше. Если пользователь перемотал назад (или нажал
        // «с начала»), дек пересоздаётся из файла в фоне.
        if self.player.as_ref().is_some_and(Player::empty) {
            let seek_back = position_ms + SEEK_THRESHOLD_MS < self.last_position_ms;
            self.last_position_ms = position_ms;
            if seek_back {
                self.drop_player();
                self.start_load(path);
                return true;
            }
            return false;
        }

        self.last_position_ms = position_ms;
        self.sync_player(position_ms, speed, should_play);
        false
    }

    fn poll_results(&mut self) {
        while let Ok(message) = self.receiver.try_recv() {
            if self
                .loading
                .as_ref()
                .is_some_and(|(token, path)| *token == message.token && path == &message.path)
            {
                self.loading = None;
                self.ready = Some((message.path, message.result));
            }
        }
    }

    fn start_load(&mut self, path: &Path) {
        self.drop_player();
        self.error = None;
        self.failed_path = None;
        self.next_token = self.next_token.wrapping_add(1);
        let token = self.next_token;
        let path_owned = path.to_path_buf();
        self.loading = Some((token, path_owned.clone()));
        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = fs::read(&path_owned).map_err(|error| {
                format!("Не удалось открыть аудио {}: {error}", path_owned.display())
            });
            let _ = sender.send(LoadMessage {
                token,
                path: path_owned,
                result,
            });
        });
    }

    fn ensure_device(&mut self) -> Result<(), String> {
        if self.device.is_none() {
            let mut device = DeviceSinkBuilder::open_default_sink()
                .map_err(|error| format!("Аудиоустройство недоступно: {error}"))?;
            device.log_on_drop(false);
            self.device = Some(device);
        }
        Ok(())
    }

    fn install(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        position_ms: f64,
        speed: f32,
        should_play: bool,
    ) {
        self.drop_player();
        if let Err(error) = self.ensure_device() {
            self.failed_path = Some(path.to_path_buf());
            self.error = Some(error);
            return;
        }
        let decoder = match Decoder::try_from(Cursor::new(bytes)) {
            Ok(decoder) => decoder,
            Err(error) => {
                self.failed_path = Some(path.to_path_buf());
                self.error = Some(format!(
                    "Не удалось декодировать аудио {}: {error}",
                    path.display()
                ));
                return;
            }
        };
        let Some(device) = self.device.as_ref() else {
            return;
        };
        let player = Player::connect_new(device.mixer());
        player.append(decoder);
        player.set_speed(speed);
        player.set_volume(self.volume);
        let mut error = None;
        if position_ms > START_SEEK_THRESHOLD_MS {
            let target = Duration::from_secs_f64(position_ms / 1000.0);
            if let Err(seek) = player.try_seek(target) {
                error = Some(format!(
                    "Перемотка аудио {} не поддерживается: {seek}",
                    path.display()
                ));
            }
        }
        if should_play {
            player.play();
        } else {
            player.pause();
        }
        self.player = Some(player);
        self.loaded_path = Some(path.to_path_buf());
        self.failed_path = None;
        self.speed = speed;
        self.error = error;
    }

    fn sync_player(&mut self, position_ms: f64, speed: f32, should_play: bool) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        if (self.speed - speed).abs() > 0.001 {
            player.set_speed(speed);
            self.speed = speed;
        }
        let actual_ms = player.get_pos().as_secs_f64() * 1000.0;
        if seek_needed(actual_ms, position_ms) {
            let target = Duration::from_secs_f64(position_ms / 1000.0);
            match player.try_seek(target) {
                Ok(()) => {
                    if self
                        .error
                        .as_deref()
                        .is_some_and(|message| message.starts_with("Перемотка аудио"))
                    {
                        self.error = None;
                    }
                }
                Err(error) => {
                    let message = format!("Перемотка аудио не поддерживается: {error}");
                    if self.error.as_deref() != Some(message.as_str()) {
                        self.error = Some(message);
                    }
                }
            }
        }
        if should_play {
            if player.is_paused() {
                player.play();
            }
        } else if !player.is_paused() {
            player.pause();
        }
    }

    fn drop_player(&mut self) {
        if let Some(player) = self.player.take() {
            player.pause();
            player.stop();
        }
        self.loaded_path = None;
    }
}

impl Drop for PreviewAudio {
    fn drop(&mut self) {
        self.drop_player();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_threshold_only_corrects_real_desync() {
        assert!(!seek_needed(1000.0, 1050.0));
        assert!(!seek_needed(1000.0, 1120.0));
        assert!(seek_needed(1000.0, 1121.0));
        assert!(seek_needed(5000.0, 1000.0));
        assert!(!seek_needed(f64::NAN, 1000.0));
        assert!(!seek_needed(1000.0, f64::INFINITY));
    }

    #[test]
    fn missing_file_reports_error_once_without_respawning() {
        let mut audio = PreviewAudio::default();
        let missing = PathBuf::from("Z:/definitely/not/here/osu-preview-missing.mp3");
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let pending = audio.sync(Some(&missing), 0.0, 1.0, true);
            if !pending {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "фоновая загрузка не завершилась"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let error = audio
            .error()
            .expect("ошибка отсутствующего файла")
            .to_owned();
        assert!(error.contains("Не удалось открыть аудио"), "{error}");
        assert!(!audio.is_loaded());
        // Повторные кадры не запускают новую загрузку и не меняют ошибку.
        assert!(!audio.sync(Some(&missing), 16.0, 1.0, true));
        assert_eq!(audio.error(), Some(error.as_str()));
    }
}
