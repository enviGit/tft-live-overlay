//! The text recognition built into Windows.

use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    core::HSTRING,
};

use crate::{lang::tr, screen::Image};

/// Places are fractions of the picture's size.
#[derive(Clone, Default)]
pub struct Word {
    pub text: String,
    pub left: f32,
    pub middle: f32,
    pub top: f32,
    pub bottom: f32,
}

pub type Line = Vec<Word>;

pub struct Ocr {
    engine: OcrEngine,
    pub max_side: u32,
}

impl Ocr {
    pub fn new() -> Result<Self, String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .or_else(|_| {
                let english = Language::CreateLanguage(&HSTRING::from("en-US"))?;
                OcrEngine::TryCreateFromLanguage(&english)
            })
            .map_err(|_| {
                tr(
                    "Windows has no text recognition (Settings > Time & language > Language)",
                    "brak pakietu OCR w Windows (Ustawienia > Czas i język > Język)",
                )
            })?;
        let max_side = OcrEngine::MaxImageDimension().map_err(|e| e.message())?;
        Ok(Self { engine, max_side })
    }

    pub fn read(&self, image: &Image) -> Result<Vec<Line>, String> {
        self.read_inner(image)
            .map_err(|e| format!("OCR: {}", e.message()))
    }

    fn read_inner(&self, image: &Image) -> windows::core::Result<Vec<Line>> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(&image.pixels)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &writer.DetachBuffer()?,
            BitmapPixelFormat::Bgra8,
            image.width as i32,
            image.height as i32,
        )?;
        let result = self.engine.RecognizeAsync(&bitmap)?.join()?;
        let mut lines = Vec::new();
        for line in result.Lines()? {
            let mut words = Vec::new();
            for word in line.Words()? {
                let place = word.BoundingRect()?;
                let (width, height) = (image.width as f32, image.height as f32);
                words.push(Word {
                    text: word.Text()?.to_string_lossy(),
                    left: place.X / width,
                    middle: (place.X + place.Width / 2.0) / width,
                    top: place.Y / height,
                    bottom: (place.Y + place.Height) / height,
                });
            }
            lines.push(words);
        }
        Ok(lines)
    }
}
