use arboard::{Error, ImageData};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Clipboard,
    Primary,
}

#[cfg(not(windows))]
fn native_kind(kind: Kind) -> arboard::LinuxClipboardKind {
    match kind {
        Kind::Clipboard => arboard::LinuxClipboardKind::Clipboard,
        Kind::Primary => arboard::LinuxClipboardKind::Primary,
    }
}

/// Windows has no PRIMARY selection. Keep it local to this Koral instance
/// rather than overwriting the system clipboard on every mouse selection.
#[cfg(windows)]
enum Selection {
    Text(String),
    Image(ImageData<'static>),
}

pub struct Clipboard {
    #[cfg(not(windows))]
    inner: arboard::Clipboard,
    #[cfg(windows)]
    inner: Option<arboard::Clipboard>,
    #[cfg(windows)]
    primary: Option<Selection>,
}

impl Clipboard {
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            #[cfg(not(windows))]
            inner: arboard::Clipboard::new()?,
            #[cfg(windows)]
            inner: None,
            #[cfg(windows)]
            primary: None,
        })
    }

    #[cfg(windows)]
    fn native(&mut self) -> Result<&mut arboard::Clipboard, Error> {
        // PRIMARY is entirely local, including when another Windows process
        // has the system clipboard locked. Retry native initialization on
        // a later explicit native operation instead of caching failure.
        if self.inner.is_none() {
            self.inner = Some(arboard::Clipboard::new()?);
        }
        Ok(self.inner.as_mut().expect("native clipboard initialized"))
    }

    pub fn set_text(&mut self, kind: Kind, text: String) -> Result<(), Error> {
        #[cfg(windows)]
        {
            if kind == Kind::Primary {
                self.primary = Some(Selection::Text(text));
                return Ok(());
            }
            self.native()?.set_text(text)
        }
        #[cfg(not(windows))]
        {
            use arboard::SetExtLinux;
            self.inner.set().clipboard(native_kind(kind)).text(text)
        }
    }

    pub fn text(&mut self, kind: Kind) -> Result<String, Error> {
        #[cfg(windows)]
        {
            if kind == Kind::Primary {
                return match &self.primary {
                    Some(Selection::Text(text)) => Ok(text.clone()),
                    _ => Err(Error::ContentNotAvailable),
                };
            }
            self.native()?.get_text()
        }
        #[cfg(not(windows))]
        {
            use arboard::GetExtLinux;
            self.inner.get().clipboard(native_kind(kind)).text()
        }
    }

    pub fn set_image(&mut self, kind: Kind, image: ImageData<'static>) -> Result<(), Error> {
        #[cfg(windows)]
        {
            if kind == Kind::Primary {
                self.primary = Some(Selection::Image(image));
                return Ok(());
            }
            self.native()?.set_image(image)
        }
        #[cfg(not(windows))]
        {
            use arboard::SetExtLinux;
            self.inner.set().clipboard(native_kind(kind)).image(image)
        }
    }

    pub fn image(&mut self, kind: Kind) -> Result<ImageData<'static>, Error> {
        #[cfg(windows)]
        {
            if kind == Kind::Primary {
                return match &self.primary {
                    Some(Selection::Image(image)) => Ok(image.clone()),
                    _ => Err(Error::ContentNotAvailable),
                };
            }
            self.native()?.get_image()
        }
        #[cfg(not(windows))]
        {
            use arboard::GetExtLinux;
            self.inner.get().clipboard(native_kind(kind)).image()
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn primary_text_and_image_do_not_initialize_the_system_clipboard() {
        let mut clipboard = Clipboard::new().unwrap();
        clipboard.set_text(Kind::Primary, "fixture".into()).unwrap();
        assert_eq!(clipboard.text(Kind::Primary).unwrap(), "fixture");
        assert!(clipboard.image(Kind::Primary).is_err());
        clipboard
            .set_image(
                Kind::Primary,
                ImageData {
                    width: 1,
                    height: 1,
                    bytes: std::borrow::Cow::Owned(vec![17, 197, 113, 255]),
                },
            )
            .unwrap();
        let image = clipboard.image(Kind::Primary).unwrap();
        assert_eq!((image.width, image.height), (1, 1));
        assert_eq!(image.bytes.as_ref(), &[17, 197, 113, 255]);
        assert!(clipboard.text(Kind::Primary).is_err());
        assert!(clipboard.inner.is_none());
    }
}
