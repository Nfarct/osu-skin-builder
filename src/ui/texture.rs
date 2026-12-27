use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
};

use eframe::egui::{self, Color32, ColorImage, Painter, Rect, TextureHandle, TextureOptions, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TextureKind {
    Full,
    Thumbnail,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssetKey {
    source_id: u64,
    generation: u64,
    path: PathBuf,
    hd: bool,
    kind: TextureKind,
}

impl AssetKey {
    pub fn full(source_id: u64, generation: u64, path: PathBuf, hd: bool) -> Self {
        Self {
            source_id,
            generation,
            path,
            hd,
            kind: TextureKind::Full,
        }
    }

    pub fn thumbnail(source_id: u64, generation: u64, path: PathBuf, hd: bool) -> Self {
        Self {
            source_id,
            generation,
            path,
            hd,
            kind: TextureKind::Thumbnail,
        }
    }

    pub fn standalone(path: PathBuf) -> Self {
        Self::full(0, 0, path, false)
    }

    pub fn is_hd(&self) -> bool {
        self.hd
    }
}

pub enum TextureState {
    Loading,
    Ready(TextureHandle),
    Failed(String),
}

pub enum TextureSnapshot {
    Loading,
    Ready(TextureHandle),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureMetrics {
    pub requested: usize,
    pub uploads: usize,
    pub resident: usize,
}

pub struct TextureCache {
    textures: RefCell<HashMap<AssetKey, TextureState>>,
    requested: Cell<usize>,
    uploads: Cell<usize>,
    jobs: Sender<AssetKey>,
    results: Receiver<(AssetKey, Result<ColorImage, String>)>,
}

impl Default for TextureCache {
    fn default() -> Self {
        let (jobs, job_receiver) = mpsc::channel::<AssetKey>();
        let (results, result_receiver) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(key) = job_receiver.recv() {
                let limit = match key.kind {
                    TextureKind::Full => 1024,
                    TextureKind::Thumbnail => 96,
                };
                let result = load_image(&key.path, limit);
                if results.send((key, result)).is_err() {
                    break;
                }
            }
        });
        Self {
            textures: RefCell::new(HashMap::new()),
            requested: Cell::new(0),
            uploads: Cell::new(0),
            jobs,
            results: result_receiver,
        }
    }
}

impl TextureCache {
    pub fn get(&self, context: &egui::Context, key: &AssetKey) -> Option<TextureHandle> {
        match self.state(context, key) {
            TextureSnapshot::Ready(texture) => Some(texture),
            _ => None,
        }
    }

    pub fn state(&self, context: &egui::Context, key: &AssetKey) -> TextureSnapshot {
        self.receive_results(context);
        if !self.textures.borrow().contains_key(key) {
            self.textures
                .borrow_mut()
                .insert(key.clone(), TextureState::Loading);
            self.requested.set(self.requested.get() + 1);
            if self.jobs.send(key.clone()).is_err() {
                self.textures.borrow_mut().insert(
                    key.clone(),
                    TextureState::Failed("Загрузчик текстур остановлен".into()),
                );
            }
            context.request_repaint_after(std::time::Duration::from_millis(30));
        }
        match self.textures.borrow().get(key) {
            Some(TextureState::Ready(texture)) => TextureSnapshot::Ready(texture.clone()),
            Some(TextureState::Failed(error)) => TextureSnapshot::Failed(error.clone()),
            _ => {
                context.request_repaint_after(std::time::Duration::from_millis(30));
                TextureSnapshot::Loading
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        context: &egui::Context,
        key: &AssetKey,
        painter: &Painter,
        rect: Rect,
        tint: Color32,
        preserve_aspect: bool,
        scale: f32,
    ) -> bool {
        let Some(texture) = self.get(context, key) else {
            return false;
        };
        let target = if preserve_aspect {
            contain_rect(rect, texture.size_vec2())
        } else {
            rect
        };
        let target = Rect::from_center_size(target.center(), target.size() * scale);
        painter.image(texture.id(), target, uv_rect(), tint);
        true
    }

    pub fn dimensions(&self, context: &egui::Context, key: &AssetKey) -> Option<Vec2> {
        self.get(context, key).map(|texture| texture.size_vec2())
    }

    pub fn len(&self) -> usize {
        self.textures.borrow().len()
    }

    pub fn metrics(&self) -> TextureMetrics {
        TextureMetrics {
            requested: self.requested.get(),
            uploads: self.uploads.get(),
            resident: self.len(),
        }
    }

    pub fn clear(&mut self) {
        self.textures.get_mut().clear();
    }

    fn receive_results(&self, context: &egui::Context) {
        let mut received = false;
        while let Ok((key, result)) = self.results.try_recv() {
            let state = match result {
                Ok(image) => {
                    self.uploads.set(self.uploads.get() + 1);
                    TextureState::Ready(context.load_texture(
                        format!(
                            "{}:{}:{}:{}:{:?}",
                            key.source_id,
                            key.generation,
                            key.hd,
                            key.path.to_string_lossy(),
                            key.kind
                        ),
                        image,
                        TextureOptions::LINEAR,
                    ))
                }
                Err(error) => TextureState::Failed(error),
            };
            self.textures.borrow_mut().insert(key, state);
            received = true;
        }
        if received {
            context.request_repaint();
        }
    }
}

fn load_image(path: &Path, limit: u32) -> Result<ColorImage, String> {
    let decoded =
        image::open(path).map_err(|error| format!("Не удалось открыть изображение: {error}"))?;
    let image = if decoded.width() > limit || decoded.height() > limit {
        decoded.thumbnail(limit, limit).to_rgba8()
    } else {
        decoded.to_rgba8()
    };
    let size = [image.width() as usize, image.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

fn uv_rect() -> Rect {
    Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0))
}

fn contain_rect(bounds: Rect, image_size: Vec2) -> Rect {
    if image_size.x <= 0.0 || image_size.y <= 0.0 {
        return bounds;
    }
    let scale = (bounds.width() / image_size.x).min(bounds.height() / image_size.y);
    Rect::from_center_size(bounds.center(), image_size * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_images_keep_their_source_dimensions() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("small.png");
        image::RgbaImage::new(24, 16).save(&path).unwrap();
        let image = load_image(&path, 1024).unwrap();
        assert_eq!(image.size, [24, 16]);
    }

    #[test]
    fn thumbnails_are_downscaled_in_the_worker() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("large.png");
        image::RgbaImage::new(512, 256).save(&path).unwrap();
        let image = load_image(&path, 96).unwrap();
        assert_eq!(image.size, [96, 48]);
    }

    #[test]
    fn cache_keys_include_source_generation_density_and_kind() {
        let path = PathBuf::from("hitcircle@2x.png");
        let full = AssetKey::full(7, 11, path.clone(), true);
        let thumbnail = AssetKey::thumbnail(7, 11, path.clone(), true);
        let other_generation = AssetKey::full(7, 12, path, true);
        assert_ne!(full, thumbnail);
        assert_ne!(full, other_generation);
        assert!(full.is_hd());
    }
}
