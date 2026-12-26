//! Expose immutable application fonts to DirectWrite without duplicating each
//! font collection or requiring a newer in-memory loader. No paths or font I/O.
use super::*;
use ::windows::{core::implement, Win32::Foundation::E_NOTIMPL};
use ab_glyph::{Font, FontArc};
use std::{ffi::c_void, sync::Mutex};

type Fonts = Arc<Mutex<HashMap<u64, FontArc>>>;

#[derive(Default)]
pub(super) struct Source {
    files: Fonts,
    serial: u64,
}
impl Source {
    pub fn loader(&self) -> IDWriteFontFileLoader {
        Loader(self.files.clone()).into()
    }
    pub fn insert(&mut self, font: FontArc) -> u64 {
        self.serial += 1;
        self.files.lock().unwrap().insert(self.serial, font);
        self.serial
    }
    pub fn remove(&self, key: u64) {
        self.files.lock().unwrap().remove(&key);
    }
}

#[implement(IDWriteFontFileLoader)]
struct Loader(Fonts);
impl IDWriteFontFileLoader_Impl for Loader_Impl {
    fn CreateStreamFromKey(&self, key: *const c_void, len: u32) -> Result<IDWriteFontFileStream> {
        if key.is_null() || len as usize != size_of::<u64>() {
            return Err(E_INVALIDARG.into());
        }
        // The factory copies the opaque key. It need not be naturally aligned.
        let id = unsafe { key.cast::<u64>().read_unaligned() };
        let font = self
            .0
            .lock()
            .map_err(|_| Error::from(E_FAIL))?
            .get(&id)
            .cloned()
            .ok_or_else(|| Error::from(E_INVALIDARG))?;
        Ok(Stream(font).into())
    }
}

#[implement(IDWriteFontFileStream)]
struct Stream(FontArc);
impl IDWriteFontFileStream_Impl for Stream_Impl {
    fn ReadFileFragment(
        &self,
        out: *mut *mut c_void,
        offset: u64,
        len: u64,
        context: *mut *mut c_void,
    ) -> Result<()> {
        if out.is_null() || context.is_null() {
            return Err(E_INVALIDARG.into());
        }
        // Both out pointers belong to DirectWrite. The stream owns an Arc for
        // the entire lifetime of any fragment, even after cache eviction.
        unsafe {
            *out = std::ptr::null_mut();
            *context = std::ptr::null_mut();
        }
        let data = self.0.font_data();
        let end = offset
            .checked_add(len)
            .filter(|end| *end <= data.len() as u64)
            .ok_or_else(|| Error::from(E_INVALIDARG))?;
        let fragment = &data[offset as usize..end as usize];
        unsafe {
            *out = fragment.as_ptr().cast_mut().cast();
        }
        Ok(())
    }
    fn ReleaseFileFragment(&self, _context: *mut c_void) {}
    fn GetFileSize(&self) -> Result<u64> {
        Ok(self.0.font_data().len() as u64)
    }
    fn GetLastWriteTime(&self) -> Result<u64> {
        Err(E_NOTIMPL.into())
    }
}

#[test]
fn stream_retains_bytes_but_rejects_invalid_fragments_and_retired_keys() {
    let path =
        std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts/segoeui.ttf");
    let font = FontArc::try_from_vec(std::fs::read(path).unwrap()).unwrap();
    let initial = font.font_data().as_ptr();
    let mut source = Source::default();
    let loader = source.loader();
    let key = source.insert(font);
    let ptr = std::ptr::from_ref(&key).cast();
    unsafe {
        let stream = loader.CreateStreamFromKey(ptr, 8).unwrap();
        source.remove(key);
        assert!(loader.CreateStreamFromKey(ptr, 8).is_err());
        let mut start = std::ptr::null_mut();
        let mut context = std::ptr::null_mut();
        stream
            .ReadFileFragment(&mut start, 0, 4, &mut context)
            .unwrap();
        assert_eq!(start.cast_const().cast::<u8>(), initial);
        stream.ReleaseFileFragment(context);
        assert!(stream
            .ReadFileFragment(&mut start, u64::MAX, 1, &mut context)
            .is_err());
        assert!(start.is_null());
        assert!(stream
            .ReadFileFragment(&mut start, stream.GetFileSize().unwrap(), 1, &mut context)
            .is_err());
    }
}
